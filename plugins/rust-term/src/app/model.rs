//! The terminal window's state and what a key, a click or a message does to it, with no window: tabs, their sessions, selection, the
//! scrollback, the clipboard. `draw` paints it, `events` is the window's side (`winrust-ui`'s `App`), `live` and `demo` are the two backends.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use winrust_common::{t, tf};
use winrust_ui::frame::{Button, Cx};
use winrust_ui::gfx::Rect;
use winrust_ui::widgets::field_model::Clip;
use winrust_ui::widgets::overlay::Dialog;

use super::actions::Action;
use super::backend::{Backend, Profile, Spawn, Wake};
use super::complete::Disk;
use super::events::Hook;
use super::input::{self, Held, key_bytes, mouse_is_the_program_s, mouse_report, wheel_arrows};
use super::pane::{Make, Pane};
use super::select::{Pos, Selection};
use super::tab::Tab;
use crate::keys;
use crate::vt::term::Mouse;

/// The text size of the design (`fsz`), and how far the keys move it.
pub const DEFAULT_PX: f32 = 13.0;
pub const MIN_PX: f32 = 10.0;
pub const MAX_PX: f32 = 24.0;
/// A row is this many times the face's own line height: more than a console's, as the design's output (1.54) is, less than a
/// document's, so that box drawing still meets from row to row.
pub const LINE: f32 = 1.12;

/// Messages of the session threads to the window (`WM_APP + n`); the tab's id travels in `wp`.
pub const MSG_OUTPUT: u32 = 0x8000 + 1;
/// The list of shells grew (the WSL distributions were listed).
pub const MSG_PROFILES: u32 = 0x8000 + 2;

/// Tag of the menu of a block, and of the dialog that asks before the window closes on running commands.
pub const TAG_BLOCK: u32 = 2;
pub const TAG_CLOSE: u32 = 3;

/// The block view's text is a face of this many times its own line height (the design's 1.54 over the face's 1.3): taller than the live
/// grid's rows, as a document's lines are.
pub const LINE_BLOCK: f32 = 1.185;

/// The window's clipboard for the composer's field.
pub struct BeClip<'a>(pub &'a dyn Backend);

impl Clip for BeClip<'_> {
    fn get(&mut self) -> Option<String> {
        self.0.clipboard()
    }
    fn set(&mut self, text: &str) {
        self.0.set_clipboard(text);
    }
}

/// The disk of the machine, for completion.
pub(super) struct OnDisk<'a>(pub(super) &'a dyn Backend);

impl Disk for OnDisk<'_> {
    fn list(&self, dir: &std::path::Path) -> Vec<super::backend::Entry> {
        self.0.list_dir(dir)
    }
}

/// A line to send to the shell: what is a control character is a blank (an Escape or a Tab typed into a shell would not be text).
pub(super) fn clean(line: &str) -> String {
    line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_owned()
}

/// The toast of a copy: how many lines went to the clipboard.
pub(super) fn copied_text(lines: usize) -> String {
    if lines > 1 {
        tf!("Скопировано \u{b7} {} строк", "Copied \u{b7} {} lines", ja: "コピーしました \u{b7} {} 行", pt: "Copiado \u{b7} {} linhas", zh: "已复制 \u{b7} {} 行", lines)
    } else {
        t!("Скопировано", "Copied", ja: "コピーしました", pt: "Copiado", zh: "已复制").to_owned()
    }
}

/// The clicks that follow each other within this many milliseconds on the same cell are a double and a triple click.
const MULTI_CLICK_MS: u64 = 500;

/// Where things are in the window, as the last frame drew them (DIPs): the pointer is turned into a cell with it.
#[derive(Clone, Debug, Default)]
pub struct Geo {
    /// The grid: the top left corner of its first cell, and the room the columns and rows take.
    pub view: Rect,
    pub cell: (f32, f32),
    /// The cell of the block view's text (the live grid's, as tall as a line of a document).
    pub bcell: (f32, f32),
    pub cols: u16,
    pub rows: u16,
    /// The blocks in view as the last frame drew them, by the keys that name them: the items of a block are `ID_BLOCK + 8 * index + part`.
    pub keys: Vec<u64>,
    /// Where the output of each of those blocks was drawn, for selecting its text with the mouse (`None`: no output, or lines the
    /// terminal wrote itself).
    pub outs: Vec<Option<OutArea>>,
    /// The input line: where its first character is (DIPs), the room it has.
    pub input: Rect,
    /// How many cells the input line is scrolled to the left (its caret is kept in view).
    pub input_off: usize,
    /// The popup's rows, and the shown commands of the starter chips.
    pub pop: Vec<Rect>,
    /// The scroll bar's strip and the thumb in it (`y`, height), when there is a bar.
    pub bar: Rect,
    pub thumb: (f32, f32),
}

/// Where the things of the window itself are, as the last frame drew them: the caption's tabs and buttons, the panes of the tab.
#[derive(Clone, Debug, Default)]
pub struct Bar {
    pub tabs: Vec<Rect>,
    pub new_tab: Rect,
    pub picker: Rect,
    /// The panes of the current tab, left to right.
    pub panes: Vec<Rect>,
}

