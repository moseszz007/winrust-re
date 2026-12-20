//! One frame of the window, in the design's sizes (Terminal.v2.html), DIPs: the caption with the tabs, then the block view (`paint_flow`
//! and `paint_composer`) or the live grid (`grid`) with the strip under it that says what the session is (the shell's chip, the folder,
//! the branch, what runs or how it ended).
use winrust_common::{t, tf};
use winrust_ui::anim::SPRING;
use winrust_ui::frame::{Frame, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::caption::window_buttons;
use winrust_ui::widgets::look::{MENU_SOLID, T1, T2, T3, T4, accent, focus_ring};

use super::backend::Profile;
use super::look::{self, BAR, PANE};
use super::model::{LINE, LINE_BLOCK, Terminal};

pub const CAPTION_H: f32 = 46.0;
/// The strip under the live grid: 8 above, the 30 of the card, 8 below.
pub const FOOTER_H: f32 = 46.0;
/// The live grid's margin: left, top.
pub const LIVE_X: f32 = 28.0;
pub const PAD_T: f32 = 8.0;
/// Where the text of the blocks starts (the view's 8, the block's 14, the mark's column of 24), and the room kept at its right (the
/// view's 8, the block's 14, the scroll bar's strip): the pseudo console is as many columns as fit between.
pub const TEXT_X: f32 = 46.0;
pub const TEXT_R: f32 = 36.0;
/// The composer: 8 above the card, the card's 67, 10 below.
pub const COMPOSER_H: f32 = 85.0;

pub const ID_VIEW: Id = 1;
pub const ID_BAR: Id = 2;
pub const ID_INPUT: Id = 6;
/// The block view's scrolled area (its bar is the next id), and the items of its blocks: `ID_BLOCK + 8 * index + part`.
pub const ID_FLOW: Id = 10;
pub const ID_BLOCK: Id = 10_000;
pub const ID_START: Id = 8_900;
pub const ID_POP: Id = 9_000;
pub const ID_NEWTAB: Id = 300;
pub const ID_PICKER: Id = 301;
/// A hidden item that a render clicks to open what its state shows (`Hook`).
pub const ID_DEMO: Id = 302;
/// The caption's "Commands": the palette.
pub const ID_COMMANDS: Id = 303;
pub const ID_TAB: Id = 400;
pub const ID_TAB_X: Id = 500;
pub const MAX_TABS: usize = 64;
/// The panes of a divided tab that do not have the keys: one item over each (a click gives it the keys), drawn over its own items.
pub const ID_PANE: Id = 600;
/// What the items of a pane that does not have the keys add to their ids (see `Terminal::ids`).
pub const OTHER: Id = 1_000_000;
/// The opacity of a pane that does not have the keys (the design's `.dimmed`).
const DIMMED: f32 = 0.78;

const CLOSE_X: &str = "M6 6l12 12M18 6L6 18";
const PLUS: &str = "M12 5v14M5 12h14";
const CHEVRON: &str = "M6 9l6 6 6-6";
const GLASS: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4";
const BRANCH: &str = "M6 3v12M18 9a3 3 0 1 0 0-.01M6 21a3 3 0 1 0 0-.01M18 9c0 6-12 3-12 9";

const fn ink(a: f32) -> Rgba {
    Rgba::white(a)
}

/// How an overlay stands off the window: its shadow (`0 <dy>px <blur>px rgba(0,0,0,<shadow>)`), the dark edge outside it and the light
/// one inside (the design's `0 0 0 1px rgba(0,0,0,<outer>), inset 0 0 0 1px rgba(var(--ink),<inner>)`).
pub(super) struct Edge {
    pub dy: f32,
    pub blur: f32,
    pub shadow: f32,
    pub outer: f32,
    pub inner: f32,
}

/// The popup over the composer and the menus (`.pop`, `.cm`).
pub(super) const POP_EDGE: Edge = Edge { dy: 18.0, blur: 48.0, shadow: 0.55, outer: 0.55, inner: 0.09 };

/// The plate of an overlay: the shadow round it, `--menu` solid (at the design's 98 % the text under it shows through: see
/// `look::MENU_SOLID`), its two edges.
pub(super) fn plate(c: &mut Canvas<'_>, r: Rect, radius: f32, e: &Edge) {
    c.outside(r, radius, |c| c.shadow(r, radius, e.dy, e.blur, Rgba::css(0, 0, 0, e.shadow)));
    c.fill(r, radius, MENU_SOLID);
    c.ring(r.inset(-1.0), radius + 1.0, 1.0, Rgba::css(0, 0, 0, e.outer));
    c.ring(r, radius, 1.0, ink(e.inner));
}

/// A turning ring: the design's spinner, `r` big, a quarter of it in the accent. It turns with the clock and asks for the frame after it.
pub(super) fn spinner(c: &mut Canvas<'_>, f: &mut Frame<'_>, at: (f32, f32), r: f32, w: f32) {
    c.arc(at, r, 0.0, 360.0, w, ink(0.15));
    let turn = (f.now % 800) as f32 / 800.0 * 360.0;
    c.arc(at, r, turn - 90.0, 90.0, w, accent());
    f.due(f.now + 60);
}

/// `text` cut to `max` characters from the left with an ellipsis (a path: the end is what matters).
pub(super) fn tail(text: &str, max: usize) -> String {
    let n = text.chars().count();
    if n <= max {
        return text.to_owned();
    }
    let keep = max.saturating_sub(1);
    let skip = n - keep;
    std::iter::once('\u{2026}').chain(text.chars().skip(skip)).collect()
}

/// The folder as the strip writes it: the home folder is `~`.
pub(super) fn short_path(path: &str, home: &str) -> String {
    let h = home.trim_end_matches(['\\', '/']);
    if !h.is_empty() && path.len() >= h.len() && path[..h.len()].eq_ignore_ascii_case(h) && matches!(path[h.len()..].chars().next(), None | Some('\\' | '/')) {
        format!("~{}", &path[h.len()..])
    } else {
        path.to_owned()
    }
}

impl Terminal {
    /// One frame.
    pub fn paint(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let (w, h) = f.size;
        self.win = (w, h);
        // a theme of the window's own wins over the suite's, which the host takes again when Windows or the bar switch
        self.apply_theme();
        c.fill(Rect::new(0.0, 0.0, w, h), 0.0, PANE);
        let cell = c.mono_cell(self.px, LINE);
        let bcell = c.mono_cell(self.px, LINE_BLOCK);
        self.geo.cell = cell;
        self.geo.bcell = bcell;
        // the pseudo console of a pane is as wide as the text of a block, and as tall as the live grid: one size for both views, so
        // that a program that takes the pane over is not resized
        let mut panes = self.fit_panes(w, h, cell, bcell);
        if let Some(script) = self.script.take() {
            // what a render feeds lands on the grid it is shown on; it may have opened or split tabs
            script(self);
            panes = self.fit_panes(w, h, cell, bcell);
        }
        let now = self.be.now_ms();
        if let Some(tab) = self.tabs.get_mut(self.active) {
            for pane in &mut tab.panes {
                // a command that is quiet is looked at again once it has been quiet long enough to tell if it waits for an answer
                if let Some(at) = pane.check_interactive(now) {
                    f.due(f.now + at.saturating_sub(now));
                }
            }
        }
        // the matches of the find bar follow the focused pane and what it shows
        if self.find.is_some() {
            self.refresh_find();
        } else {
            f.tween(super::paint_find::ID_FIND_BAR, 3, 0.0, 0, SPRING);
        }
        let focus = self.tabs.get(self.active).map_or(0, |t| t.focus);
        let split = panes.len() > 1;
        for (i, r) in panes.iter().enumerate() {
            let other = i != focus;
            self.ids = if other { OTHER } else { 0 };
            // a pane that was just split off slides in from the right, as the design's `.pane.new` does
            let (fresh, id) = self.tabs.get_mut(self.active).map_or((false, 0), |t| (std::mem::take(&mut t.panes[i].fresh), t.panes[i].id as Id));
            let key = -500_000 - id;
            if fresh {
                f.tween(key, 3, 0.0, 0, SPRING);
            }
            let k = f.tween(key, 3, 1.0, 300, SPRING);
            let opacity = k * if other { DIMMED } else { 1.0 };
            self.with_pane(i, |t| {
                c.faded(opacity, |c| c.transformed(0.0, 0.0, 1.0, 16.0 * (1.0 - k), 0.0, |c| t.paint_pane(c, f, *r, split)));
            });
            if other {
                f.item(ID_PANE + i as Id, *r);
            }
        }
        self.ids = 0;
        // between two panes, the design's gap of 1 over `rgba(ink,.06)`
        for r in panes.iter().skip(1) {
            c.fill(Rect::new(r.x - 1.0, r.y, 1.0, r.h), 0.0, ink(0.06));
        }
        self.bar.panes = panes;
        self.paint_caption(c, f, w);
        self.paint_over(c, f, Rect::new(0.0, 0.0, w, h));
        if self.hook == super::events::Hook::BlockMenu {
            f.item(ID_DEMO, Rect::new(0.0, 0.0, 1.0, 1.0));
        }
    }

    /// The panes of the current tab under the caption, side by side with a gap of 1 between them.
    #[must_use]
    pub fn pane_rects(&self, w: f32, h: f32) -> Vec<Rect> {
        let n = self.tabs.get(self.active).map_or(0, |t| t.panes.len());
        if n == 0 {
            return Vec::new();
        }
        let each = ((w - (n - 1) as f32) / n as f32).floor();
        (0..n)
            .map(|i| {
                let x = i as f32 * (each + 1.0);
                let pw = if i + 1 == n { w - x } else { each };
                Rect::new(x, CAPTION_H, pw, h - CAPTION_H)
            })
            .collect()
    }

    /// Each pane of the current tab takes the size of its place; returns the places.
    fn fit_panes(&mut self, w: f32, h: f32, cell: (f32, f32), bcell: (f32, f32)) -> Vec<Rect> {
        let panes = self.pane_rects(w, h);
        for (i, r) in panes.iter().enumerate() {
            self.with_pane(i, |t| {
                t.geo.cell = cell;
                t.geo.bcell = bcell;
                let (cols, rows) = Self::grid_of(*r, cell);
                t.fit(cols, rows);
            });
        }
        panes
    }

    /// How many columns and rows the console of a pane in `r` has.
    fn grid_of(r: Rect, cell: (f32, f32)) -> (u16, u16) {
        let cols = ((r.w - TEXT_X - TEXT_R) / cell.0).floor().max(2.0) as u16;
        let rows = ((r.h - PAD_T - FOOTER_H) / cell.1).floor().max(1.0) as u16;
        (cols, rows)
    }

    /// The focused pane (or the one `with_pane` made it) in `r`: the live grid with its strip, or the blocks with the composer.
    fn paint_pane(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect, split: bool) {
        let cell = self.geo.cell;
        let (cols, rows) = Self::grid_of(r, cell);
        if self.live_now() {
            let view = Rect::new(r.x + LIVE_X, r.y + PAD_T, f32::from(cols) * cell.0, f32::from(rows) * cell.1);
            self.geo.view = view;
            self.paint_grid(c, f, view, r);
            self.paint_footer(c, f, Rect::new(r.x, r.y + r.h - FOOTER_H, r.w, FOOTER_H));
        } else {
            self.paint_flow(c, f, Rect::new(r.x, r.y, r.w, (r.h - COMPOSER_H).max(40.0)));
            self.paint_composer(c, f, r, split);
        }
        if self.ids == 0 && self.find.is_some() {
            self.paint_find_bar(c, f, r);
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the caption: the tabs

    fn paint_caption(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, w: f32) {
        let bar = Rect::new(0.0, 0.0, w, CAPTION_H);
        c.fill(bar, 0.0, BAR);
        let btns_x = window_buttons(c, f, bar);
        // "Commands" stands left of the window buttons (the design's gap of 8 and margin of 6), the tabs have the room before it
        let cmd_font = Font::new(12.5, 400);
        let commands = t!("Команды", "Commands", ja: "コマンド", pt: "Comandos", zh: "命令");
        let cmd_w = 10.0 + 13.0 + 7.0 + c.measure(commands, cmd_font).ceil() + 10.0;
        let cmd = Rect::new(btns_x - 14.0 - cmd_w, 8.0, cmd_w, 30.0);
        let hot = f.item(ID_COMMANDS, cmd);
        f.hand();
        f.tip(t!("Палитра команд (Ctrl+Shift+P)", "Command palette (Ctrl+Shift+P)", ja: "コマンドパレット (Ctrl+Shift+P)", pt: "Paleta de comandos (Ctrl+Shift+P)", zh: "命令面板 (Ctrl+Shift+P)"));
        let open = f32::from(matches!(self.over, Some(super::over::Over::Palette(_))));
        c.transformed(cmd.cx(), cmd.cy(), 1.0 - 0.06 * hot.press, 0.0, 0.0, |c| {
            c.fill(cmd, 8.0, ink(0.08 * hot.hover.max(open)));
            let tone = T2.mix(T1, hot.hover);
            c.icon(GLASS, (cmd.x + 10.0 + 6.5, cmd.cy()), 13.0, 2.2, tone, 0.0);
            c.text(commands, Rect::new(cmd.x + 30.0, cmd.y, cmd_w - 30.0, cmd.h), cmd_font, tone, Align::Start);
        });
        let x0 = 10.0;
        let avail = (cmd.x - 8.0 - x0 - 50.0 - 2.0).max(60.0);
        let n = self.tabs.len().min(MAX_TABS);
        let labels: Vec<String> = self.tabs.iter().take(n).map(|t| t.title(&self.home)).collect();
        let natural: Vec<f32> = labels
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let font = Font::new(13.0, if i == self.active { 600 } else { 500 });
                (9.0 + 16.0 + 8.0 + c.measure(l, font) + 8.0 + 22.0 + 4.0).min(220.0)
            })
            .collect();
        let total: f32 = natural.iter().sum::<f32>() + 2.0 * n.saturating_sub(1) as f32;
        let k = if total > avail { (avail - 2.0 * n.saturating_sub(1) as f32) / natural.iter().sum::<f32>() } else { 1.0 };
        self.bar.tabs.clear();
        let mut x = x0;
        for i in 0..n {
            let tw = (natural[i] * k).max(44.0);
            let r = Rect::new(x, 7.0, tw, 32.0);
            self.bar.tabs.push(r);
            let on = i == self.active;
            let hot = f.item(ID_TAB + i as Id, r);
            let xr = Rect::new(r.x + r.w - 4.0 - 22.0, r.cy() - 11.0, 22.0, 22.0);
            let xhot = f.item(ID_TAB_X + i as Id, xr);
            f.hand();
            f.tip(close_tip());
            let hv = hot.hover.max(xhot.hover);
            c.fill(r, 9.0, if on { ink(0.10) } else { ink(0.06 * hv) });
            let tab = &self.tabs[i];
            let badge = (r.x + 9.0 + 8.0, r.cy());
            if tab.busy() {
                spinner(c, f, badge, 6.5, 2.0);
            } else {
                chip_glyph(c, &tab.profile, badge, 16.0);
            }
            let label_w = (tw - 9.0 - 16.0 - 8.0 - 8.0 - 22.0 - 4.0).max(0.0);
            let font = Font::new(13.0, if on { 600 } else { 500 });
            c.text_fit(&labels[i], Rect::new(r.x + 33.0, r.y, label_w, r.h), font, if on { T1 } else { T2 }, Align::Start);
            let show = if on { 1.0 } else { hv };
            if show > 0.0 {
                c.fill(xr, 6.0, ink(0.12 * xhot.hover * show));
                c.icon(CLOSE_X, (xr.cx(), xr.cy()), 10.0, 2.8, T3.fade(show), 0.0);
            }
            if hot.focus {
                c.ring(r.inset(-1.0), 10.0, 2.0, focus_ring());
            }
            x += tw + 2.0;
        }
        // the new tab button and, beside it, the shell picker: one control of two halves
        let plus = Rect::new(x + 2.0, 8.0, 30.0, 30.0);
        let pick = Rect::new(plus.x + 30.0, 8.0, 20.0, 30.0);
        self.bar.new_tab = plus;
        self.bar.picker = pick;
        let hot = f.item(ID_NEWTAB, plus);
        f.hand();
        f.tip(tf!("Новая вкладка \u{b7} {} (Ctrl+Shift+T)", "New tab \u{b7} {} (Ctrl+Shift+T)", ja: "新しいタブ \u{b7} {} (Ctrl+Shift+T)", pt: "Nova aba \u{b7} {} (Ctrl+Shift+T)", zh: "新建标签页 \u{b7} {} (Ctrl+Shift+T)", self.profiles.get(self.default).map_or("", |p| p.name.as_str())));
        c.transformed(plus.cx(), plus.cy(), 1.0 - 0.06 * hot.press, 0.0, 0.0, |c| {
            c.fill(plus, 8.0, ink(0.08 * hot.hover));
            c.icon(PLUS, (plus.cx(), plus.cy()), 14.0, 2.4, T2, 0.0);
        });
        let hot = f.item(ID_PICKER, pick);
        f.hand();
        f.tip(t!("Выбрать оболочку", "Choose a shell", ja: "シェルを選択", pt: "Escolher um shell", zh: "选择 shell"));
        let open = f32::from(matches!(self.over, Some(super::over::Over::Picker(_))));
        c.fill(pick, 8.0, ink(0.08 * hot.hover.max(open)));
        c.icon(CHEVRON, (pick.cx(), pick.cy()), 10.0, 3.0, T3, 0.0);
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the strip under the grid

    fn paint_footer(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, r: Rect) {
        let Some(tab) = self.tabs.get(self.active) else { return };
        let card = Rect::new(r.x + 10.0, r.y + 8.0, r.w - 20.0, 30.0);
        c.fill(card, 12.0, ink(0.035));
        c.ring(card, 12.0, 1.0, ink(0.06));
        let (chip, soft) = (look::chip(tab.profile.kind), look::chip(tab.profile.kind).soft);
        let mono = c.mono_cell(11.5, 1.0);
        let mono_y = card.cy() - mono.1 / 2.0;

        // the shell's chip: its two letters and its name
        let glyph_cell = c.mono_cell(11.0, 1.0);
        let gw = glyph_cell.0 * tab.profile.glyph().chars().count() as f32;
        let name_font = Font::new(11.0, 500);
        let nw = c.measure(&tab.profile.name, name_font).ceil();
        let wide = card.w > 560.0;
        let chip_w = 7.0 + gw + if wide { 6.0 + nw } else { 0.0 } + 7.0;
        let chip_r = Rect::new(card.x + 12.0, card.cy() - 10.0, chip_w, 20.0);
        c.fill(chip_r, 6.0, soft);
        let ink_chip = chip.fg.mix(T1, 0.45);
        c.mono_text(tab.profile.glyph(), chip_r.x + 7.0, card.cy() - glyph_cell.1 / 2.0, glyph_cell, 11.0, true, false, ink_chip);
        if wide {
            c.text(&tab.profile.name, Rect::new(chip_r.x + 7.0 + gw + 6.0, chip_r.y, nw + 2.0, chip_r.h), name_font, ink_chip, Align::Start);
        }
        f.item(-9999 + self.ids, chip_r);
        f.tip(tab.profile.name.clone());

        // the right end first: what runs, or how the session ended, or what to try
        let right = card.x + card.w - 12.0;
        let mut left_end = right;
        if let Some(code) = tab.exit {
            let (text, tone) = if tab.failed.is_some() {
                (t!("Не запущена", "Did not start", ja: "起動しませんでした", pt: "Não iniciou", zh: "未启动").to_owned(), true)
            } else if code == 0 {
                (t!("Завершена", "Ended", ja: "終了しました", pt: "Encerrado", zh: "已结束").to_owned(), false)
            } else {
                (tf!("Код выхода {}", "Exit {}", ja: "終了コード {}", pt: "Saída {}", zh: "退出码 {}", code), true)
            };
            let font = Font::new(12.0, 500);
            let hint_font = Font::new(11.5, 400);
            let hint = t!("Enter запускает её снова \u{b7} Ctrl+Shift+W закрывает вкладку", "Enter starts it again \u{b7} Ctrl+Shift+W closes the tab", ja: "Enter で再起動 \u{b7} Ctrl+Shift+W でタブを閉じる", pt: "Enter inicia novamente \u{b7} Ctrl+Shift+W fecha a aba", zh: "Enter 重新启动 \u{b7} Ctrl+Shift+W 关闭标签页");
            let hw = c.measure(hint, hint_font).ceil();
            if card.w > 760.0 {
                c.text(hint, Rect::new(right - hw, card.y, hw, card.h), hint_font, T4, Align::Start);
                left_end -= hw + 12.0;
            }
            let pw = c.measure(&text, font).ceil() + 14.0 + 16.0;
            let pill = Rect::new(left_end - pw, card.cy() - 10.0, pw, 20.0);
            let ink_p = if tone { look::RED } else { T2 };
            c.fill(pill, 6.0, if tone { Rgba::css(229, 72, 77, 0.14) } else { ink(0.08) });
            c.icon(if tone { "M7 7l10 10M17 7L7 17" } else { "M7 5v14M17 5v14" }, (pill.x + 12.0, pill.cy()), 11.0, 2.6, ink_p, 0.0);
            c.text(&text, Rect::new(pill.x + 22.0, pill.y, pw - 22.0, pill.h), font, ink_p, Align::Start);
            left_end = pill.x - 10.0;
        } else if tab.running().is_some() {
            let kbd = "Ctrl+C";
            let kbd_cell = c.mono_cell(11.0, 1.0);
            let kw = kbd_cell.0 * kbd.len() as f32 + 12.0;
            let kr = Rect::new(right - kw, card.cy() - 9.0, kw, 18.0);
            c.ring(kr, 5.0, 1.0, ink(0.14));
            c.mono_text(kbd, kr.x + 6.0, kr.cy() - kbd_cell.1 / 2.0, kbd_cell, 11.0, false, false, T3);
            let label = t!("Выполняется", "Running", ja: "実行中", pt: "Em execução", zh: "正在运行");
            let font = Font::new(12.0, 400);
            let lw = c.measure(label, font).ceil();
            c.text(label, Rect::new(kr.x - 8.0 - lw, card.y, lw, card.h), font, T2, Align::Start);
            spinner(c, f, (kr.x - 8.0 - lw - 8.0 - 6.5, card.cy()), 6.0, 2.0);
            left_end = kr.x - 8.0 - lw - 8.0 - 13.0 - 10.0;
        } else {
            let hint = match tab.profile.kind {
                super::backend::Kind::Cmd => t!("Tab дополняет \u{b7} \u{2191} история \u{b7} F7 список истории", "Tab completes \u{b7} \u{2191} history \u{b7} F7 history list", ja: "Tab で補完 \u{b7} \u{2191} 履歴 \u{b7} F7 履歴一覧", pt: "Tab completa \u{b7} \u{2191} histórico \u{b7} F7 lista do histórico", zh: "Tab 补全 \u{b7} \u{2191} 历史记录 \u{b7} F7 历史记录列表"),
                _ => t!("Tab дополняет \u{b7} \u{2191} история \u{b7} Ctrl+R поиск", "Tab completes \u{b7} \u{2191} history \u{b7} Ctrl+R search", ja: "Tab で補完 \u{b7} \u{2191} 履歴 \u{b7} Ctrl+R 検索", pt: "Tab completa \u{b7} \u{2191} histórico \u{b7} Ctrl+R pesquisar", zh: "Tab 补全 \u{b7} \u{2191} 历史记录 \u{b7} Ctrl+R 搜索"),
            };
            let font = Font::new(11.5, 400);
            let hw = c.measure(hint, font).ceil();
            if card.w > 760.0 && self.settings.hints {
                c.text(hint, Rect::new(right - hw, card.y, hw, card.h), font, T4, Align::Start);
                left_end -= hw + 12.0;
            }
        }

        // the folder and the branch between them
        let mut x = chip_r.x + chip_r.w + 10.0;
        let cwd = tab.cwd.as_deref().map(|p| short_path(p, &self.home)).or_else(|| tab.folder.as_ref().map(|p| short_path(&p.to_string_lossy(), &self.home)));
        if let Some(path) = cwd {
            let branch = tab.branch.as_deref();
            let branch_w = branch.map_or(0.0, |b| 17.0 + mono.0 * b.chars().count() as f32 + 10.0);
            let room = (left_end - x - branch_w).max(0.0);
            let max = (room / mono.0).floor() as usize;
            let shown = tail(&path, max);
            c.mono_text(&shown, x, mono_y, mono, 11.5, false, false, T2);
            x += mono.0 * shown.chars().count() as f32 + 10.0;
            if let Some(b) = branch
                && x + branch_w - 10.0 <= left_end + 1.0
            {
                c.icon(BRANCH, (x + 6.0, card.cy()), 12.0, 2.0, T3, 0.0);
                c.mono_text(b, x + 17.0, mono_y, mono, 11.5, false, false, T3);
            }
        }
    }
}

fn close_tip() -> &'static str {
    t!("Закрыть вкладку (Ctrl+Shift+W)", "Close tab (Ctrl+Shift+W)", ja: "タブを閉じる (Ctrl+Shift+W)", pt: "Fechar aba (Ctrl+Shift+W)", zh: "关闭标签页 (Ctrl+Shift+W)")
}

/// A shell's chip: its plate and its letters, `size` big (the tab's badge and the picker's rows).
pub(super) fn chip_glyph(c: &mut Canvas<'_>, p: &Profile, at: (f32, f32), size: f32) {
    let col = look::chip(p.kind).bg;
    let plate = Rect::new(at.0 - size / 2.0, at.1 - size / 2.0, size, size);
    c.fill(plate, 4.0, look::plain(col));
    let g = p.glyph();
    let cell = c.mono_cell(8.5, 1.0);
    let w = cell.0 * g.chars().count() as f32;
    c.mono_text(g, at.0 - w / 2.0, at.1 - cell.1 / 2.0, cell, 8.5, true, false, Rgba::pure_white(1.0));
}