/// The output of a block on the window: its first line's top left corner and its width, the terminal line it starts at, how many lines
/// are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutArea {
    pub r: Rect,
    pub first: u64,
    pub lines: usize,
}

pub struct Terminal {
    pub be: Arc<dyn Backend>,
    pub profiles: Vec<Profile>,
    /// The profile a new tab opens with (an index into `profiles`).
    pub default: usize,
    pub tabs: Vec<Tab>,
    pub active: usize,
    pub px: f32,
    pub geo: Geo,
    /// The window, for the threads that post to it; 0 until it exists.
    pub hwnd: Arc<AtomicIsize>,
    pub next_id: u32,
    /// The last key or output, on the frame clock: the cursor blinks for a while after it, then stays on.
    pub active_at: u64,
    clicks: (u64, Pos, u8),
    wheel_acc: f32,
    /// The window's home folder, for the tab labels.
    pub home: String,
    /// The mouse button a program in the console holds (reported again as motion).
    held: Option<u8>,
    /// How far down the thumb of the scroll bar the pointer holds it.
    pub bar_grab: f32,
    /// What `--render` opens before its picture (a state of the design that shows a menu).
    pub hook: Hook,
    /// Run once, after the first frame has fixed the grid's size: what a render feeds into the made-up sessions, so that it lands on
    /// the grid it is shown on.
    pub script: Option<Script>,
    /// The block the open menu is about.
    pub menu_key: Option<u64>,
    /// The caption and the panes, as the last frame drew them (`geo` is the focused pane's).
    pub bar: Bar,
    /// The window's size, DIPs (a new tab's console is made to fit it).
    pub win: (f32, f32),
    /// What the items of the pane being drawn add to their ids: 0 for the focused pane, [`super::draw::OTHER`] for the other, whose
    /// items lie under the one item that gives it the keys (so the two panes' blocks never share a hover).
    pub ids: winrust_ui::frame::Id,
    /// The find bar, while it is open.
    pub find: Option<super::find::Find>,
    /// The overlay that has the keys (the palette, the shell picker, the settings), while one is open.
    pub over: Option<super::over::Over>,
    /// The settings, as they are applied.
    pub settings: super::settings::Settings,
    /// Closing the window was agreed to (its dialog asked, or nothing runs): the next request to close is not asked again.
    pub closing: bool,
}

/// What a render runs once, on the window.
pub type Script = Box<dyn FnOnce(&mut Terminal)>;

/// How many columns and rows a window of this size holds (for the first tab, which starts before there is a window to measure).
#[must_use]
pub fn estimate_grid(win: (f32, f32), px: f32) -> (u16, u16) {
    let cell = (px * 0.6, (px * 1.3 * LINE).round());
    let (w, h) = (win.0 - super::draw::TEXT_X - super::draw::TEXT_R, win.1 - super::draw::CAPTION_H - super::draw::FOOTER_H - super::draw::PAD_T);
    ((w / cell.0).floor().clamp(20.0, 500.0) as u16, (h / cell.1).floor().clamp(5.0, 200.0) as u16)
}

impl Terminal {
    #[must_use]
    pub fn new(be: Arc<dyn Backend>, win: (f32, f32)) -> Self {
        let profiles = be.profiles();
        let home = be.home().to_string_lossy().into_owned();
        let (cols, rows) = estimate_grid(win, DEFAULT_PX);
        let geo = Geo { cols, rows, cell: (DEFAULT_PX * 0.6, (DEFAULT_PX * 1.3 * LINE).round()), ..Geo::default() };
        Self { be, profiles, default: 0, tabs: Vec::new(), active: 0, px: DEFAULT_PX, geo, hwnd: Arc::new(AtomicIsize::new(0)), next_id: 1, active_at: 0, clicks: (0, Pos { line: 0, col: 0 }, 0), wheel_acc: 0.0, home, held: None, bar_grab: 0.0, hook: Hook::None, script: None, menu_key: None, bar: Bar::default(), win, ids: 0, find: None, over: None, settings: super::settings::Settings::default(), closing: false }
    }

    /// How many columns and rows a pane `width` DIPs wide holds in this window, with the cell of the last frame.
    #[must_use]
    pub fn grid_size(&self, width: f32) -> (u16, u16) {
        let (cell, h) = (self.geo.cell, self.win.1);
        let cols = ((width - super::draw::TEXT_X - super::draw::TEXT_R) / cell.0.max(1.0)).floor().clamp(20.0, 500.0) as u16;
        let rows = ((h - super::draw::CAPTION_H - super::draw::PAD_T - super::draw::FOOTER_H) / cell.1.max(1.0)).floor().clamp(5.0, 200.0) as u16;
        (cols, rows)
    }

    // -----------------------------------------------------------------------------------------------------------------
    // tabs

    /// What the session's thread calls: one message for the tab, however much output came, until the window has read it.
    fn wake_for(&self, id: u32, awake: Arc<AtomicBool>) -> Wake {
        let hwnd = Arc::clone(&self.hwnd);
        Arc::new(move || {
            let h = hwnd.load(Ordering::SeqCst);
            if h != 0 && !awake.swap(true, Ordering::SeqCst) {
                winrust_ui::window::post(h, MSG_OUTPUT, id as usize, 0);
            }
        })
    }

    /// Opens a tab with the profile at `profile` (the default when `None`), in `folder` (the home folder when `None`) and makes it the
    /// current one. A shell that cannot be started still gets its tab, which says why.
    pub fn open_tab(&mut self, profile: Option<usize>, folder: Option<PathBuf>, cx: &mut Cx) {
        let Some(p) = self.profiles.get(profile.unwrap_or(self.default)).or_else(|| self.profiles.first()).cloned() else {
            cx.toast(t!("Оболочка не найдена", "No shell found", ja: "シェルが見つかりません", pt: "Nenhum shell encontrado", zh: "未找到 shell"), None);
            return;
        };
        let folder = folder.or_else(|| Some(PathBuf::from(&self.home)).filter(|h| !h.as_os_str().is_empty()));
        let size = self.grid_size(self.win.0);
        let id = self.next_pane_id();
        let pane = self.start(id, p, folder, size, Arc::new(AtomicBool::new(false)));
        self.tabs.push(Tab::new(pane));
        self.active = self.tabs.len() - 1;
        self.active_at = winrust_ui::anim::now_ms();
        cx.invalidate();
    }

    fn next_pane_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// A pane with a session of `profile` in `folder`, its console `size` big. A shell that cannot be started still gets its pane, which
    /// says why.
    fn start(&mut self, id: u32, profile: Profile, folder: Option<PathBuf>, size: (u16, u16), awake: Arc<AtomicBool>) -> Pane {
        let spawn = Spawn { profile: profile.clone(), cwd: folder.clone(), cols: size.0, rows: size.1 };
        let wake = self.wake_for(id, Arc::clone(&awake));
        let make = |shell| Make { id, profile: profile.clone(), shell, size, folder: folder.clone(), awake: Arc::clone(&awake), wake: Arc::clone(&wake), now: self.be.now_ms(), history: self.be.history() };
        let mut pane = match self.be.spawn(&spawn, Arc::clone(&wake)) {
            Ok(shell) => Pane::new(make(Some(shell))),
            Err(e) => {
                let mut pane = Pane::new(make(None));
                pane.exit = Some(1);
                {
                    let mut t = pane.term.lock().unwrap_or_else(|x| x.into_inner());
                    t.feed(tf!("\x1b[31mНе удалось запустить {}\x1b[0m\r\n{}\r\n", "\x1b[31mCould not start {}\x1b[0m\r\n{}\r\n", ja: "\x1b[31m{} を起動できませんでした\x1b[0m\r\n{}\r\n", pt: "\x1b[31mNão foi possível iniciar {}\x1b[0m\r\n{}\r\n", zh: "\x1b[31m无法启动 {}\x1b[0m\r\n{}\r\n", pane.profile.name, e).as_bytes());
                }
                pane.failed = Some(e);
                pane
            }
        };
        self.pane_prefs(&mut pane);
        pane.find_starters(&*self.be);
        pane
    }

    /// Starts the shell of the ended focused pane again, in the folder it was started in.
    pub fn restart(&mut self, cx: &mut Cx) {
        let Some(t) = self.tab() else { return };
        let (id, profile, folder, awake, size) = (t.id, t.profile.clone(), t.folder.clone(), Arc::clone(&t.awake), t.size);
        let pane = self.start(id, profile, folder, size, awake);
        if let Some(t) = self.tab_mut() {
            let geo = std::mem::take(&mut t.geo);
            *t = pane;
            t.geo = geo;
        }
        cx.invalidate();
    }

    /// The window is about to close: with commands running (and the setting on) the design's kind of dialog asks first.
    pub fn may_close(&mut self, cx: &mut Cx) -> bool {
        if self.closing || !self.settings.confirm_close {
            return true;
        }
        let running: Vec<String> = self.tabs.iter().flat_map(|t| t.panes.iter().filter_map(Pane::running)).collect();
        if running.is_empty() {
            return true;
        }
        let what = match running.as_slice() {
            [one] => tf!("{} всё ещё выполняется. Закрытие окна остановит его.", "{} is still running. Closing the window stops it.", ja: "{} はまだ実行中です。ウィンドウを閉じると停止します。", pt: "{} ainda está em execução. Fechar a janela irá interrompê-lo.", zh: "{} 仍在运行。关闭窗口将停止它。", one),
            many => tf!("Выполняются команды ({}). Закрытие окна остановит их.", "{} commands are still running. Closing the window stops them.", ja: "{} 個のコマンドがまだ実行中です。ウィンドウを閉じると停止します。", pt: "{} comandos ainda estão em execução. Fechar a janela irá interrompê-los.", zh: "{} 个命令仍在运行。关闭窗口将停止它们。", many.len()),
        };
        cx.dialog(
            TAG_CLOSE,
            Dialog::new(
                t!("Закрыть терминал?", "Close the terminal?", ja: "ターミナルを閉じますか？", pt: "Fechar o terminal?", zh: "关闭终端？"),
                what,
                &[t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消"), t!("Закрыть", "Close", ja: "閉じる", pt: "Fechar", zh: "关闭")],
            )
            .icon("M12 4L2.8 20h18.4zM12 10v4M12 17h.01", true),
        );
        false
    }

    pub fn close_tab(&mut self, i: usize, cx: &mut Cx) {
        if i >= self.tabs.len() {
            return;
        }
        // the session is dropped with the tab: its process is ended and its reader thread joined
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            cx.close_window();
            return;
        }
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1).min(self.tabs.len() - 1);
        }
        self.clicks.2 = 0;
        cx.invalidate();
    }

    pub fn go_tab(&mut self, i: usize, cx: &mut Cx) {
        if i < self.tabs.len() && i != self.active {
            self.active = i;
            // what was found was the other tab's, as in the design
            self.find = None;
            self.active_at = winrust_ui::anim::now_ms();
            cx.invalidate();
        }
    }

    #[must_use]
    pub fn tab(&self) -> Option<&Pane> {
        self.tabs.get(self.active).map(Tab::pane)
    }

    pub fn tab_mut(&mut self) -> Option<&mut Pane> {
        self.tabs.get_mut(self.active).map(Tab::pane_mut)
    }

    /// The tab and the pane of the session `id`.
    fn locate(&self, id: u32) -> Option<(usize, usize)> {
        self.tabs.iter().enumerate().find_map(|(i, t)| t.index_of(id).map(|p| (i, p)))
    }

    /// A session has something new (a message of its thread): the output is taken in, an ended shell closes its pane (or says how it
    /// ended).
    pub fn output(&mut self, id: u32, cx: &mut Cx) {
        let Some((i, p)) = self.locate(id) else { return };
        let now = self.be.now_ms();
        let be = Arc::clone(&self.be);
        let pane = &mut self.tabs[i].panes[p];
        pane.seen();
        let synced = pane.sync(now, &*be);
        // `git status` is a program to run: it is asked for after a command, or a change of folder, and answers from a thread
        if synced.cwd_changed || synced.changes.finished {
            pane.ask_dirty(&*be);
        }
        if synced.cwd_changed {
            pane.find_starters(&*be);
        }
        let ended_well = pane.exit == Some(0) && pane.shell.is_some() && self.settings.exit_closes;
        if i == self.active {
            self.active_at = winrust_ui::anim::now_ms();
        }
        // a shell that ended well closes its pane, as the design's `exit` does; one that failed stays and says so
        if ended_well {
            self.close_pane(i, p, cx);
            return;
        }
        cx.invalidate();
    }

    /// All panes take in what their sessions did (the window just came to exist: output may have come before it could be told).
    pub fn output_all(&mut self, cx: &mut Cx) {
        let ids: Vec<u32> = self.tabs.iter().flat_map(|t| t.panes.iter().map(|p| p.id)).collect();
        for id in ids {
            self.output(id, cx);
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // panes

    /// Splits the current tab: a new pane at the right with the focused pane's shell (or `profile`), where that one is, and it takes
    /// the keys. A tab holds two panes at most, as in the design.
    pub fn split(&mut self, profile: Option<usize>, cx: &mut Cx) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        if tab.panes.len() >= super::tab::MAX_PANES {
            cx.toast(t!("Пока что две панели на вкладку", "Two panes per tab for now", ja: "当面は 1 タブに 2 ペインまでです", pt: "Por enquanto, dois painéis por aba", zh: "目前每个标签页最多两个窗格"), None);
            return;
        }
        let src = tab.pane();
        let p = profile.and_then(|i| self.profiles.get(i).cloned()).unwrap_or_else(|| src.profile.clone());
        let folder = src.cwd.as_deref().map(|c| PathBuf::from(super::flow::disk_path(c))).or_else(|| src.folder.clone());
        let n = tab.panes.len() + 1;
        let size = self.grid_size(((self.win.0 - (n - 1) as f32) / n as f32).floor());
        let id = self.next_pane_id();
        let mut pane = self.start(id, p, folder, size, Arc::new(AtomicBool::new(false)));
        pane.fresh = true;
        let a = self.active;
        self.tabs[a].panes.push(pane);
        let last = self.tabs[a].panes.len() - 1;
        self.focus_pane(last, cx);
        cx.invalidate();
    }

    /// Pane `p` of the current tab takes the keys. The geometry of the pane that had them is kept with it, and the new one's becomes the
    /// window's (`geo` is always the focused pane's).
    pub fn focus_pane(&mut self, p: usize, cx: &mut Cx) {
        let a = self.active;
        let Some(tab) = self.tabs.get_mut(a) else { return };
        let old = tab.focus;
        if p == old || p >= tab.panes.len() {
            return;
        }
        std::mem::swap(&mut self.geo, &mut tab.panes[old].geo);
        std::mem::swap(&mut self.geo, &mut tab.panes[p].geo);
        tab.focus = p;
        self.clicks.2 = 0;
        self.active_at = winrust_ui::anim::now_ms();
        cx.invalidate();
    }

    /// The pane `d` places from the focused one takes the keys (Alt+Left, Alt+Right).
    pub fn step_pane(&mut self, d: i8, cx: &mut Cx) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let last = tab.panes.len().saturating_sub(1) as i64;
        let to = (tab.focus as i64 + i64::from(d)).clamp(0, last) as usize;
        self.focus_pane(to, cx);
    }

    /// Closes pane `p` of tab `i` (its session ends with it); the last pane of a tab takes the tab with it.
    pub fn close_pane(&mut self, i: usize, p: usize, cx: &mut Cx) {
        let Some(tab) = self.tabs.get_mut(i) else { return };
        match tab.remove(p) {
            None => self.close_tab(i, cx),
            Some(moved) => {
                // the pane that has the keys now brings its geometry
                if moved && i == self.active {
                    let f = tab.focus;
                    self.geo = std::mem::take(&mut tab.panes[f].geo);
                }
                self.clicks.2 = 0;
                cx.invalidate();
            }
        }
    }

    /// Runs `f` with pane `p` of the current tab as the focused one, and its geometry as the window's, and puts the focus back after:
    /// what draws or scrolls "the pane" then draws or scrolls that one.
    pub fn with_pane<R>(&mut self, p: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        let a = self.active;
        let focus = self.tabs.get(a).map_or(0, |t| t.focus);
        if self.tabs.get(a).is_none_or(|t| p == focus || p >= t.panes.len()) {
            return f(self);
        }
        self.tabs[a].focus = p;
        std::mem::swap(&mut self.geo, &mut self.tabs[a].panes[p].geo);
        let r = f(self);
        std::mem::swap(&mut self.geo, &mut self.tabs[a].panes[p].geo);
        self.tabs[a].focus = focus;
        r
    }

    /// The list of shells grew: the picker shows the new ones.
    pub fn refresh_profiles(&mut self) {
        self.profiles = self.be.profiles();
        self.default = self.default.min(self.profiles.len().saturating_sub(1));
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the grid's geometry

    /// The window's size changed or the text did: the grid the pane holds is now `cols` × `rows`, and the current tab's console takes
    /// it. Other tabs are resized when they are shown.
    pub fn fit(&mut self, cols: u16, rows: u16) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        self.geo.cols = cols;
        self.geo.rows = rows;
        if let Some(tab) = self.tabs.get_mut(self.active).map(Tab::pane_mut)
            && tab.size != (cols, rows)
        {
            tab.size = (cols, rows);
            if let Some(s) = &tab.shell
                && tab.exit.is_none()
            {
                s.resize(cols, rows);
            }
            tab.last_end = tab.term.lock().unwrap_or_else(|e| e.into_inner()).end_line();
            tab.scroll = tab.scroll.min(tab.max_scroll());
        }
    }

    /// The first absolute line the view of the current tab shows.
    #[must_use]
    pub fn top_line(&self) -> u64 {
        let Some(tab) = self.tab() else { return 0 };
        let t = tab.term.lock().unwrap_or_else(|e| e.into_inner());
        tab.view_top(&t)
    }

    /// The cell under a point of the window (clamped to the grid) as a place in the output.
    #[must_use]
    pub fn pos_at(&self, x: f32, y: f32) -> Pos {
        let g = &self.geo;
        let col = (((x - g.view.x) / g.cell.0.max(1.0)).floor().max(0.0) as usize).min(usize::from(g.cols).saturating_sub(1));
        let row = (((y - g.view.y) / g.cell.1.max(1.0)).floor().max(0.0) as usize).min(usize::from(g.rows).saturating_sub(1));
        Pos { line: self.top_line() + row as u64, col }
    }

    /// The row and column of a point, for a mouse report.
    fn cell_rc(&self, x: f32, y: f32) -> (usize, usize) {
        let g = &self.geo;
        let col = (((x - g.view.x) / g.cell.0.max(1.0)).floor().max(0.0) as usize).min(usize::from(g.cols).saturating_sub(1));
        let row = (((y - g.view.y) / g.cell.1.max(1.0)).floor().max(0.0) as usize).min(usize::from(g.rows).saturating_sub(1));
        (row, col)
    }

    /// The text size one step bigger (1), smaller (-1) or back to the default (0): it is the setting, kept for the next start.
    pub fn zoom(&mut self, d: i8, cx: &mut Cx) {
        let to = match d {
            0 => DEFAULT_PX,
            d => (self.px + f32::from(d)).clamp(MIN_PX, MAX_PX),
        };
        if (to - self.px).abs() > f32::EPSILON {
            self.change(|s| s.px = to, cx);
            cx.toast(tf!("Размер текста {}", "Text size {}", ja: "文字サイズ {}", pt: "Tamanho do texto {}", zh: "文字大小 {}", to as u32), None);
        }
        cx.invalidate();
    }

    // -----------------------------------------------------------------------------------------------------------------
    // what is typed

    #[must_use]
    pub fn alt_screen(&self) -> bool {
        self.tab().is_some_and(|t| t.term.lock().unwrap_or_else(|e| e.into_inner()).grid().is_alt())
    }

    pub(super) fn app_cursor(&self) -> bool {
        self.tab().is_some_and(|t| t.term.lock().unwrap_or_else(|e| e.into_inner()).app_cursor())
    }

    /// Text to the program (typed, or what an IME composed).
    pub fn type_text(&mut self, s: &str, cx: &mut Cx) {
        if self.over.is_some() {
            self.over_text(s, cx);
            return;
        }
        if self.finding() {
            self.find_text(s, cx);
            return;
        }
        if !self.live_now() {
            self.compose_text(s, cx);
            return;
        }
        let Some(tab) = self.tab_mut() else { return };
        if tab.exit.is_some() || s.is_empty() {
            return;
        }
        tab.typed();
        tab.write(s.as_bytes());
        self.active_at = winrust_ui::anim::now_ms();
        cx.invalidate();
    }

    /// A key down: true when the window used it (the shortcuts of `actions`, Enter that copies the selection, what the program reads).
    pub fn press(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool, cx: &mut Cx) -> bool {
        if self.over.is_some() {
            // an open overlay has every key
            self.over_key(vk, ctrl, shift, alt, cx);
            return true;
        }
        if let Some(a) = super::actions::shortcut(vk, ctrl, shift, alt, self.alt_screen()) {
            self.run(a, cx);
            return true;
        }
        if self.finding() {
            // the field has the keys: what the window does not do itself is the field's, never the program's
            self.find_key(vk, ctrl, shift, alt, cx);
            return true;
        }
        if self.tabs.get(self.active).is_some_and(Tab::split)
            && let Some(a) = super::actions::pane_key(vk, ctrl, shift, alt)
        {
            self.run(a, cx);
            return true;
        }
        if !self.live_now() {
            return self.compose_key(vk, ctrl, shift, alt, cx);
        }
        let Some(tab) = self.tab() else { return false };
        let plain = !ctrl && !shift && !alt;
        let has_sel = tab.sel.is_some_and(|s| !s.is_empty());
        if plain && vk == input::VK_RETURN && has_sel {
            self.copy(cx);
            if let Some(t) = self.tab_mut() {
                t.sel = None;
            }
            return true;
        }
        if plain && vk == input::VK_ESCAPE && has_sel {
            if let Some(t) = self.tab_mut() {
                t.sel = None;
            }
            cx.invalidate();
            return true;
        }
        if tab.exit.is_some() {
            if plain && vk == input::VK_RETURN {
                self.restart(cx);
            }
            return !matches!(vk, 0x10..=0x12);
        }
        let app = self.app_cursor();
        let Some(bytes) = key_bytes(vk, ctrl, shift, alt, app) else { return false };
        if let Some(tab) = self.tab_mut() {
            tab.typed();
            tab.write(&bytes);
        }
        self.active_at = winrust_ui::anim::now_ms();
        cx.invalidate();
        true
    }

    pub fn run(&mut self, a: Action, cx: &mut Cx) {
        match a {
            Action::NewTab(p) => {
                // a new tab opens where the current one is (or in the home folder, as the settings say)
                let folder = self.tab().filter(|_| self.settings.here).and_then(|t| t.cwd.clone().map(PathBuf::from).or_else(|| t.folder.clone()));
                self.open_tab(p, folder, cx);
            }
            Action::Settings => self.toggle_settings(cx),
            Action::Theme(th) => self.change(|s| s.theme = th, cx),
            Action::ClosePane => {
                let p = self.tabs.get(self.active).map_or(0, |t| t.focus);
                self.close_pane(self.active, p, cx);
            }
            Action::Split => self.split(None, cx),
            Action::Pane(d) => self.step_pane(d, cx),
            Action::NextTab if !self.tabs.is_empty() => self.go_tab((self.active + 1) % self.tabs.len(), cx),
            Action::PrevTab if !self.tabs.is_empty() => self.go_tab((self.active + self.tabs.len() - 1) % self.tabs.len(), cx),
            Action::GoTab(i) => self.go_tab(i, cx),
            Action::Copy if self.finding() => {
                let text = self.find.as_ref().map(|f| f.tf.selected_text().to_owned()).unwrap_or_default();
                if !text.is_empty() {
                    self.be.set_clipboard(&text);
                }
            }
            Action::Paste if self.finding() => self.find_paste(cx),
            Action::Copy => {
                self.copy(cx);
            }
            Action::Paste => self.paste(cx),
            Action::Find => self.open_find(cx),
            Action::Palette => self.toggle_palette(cx),
            Action::ClearScreen if !self.live_now() => self.clear_screen(cx),
            Action::SearchHistory if !self.live_now() => {
                if let Some(t) = self.tab_mut().filter(|t| t.ready()) {
                    t.composer.search();
                }
                cx.invalidate();
            }
            Action::ClearScreen | Action::SearchHistory => {}
            Action::MakeDefault(i) => self.make_default(i, cx),
            Action::CloseTab => self.close_tab(self.active, cx),
            Action::Restart => {
                if self.tab().is_some_and(|t| t.exit.is_some()) {
                    self.restart(cx);
                }
            }
            Action::Zoom(d) => self.zoom(d, cx),
            Action::ScrollPage(d) if !self.live_now() => self.flow_page(d, cx),
            Action::ScrollTop if !self.live_now() => self.flow_edge(true, cx),
            Action::ScrollBottom if !self.live_now() => self.flow_edge(false, cx),
            Action::ScrollPage(d) => {
                let rows = i64::from(self.geo.rows.max(2) - 1);
                if let Some(t) = self.tab_mut() {
                    t.scroll_by(-i64::from(d) * rows);
                }
                cx.invalidate();
            }
            Action::ScrollTop => {
                if let Some(t) = self.tab_mut() {
                    t.scroll = t.max_scroll();
                }
                cx.invalidate();
            }
            Action::ScrollBottom => {
                if let Some(t) = self.tab_mut() {
                    t.scroll = 0;
                }
                cx.invalidate();
            }
            Action::SelectAll => {
                if let Some(t) = self.tab_mut() {
                    let (first, end) = {
                        let term = t.term.lock().unwrap_or_else(|e| e.into_inner());
                        (term.first_line(), term.end_line())
                    };
                    let mut s = Selection::start(Pos { line: first, col: 0 });
                    s.head = Pos { line: end.saturating_sub(1), col: usize::MAX / 2 };
                    t.sel = Some(s);
                }
                cx.invalidate();
            }
            Action::NextTab | Action::PrevTab => {}
        }
    }

    /// Puts the selected text on the clipboard; true when there was any.
    pub fn copy(&mut self, cx: &mut Cx) -> bool {
        if !self.live_now() {
            return self.copy_composed(cx);
        }
        let Some(tab) = self.tab() else { return false };
        let Some(sel) = tab.sel.filter(|s| !s.is_empty()) else { return false };
        let text = sel.text(&tab.term.lock().unwrap_or_else(|e| e.into_inner()));
        if text.is_empty() {
            return false;
        }
        let lines = text.lines().count();
        self.be.set_clipboard(&text);
        cx.toast(copied_text(lines), None);
        true
    }

    /// Writes the clipboard's text to the program: as a bracketed paste when it asked for one, with the end-of-paste mark taken out of
    /// the text (so a pasted text cannot end its own bracket and run what follows).
    pub fn paste(&mut self, cx: &mut Cx) {
        if !self.live_now() {
            self.paste_composed(cx);
            return;
        }
        let Some(text) = self.be.clipboard().filter(|t| !t.is_empty()) else { return };
        let Some(tab) = self.tab_mut() else { return };
        if tab.exit.is_some() {
            return;
        }
        let bracketed = tab.term.lock().unwrap_or_else(|e| e.into_inner()).bracketed_paste();
        tab.typed();
        tab.write(&keys::paste(&text, bracketed));
        self.active_at = winrust_ui::anim::now_ms();
        cx.invalidate();
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the mouse on the grid

    /// The program asked for mouse reports and Shift is not held.
    pub(super) fn program_mouse(&self, shift: bool) -> bool {
        self.tab().is_some_and(|t| mouse_is_the_program_s(&t.term.lock().unwrap_or_else(|e| e.into_inner()), shift))
    }

    fn report(&mut self, button: u8, press: bool, motion: bool, x: f32, y: f32, held: Held) {
        let (row, col) = self.cell_rc(x, y);
        let sgr = self.tab().is_some_and(|t| t.term.lock().unwrap_or_else(|e| e.into_inner()).sgr_mouse());
        if let Some(bytes) = mouse_report(button, press, motion, held, row, col, sgr)
            && let Some(t) = self.tab()
        {
            t.write(&bytes);
        }
    }

    /// The pointer went down on the grid.
    pub fn view_down(&mut self, b: Button, x: f32, y: f32, ctrl: bool, shift: bool, cx: &mut Cx) {
        if self.tab().is_none() {
            return;
        }
        let alt = cx.alt;
        if self.program_mouse(shift) {
            let n = match b {
                Button::Left => 0,
                Button::Middle => 1,
                Button::Right => 2,
            };
            self.held = Some(n);
            self.report(n, true, false, x, y, Held { ctrl, shift: false, alt });
            return;
        }
        match b {
            Button::Right => {
                // a selection is copied and let go of, no selection pastes: Windows Terminal's right click
                if self.tab().is_some_and(|t| t.sel.is_some_and(|s| !s.is_empty())) {
                    self.copy(cx);
                    if let Some(t) = self.tab_mut() {
                        t.sel = None;
                    }
                } else {
                    self.paste(cx);
                }
                cx.invalidate();
            }
            Button::Middle => {}
            Button::Left => {
                if ctrl && let Some(uri) = self.link_at(x, y) {
                    self.be.open_link(&uri);
                    return;
                }
                let at = self.pos_at(x, y);
                let now = self.be.now_ms();
                let again = now.saturating_sub(self.clicks.0) < MULTI_CLICK_MS && self.clicks.1 == at && self.clicks.2 > 0;
                let n = if again { self.clicks.2 % 3 + 1 } else { 1 };
                self.clicks = (now, at, n);
                let Some(tab) = self.tab_mut() else { return };
                if shift && let Some(s) = tab.sel.as_mut() {
                    s.head = at;
                    tab.dragging = true;
                    cx.invalidate();
                    return;
                }
                let term = Arc::clone(&tab.term);
                let t = term.lock().unwrap_or_else(|e| e.into_inner());
                tab.sel = Some(match n {
                    2 => Selection::word(&t, at),
                    3 => Selection::line(at),
                    _ => Selection::start(at),
                });
                tab.dragging = true;
                cx.invalidate();
            }
        }
    }

    /// The pointer moved with the button held that went down on the grid.
    pub fn view_drag(&mut self, x: f32, y: f32, ctrl: bool, shift: bool, cx: &mut Cx) {
        if let Some(n) = self.held {
            let mode = self.tab().map(|t| t.term.lock().unwrap_or_else(|e| e.into_inner()).mouse());
            if matches!(mode, Some(Mouse::Drag | Mouse::Motion)) {
                self.report(n, true, true, x, y, Held { ctrl, shift, alt: cx.alt });
            }
            return;
        }
        if !self.tab().is_some_and(|t| t.dragging) {
            return;
        }
        // above or below the grid the output scrolls under the pointer
        let (top, bottom) = (self.geo.view.y, self.geo.view.y + f32::from(self.geo.rows) * self.geo.cell.1);
        if let Some(t) = self.tab_mut() {
            if y < top {
                t.scroll_by(1);
            } else if y > bottom {
                t.scroll_by(-1);
            }
        }
        let at = self.pos_at(x, y);
        if let Some(t) = self.tab_mut()
            && let Some(s) = t.sel.as_mut()
        {
            s.drag(at);
        }
        cx.invalidate();
    }

    pub fn view_up(&mut self, x: f32, y: f32, ctrl: bool, shift: bool, cx: &mut Cx) {
        if let Some(n) = self.held.take() {
            self.report(n, false, false, x, y, Held { ctrl, shift, alt: cx.alt });
            return;
        }
        if let Some(t) = self.tab_mut() {
            t.dragging = false;
            // a click that did not move selects nothing
            if t.sel.is_some_and(|s| s.is_empty()) {
                t.sel = None;
            }
        }
        cx.invalidate();
    }

    /// The wheel over the grid, `dy` notches (positive: up): a program that asked for the mouse gets it, one on the alternate screen
    /// gets arrows, the scrollback moves otherwise (a full-screen program on the main screen too: its history is above it), and
    /// Ctrl+wheel changes the text size.
    pub fn wheel(&mut self, x: f32, y: f32, dy: f32, ctrl: bool, shift: bool, cx: &mut Cx) {
        if self.tab().is_none() || dy == 0.0 {
            return;
        }
        if ctrl {
            self.wheel_acc += dy;
            let n = self.wheel_acc.trunc();
            self.wheel_acc -= n;
            if n != 0.0 {
                self.zoom(n.signum() as i8, cx);
            }
            return;
        }
        if !self.live_now() {
            self.flow_wheel(x, y, dy, shift, cx);
            return;
        }
        let notches = dy.abs().ceil().max(1.0) as u32;
        if self.program_mouse(shift) {
            for _ in 0..notches {
                self.report(if dy > 0.0 { 64 } else { 65 }, true, false, x, y, Held { ctrl, shift: false, alt: cx.alt });
            }
            return;
        }
        if self.alt_screen() {
            let app = self.app_cursor();
            if let Some(t) = self.tab() {
                t.write(&wheel_arrows(dy > 0.0, notches, app));
            }
            return;
        }
        self.wheel_acc += dy * 3.0;
        let n = self.wheel_acc.trunc();
        self.wheel_acc -= n;
        if let Some(t) = self.tab_mut() {
            t.scroll_by(n as i64);
        }
        cx.invalidate();
    }

    /// The thumb of the scroll bar was pressed or dragged to the window's `y`: the view goes where the thumb is.
    pub fn bar_to(&mut self, y: f32, grab: f32) {
        let (ty, th) = (self.geo.bar.y, self.geo.bar.h);
        let thumb = self.geo.thumb.1;
        let free = (th - thumb).max(1.0);
        let frac = ((y - ty - grab) / free).clamp(0.0, 1.0);
        if let Some(t) = self.tab_mut() {
            let max = t.max_scroll() as f32;
            t.scroll = ((1.0 - frac) * max).round() as usize;
        }
    }

    /// The link under a cell of the view, if it has one.
    #[must_use]
    pub fn link_at(&self, x: f32, y: f32) -> Option<String> {
        let tab = self.tab()?;
        let at = self.pos_at(x, y);
        let t = tab.term.lock().unwrap_or_else(|e| e.into_inner());
        let cell = t.line(at.line)?.get(at.col)?;
        t.link(cell.pen.link).map(str::to_owned)
    }
}
