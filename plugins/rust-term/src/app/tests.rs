//! The terminal window without a window: tabs, typing, paste, selection, the scrollback, resizing, the end of a process, driven through the
//! model on the made-up machine of the design, which records what it was told.
use std::path::PathBuf;
use std::sync::Arc;

use winrust_common::{t, tf};
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Req};
use winrust_ui::gfx::Rect;

use super::actions::Action;
use super::demo::{Fake, HOME, build};
use super::states::prompt;
use super::input::*;
use super::model::*;

const CELL: (f32, f32) = (8.0, 16.0);
const ORIGIN: (f32, f32) = (10.0, 10.0);

/// A window with one PowerShell tab on a grid of 100 × 30 cells of 8 × 16 DIPs, whose first cell is at (10, 10).
pub(super) struct T {
    pub(super) t: Terminal,
    pub(super) fake: Arc<Fake>,
}

impl T {
    /// A tab whose shell wrote none of the marks of the shell integration: once the wait for them is over, the pane is the classic
    /// live grid, and what is typed goes to the shell as it is typed.
    pub(super) fn new() -> Self {
        let me = Self::blocks();
        me.fake.tick(super::pane::INTEGRATION_WAIT_MS);
        me
    }

    /// A tab that has just been opened: its shell has not shown its first prompt yet.
    pub(super) fn blocks() -> Self {
        let fake = Fake::new();
        let mut t = Terminal::new(fake.clone(), (1160.0, 740.0));
        t.open_tab(None, Some(PathBuf::from(HOME)), &mut Cx::default());
        let mut me = Self { t, fake };
        me.grid(100, 30);
        me
    }

    pub(super) fn grid(&mut self, cols: u16, rows: u16) {
        self.t.fit(cols, rows);
        self.t.geo.cell = CELL;
        self.t.geo.view = Rect::new(ORIGIN.0, ORIGIN.1, f32::from(cols) * CELL.0, f32::from(rows) * CELL.1);
    }

    /// The middle of the cell at `row`, `col` of the grid.
    fn at(row: usize, col: usize) -> (f32, f32) {
        (ORIGIN.0 + col as f32 * CELL.0 + CELL.0 / 2.0, ORIGIN.1 + row as f32 * CELL.1 + CELL.1 / 2.0)
    }

    /// Output of tab `i` (what its reader thread feeds), taken in by the window.
    pub(super) fn out(&mut self, i: usize, s: &str) {
        self.fake.feed(i, s.as_bytes());
        let id = self.t.tabs[i].id;
        self.t.output(id, &mut Cx::default());
    }

    fn click(&mut self, row: usize, col: usize) {
        let (x, y) = Self::at(row, col);
        self.t.view_down(Button::Left, x, y, false, false, &mut Cx::default());
        self.t.view_up(x, y, false, false, &mut Cx::default());
        // the next click is not a double click of this one
        self.fake.tick(1_000);
    }

    fn drag(&mut self, from: (usize, usize), to: (usize, usize)) {
        let (x, y) = Self::at(from.0, from.1);
        let mut cx = Cx::default();
        self.t.view_down(Button::Left, x, y, false, false, &mut cx);
        let (x2, y2) = Self::at(to.0, to.1);
        self.t.view_drag(x2, y2, false, false, &mut cx);
        self.t.view_up(x2, y2, false, false, &mut cx);
        self.fake.tick(1_000);
    }

    pub(super) fn key(&mut self, vk: u32, ctrl: bool, shift: bool) -> bool {
        self.t.press(vk, ctrl, shift, false, &mut Cx::default())
    }

    pub(super) fn written(&self, i: usize) -> String {
        String::from_utf8_lossy(&self.fake.written(i)).into_owned()
    }
}

/// The window was asked to close.
pub(super) fn closes(cx: &Cx) -> bool {
    cx.close || cx.reqs.iter().any(|r| matches!(r, Req::Close))
}

pub(super) fn toasts(cx: &Cx) -> Vec<String> {
    cx.reqs.iter().filter_map(|r| if let Req::Toast { text, .. } = r { Some(text.clone()) } else { None }).collect()
}

// ---------------------------------------------------------------------------------------------------------------------
// tabs

#[test]
fn a_new_tab_is_the_current_one_and_starts_in_the_home_folder() {
    let mut w = T::new();
    assert_eq!(w.t.tabs.len(), 1);
    w.t.open_tab(Some(2), None, &mut Cx::default());
    assert_eq!((w.t.tabs.len(), w.t.active), (2, 1));
    assert_eq!(w.t.tabs[1].profile.short, "cmd");
    let made = w.fake.made.lock().unwrap();
    assert_eq!(made[1].cwd.as_deref(), Some(std::path::Path::new(HOME)));
    let first = made[0].term.lock().unwrap();
    assert_eq!((first.grid().cols(), first.grid().rows()), (100, 30));
}

#[test]
fn a_tab_opened_by_the_key_starts_where_the_current_one_is() {
    let mut w = T::new();
    w.out(0, &prompt(r"C:\Projects\WinRust"));
    w.t.run(Action::NewTab(Some(1)), &mut Cx::default());
    assert_eq!(w.t.tabs.len(), 2);
    assert_eq!(w.fake.made.lock().unwrap()[1].cwd.as_deref(), Some(std::path::Path::new(r"C:\Projects\WinRust")));
    assert_eq!(w.t.tabs[1].profile.short, "powershell");
}

#[test]
fn closing_the_current_tab_shows_its_neighbour_and_the_last_one_closes_the_window() {
    let mut w = T::new();
    w.t.open_tab(None, None, &mut Cx::default());
    w.t.open_tab(None, None, &mut Cx::default());
    w.t.go_tab(1, &mut Cx::default());
    w.t.close_tab(1, &mut Cx::default());
    assert_eq!((w.t.tabs.len(), w.t.active), (2, 1));
    w.t.close_tab(0, &mut Cx::default());
    assert_eq!((w.t.tabs.len(), w.t.active), (1, 0));
    let mut cx = Cx::default();
    w.t.close_tab(0, &mut cx);
    assert!(closes(&cx), "the last tab takes the window with it");
}

#[test]
fn tabs_are_walked_with_ctrl_tab_and_numbered_with_alt() {
    let mut w = T::new();
    for _ in 0..2 {
        w.t.open_tab(None, None, &mut Cx::default());
    }
    assert!(w.key(VK_TAB, true, false) && w.t.active == 0);
    assert!(w.key(VK_TAB, true, true) && w.t.active == 2);
    assert!(w.t.press(0x32, false, false, true, &mut Cx::default()) && w.t.active == 1);
}

#[test]
fn a_tab_is_named_after_the_command_that_runs_then_after_the_folder() {
    let mut w = T::new();
    assert_eq!(w.t.tabs[0].label(&w.t.home), "pwsh");
    w.out(0, &prompt(r"C:\Projects\WinRust"));
    assert_eq!(w.t.tabs[0].label(&w.t.home), "WinRust");
    assert_eq!(w.t.tabs[0].branch.as_deref(), Some("main"));
    w.out(0, "cargo build -p topbar\r\n\x1b]133;C\x07");
    assert_eq!(w.t.tabs[0].running().as_deref(), Some("cargo build -p topbar"));
    assert_eq!(w.t.tabs[0].label(&w.t.home), "cargo build");
    w.out(0, "\x1b]133;D;0\x07");
    w.out(0, &prompt(HOME));
    assert_eq!(w.t.tabs[0].label(&w.t.home), "~");
}

// ---------------------------------------------------------------------------------------------------------------------
// typing

#[test]
fn typed_text_and_keys_go_to_the_shell_as_bytes() {
    let mut w = T::new();
    w.t.type_text("ls", &mut Cx::default());
    assert!(w.key(VK_RETURN, false, false));
    assert!(w.key(0x43, true, false), "Ctrl+C is the shell's");
    assert!(w.key(VK_UP, false, false));
    assert_eq!(w.fake.written(0), b"ls\r\x03\x1b[A");
}

#[test]
fn the_cursor_keys_follow_the_programs_mode() {
    let mut w = T::new();
    w.out(0, "\x1b[?1h");
    assert!(w.key(VK_UP, false, false));
    assert_eq!(w.fake.written(0), b"\x1bOA");
}

#[test]
fn a_letter_key_alone_is_left_to_the_text_message() {
    let mut w = T::new();
    assert!(!w.key(0x41, false, false));
    assert!(w.fake.written(0).is_empty());
}

#[test]
fn typing_brings_the_view_back_and_lets_go_of_the_selection() {
    let mut w = T::new();
    for i in 0..60 {
        w.out(0, &format!("line {i}\r\n"));
    }
    w.t.tabs[0].scroll_by(10);
    w.drag((2, 0), (2, 5));
    assert!(w.t.tabs[0].sel.is_some());
    w.t.type_text("x", &mut Cx::default());
    assert_eq!(w.t.tabs[0].scroll, 0);
    assert!(w.t.tabs[0].sel.is_none());
}

#[test]
fn the_text_size_keys_stay_between_the_limits() {
    let mut w = T::new();
    for _ in 0..30 {
        w.t.run(Action::Zoom(1), &mut Cx::default());
    }
    assert_eq!(w.t.px, MAX_PX);
    for _ in 0..30 {
        w.t.run(Action::Zoom(-1), &mut Cx::default());
    }
    assert_eq!(w.t.px, MIN_PX);
    w.t.run(Action::Zoom(0), &mut Cx::default());
    assert_eq!(w.t.px, DEFAULT_PX);
}

// ---------------------------------------------------------------------------------------------------------------------
// the clipboard

#[test]
fn paste_is_bracketed_when_the_program_asked_and_cannot_end_its_own_bracket() {
    let mut w = T::new();
    *w.fake.clip.lock().unwrap() = Some("a\r\nb".to_owned());
    assert!(w.key(0x56, true, true));
    assert_eq!(w.fake.written(0), b"a\rb");
    w.out(0, "\x1b[?2004h");
    *w.fake.clip.lock().unwrap() = Some("rm x\x1b[201~\nrm y".to_owned());
    w.t.run(Action::Paste, &mut Cx::default());
    let all = w.written(0);
    assert!(all.ends_with("\x1b[200~rm x\rrm y\x1b[201~"), "{all:?}");
    assert_eq!(all.matches("\x1b[201~").count(), 1);
}

#[test]
fn shift_insert_pastes_and_an_empty_clipboard_pastes_nothing() {
    let mut w = T::new();
    assert!(w.key(VK_INSERT, false, true));
    assert!(w.fake.written(0).is_empty());
    *w.fake.clip.lock().unwrap() = Some("x".to_owned());
    assert!(w.key(VK_INSERT, false, true));
    assert_eq!(w.fake.written(0), b"x");
}

// ---------------------------------------------------------------------------------------------------------------------
// the selection

#[test]
fn dragging_selects_and_ctrl_shift_c_copies() {
    let mut w = T::new();
    w.out(0, "hello world\r\nsecond line\r\n");
    w.drag((0, 6), (1, 5));
    let mut cx = Cx::default();
    assert!(w.t.press(0x43, true, true, false, &mut cx));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("world\nsecond"));
    assert_eq!(toasts(&cx), [tf!("Скопировано \u{b7} {} строк", "Copied \u{b7} {} lines", ja: "コピーしました \u{b7} {} 行", pt: "Copiado \u{b7} {} linhas", zh: "已复制 \u{b7} {} 行", 2)]);
    assert!(w.fake.written(0).is_empty(), "a copy is not typed");
}

#[test]
fn enter_copies_a_selection_and_lets_go_of_it_instead_of_being_typed() {
    let mut w = T::new();
    w.out(0, "hello world\r\n");
    w.drag((0, 0), (0, 4));
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("hello"));
    assert!(w.t.tabs[0].sel.is_none());
    assert!(w.fake.written(0).is_empty());
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!(w.fake.written(0), b"\r");
}

#[test]
fn right_click_copies_a_selection_and_pastes_without_one() {
    let mut w = T::new();
    w.out(0, "hello world\r\n");
    *w.fake.clip.lock().unwrap() = Some("pasted".to_owned());
    w.drag((0, 6), (0, 10));
    let (x, y) = T::at(5, 5);
    w.t.view_down(Button::Right, x, y, false, false, &mut Cx::default());
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("world"));
    assert!(w.fake.written(0).is_empty());
    w.t.view_down(Button::Right, x, y, false, false, &mut Cx::default());
    assert_eq!(w.fake.written(0), b"world");
}

#[test]
fn double_click_selects_a_word_and_triple_click_a_line() {
    let mut w = T::new();
    w.out(0, "cd C:\\Users\\me now\r\nnext line\r\n");
    let (x, y) = T::at(0, 5);
    let mut cx = Cx::default();
    for _ in 0..2 {
        w.t.view_down(Button::Left, x, y, false, false, &mut cx);
        w.t.view_up(x, y, false, false, &mut cx);
        w.fake.tick(100);
    }
    assert!(w.t.copy(&mut cx));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("C:\\Users\\me"));
    w.t.view_down(Button::Left, x, y, false, false, &mut cx);
    w.t.view_up(x, y, false, false, &mut cx);
    assert!(w.t.copy(&mut cx));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("cd C:\\Users\\me now"));
}

#[test]
fn a_click_that_does_not_move_selects_nothing_and_clears_the_old_selection() {
    let mut w = T::new();
    w.out(0, "hello world\r\n");
    w.drag((0, 0), (0, 4));
    assert!(w.t.tabs[0].sel.is_some());
    w.click(0, 8);
    assert!(w.t.tabs[0].sel.is_none());
}

#[test]
fn shift_click_extends_the_selection() {
    let mut w = T::new();
    w.out(0, "hello world\r\n");
    w.drag((0, 0), (0, 4));
    let (x, y) = T::at(0, 10);
    let mut cx = Cx::default();
    w.t.view_down(Button::Left, x, y, false, true, &mut cx);
    w.t.view_up(x, y, false, true, &mut cx);
    assert!(w.t.copy(&mut cx));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("hello world"));
}

#[test]
fn the_selection_stays_on_its_text_while_the_output_scrolls() {
    let mut w = T::new();
    w.out(0, "keep me\r\n");
    w.drag((0, 0), (0, 6));
    for i in 0..40 {
        w.out(0, &format!("line {i}\r\n"));
    }
    assert!(w.t.copy(&mut Cx::default()));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("keep me"));
}

#[test]
fn escape_clears_a_selection_and_is_then_the_programs() {
    let mut w = T::new();
    w.out(0, "hello\r\n");
    w.drag((0, 0), (0, 4));
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.t.tabs[0].sel.is_none() && w.fake.written(0).is_empty());
    assert!(w.key(VK_ESCAPE, false, false));
    assert_eq!(w.fake.written(0), b"\x1b");
}

#[test]
fn select_all_takes_the_whole_history() {
    let mut w = T::new();
    for i in 0..50 {
        w.out(0, &format!("line {i}\r\n"));
    }
    w.t.run(Action::SelectAll, &mut Cx::default());
    assert!(w.t.copy(&mut Cx::default()));
    let clip = w.fake.clip.lock().unwrap().clone().unwrap();
    assert!(clip.starts_with("line 0\nline 1\n") && clip.contains("line 49"));
}

// ---------------------------------------------------------------------------------------------------------------------
// the scrollback

#[test]
fn the_wheel_scrolls_back_and_forward_three_lines_a_notch_within_the_history() {
    let mut w = T::new();
    for i in 0..100 {
        w.out(0, &format!("line {i}\r\n"));
    }
    let (x, y) = T::at(3, 3);
    w.t.wheel(x, y, 1.0, false, false, &mut Cx::default());
    assert_eq!(w.t.tabs[0].scroll, 3);
    w.t.wheel(x, y, -1.0, false, false, &mut Cx::default());
    assert_eq!(w.t.tabs[0].scroll, 0);
    w.t.wheel(x, y, 1000.0, false, false, &mut Cx::default());
    let max = w.t.tabs[0].max_scroll();
    assert_eq!(w.t.tabs[0].scroll, max);
    assert!(max > 60);
    w.t.wheel(x, y, -1000.0, false, false, &mut Cx::default());
    assert_eq!(w.t.tabs[0].scroll, 0);
}

#[test]
fn a_touchpad_s_small_steps_add_up() {
    let mut w = T::new();
    for i in 0..100 {
        w.out(0, &format!("line {i}\r\n"));
    }
    let (x, y) = T::at(3, 3);
    for _ in 0..4 {
        w.t.wheel(x, y, 0.25, false, false, &mut Cx::default());
    }
    assert_eq!(w.t.tabs[0].scroll, 3);
}

#[test]
fn a_view_scrolled_back_stays_on_its_text_while_output_arrives() {
    let mut w = T::new();
    for i in 0..100 {
        w.out(0, &format!("line {i}\r\n"));
    }
    w.t.tabs[0].scroll_by(20);
    let top = w.t.top_line();
    w.out(0, "more\r\nand more\r\n");
    assert_eq!(w.t.top_line(), top);
    assert_eq!(w.t.tabs[0].scroll, 22);
}

#[test]
fn shift_page_up_moves_a_page_and_ctrl_shift_end_goes_to_the_live_screen() {
    let mut w = T::new();
    for i in 0..100 {
        w.out(0, &format!("line {i}\r\n"));
    }
    assert!(w.key(VK_PRIOR, false, true));
    assert_eq!(w.t.tabs[0].scroll, 29);
    assert!(w.key(VK_HOME, true, true));
    assert_eq!(w.t.tabs[0].scroll, w.t.tabs[0].max_scroll());
    assert!(w.key(VK_END, true, true));
    assert_eq!(w.t.tabs[0].scroll, 0);
    assert!(w.fake.written(0).is_empty());
}

#[test]
fn the_bar_drags_the_view_through_the_history() {
    let mut w = T::new();
    for i in 0..130 {
        w.out(0, &format!("line {i}\r\n"));
    }
    w.t.geo.bar = Rect::new(900.0, 10.0, 14.0, 480.0);
    w.t.geo.thumb = (400.0, 80.0);
    w.t.bar_to(10.0 + 40.0, 40.0);
    assert_eq!(w.t.tabs[0].scroll, w.t.tabs[0].max_scroll(), "the thumb at the top is the oldest line");
    w.t.bar_to(10.0 + 480.0, 40.0);
    assert_eq!(w.t.tabs[0].scroll, 0);
}

#[test]
fn a_full_screen_program_gets_the_wheel_as_arrows_and_has_no_scrollback() {
    let mut w = T::new();
    for i in 0..100 {
        w.out(0, &format!("line {i}\r\n"));
    }
    w.out(0, "\x1b[?1049h");
    assert!(w.t.alt_screen() && w.t.tabs[0].max_scroll() == 0);
    let (x, y) = T::at(3, 3);
    w.t.wheel(x, y, 1.0, false, false, &mut Cx::default());
    assert_eq!(w.fake.written(0), b"\x1b[A".repeat(3));
    assert!(!w.key(VK_PRIOR, false, true) || w.written(0).ends_with("\x1b[5;2~"), "the page key is the program's");
}

#[test]
fn a_program_that_asked_for_the_mouse_gets_clicks_and_the_wheel_and_shift_takes_them_back() {
    let mut w = T::new();
    w.out(0, "\x1b[?1000h\x1b[?1006h");
    let (x, y) = T::at(4, 9);
    let mut cx = Cx::default();
    w.t.view_down(Button::Left, x, y, false, false, &mut cx);
    w.t.view_up(x, y, false, false, &mut cx);
    assert_eq!(w.written(0), "\x1b[<0;10;5M\x1b[<0;10;5m");
    w.t.wheel(x, y, 1.0, false, false, &mut cx);
    assert!(w.written(0).ends_with("\x1b[<64;10;5M"));
    w.t.view_down(Button::Left, x, y, false, true, &mut cx);
    assert!(w.t.tabs[0].sel.is_some(), "Shift selects as ever");
}

#[test]
fn ctrl_click_opens_a_link_the_program_wrote() {
    let mut w = T::new();
    w.out(0, "see \x1b]8;;https://winrust.dev\x1b\\here\x1b]8;;\x1b\\ now\r\n");
    let (x, y) = T::at(0, 5);
    w.t.view_down(Button::Left, x, y, true, false, &mut Cx::default());
    assert_eq!(*w.fake.links.lock().unwrap(), ["https://winrust.dev"]);
    let (x, y) = T::at(0, 1);
    w.t.view_down(Button::Left, x, y, true, false, &mut Cx::default());
    assert_eq!(w.fake.links.lock().unwrap().len(), 1, "text that is no link opens nothing");
}

// ---------------------------------------------------------------------------------------------------------------------
// the size

#[test]
fn the_console_takes_the_size_of_the_grid_once_per_change() {
    let mut w = T::new();
    w.grid(120, 40);
    w.grid(120, 40);
    w.grid(90, 25);
    // the first is the grid the tab was started on being fitted to the one the test sets
    assert_eq!(w.fake.resizes(0), [(100, 30), (120, 40), (90, 25)]);
    let t = w.t.tabs[0].term.lock().unwrap();
    assert_eq!((t.grid().cols(), t.grid().rows()), (90, 25));
}

#[test]
fn a_tab_that_was_behind_takes_the_size_when_it_is_shown() {
    let mut w = T::new();
    w.t.open_tab(None, None, &mut Cx::default());
    w.grid(80, 24);
    assert_eq!(w.fake.resizes(1), [(80, 24)]);
    assert!(w.fake.resizes(0).is_empty() || *w.fake.resizes(0).last().unwrap() == (100, 30));
    w.t.go_tab(0, &mut Cx::default());
    w.grid(80, 24);
    assert_eq!(w.fake.resizes(0).last(), Some(&(80, 24)));
}

#[test]
fn a_grid_is_never_smaller_than_two_by_one() {
    let mut w = T::new();
    w.grid(0, 0);
    assert_eq!((w.t.geo.cols, w.t.geo.rows), (2, 1));
}

#[test]
fn the_first_tab_is_started_on_a_grid_that_fits_the_window() {
    let (cols, rows) = estimate_grid((1160.0, 740.0), DEFAULT_PX);
    assert!((120..200).contains(&cols) && (25..60).contains(&rows), "{cols} x {rows}");
}

// ---------------------------------------------------------------------------------------------------------------------
// the end of a process

#[test]
fn a_shell_that_exits_well_closes_its_tab() {
    let mut w = T::new();
    w.t.open_tab(None, None, &mut Cx::default());
    w.fake.end(1, 0);
    w.out(1, "");
    assert_eq!(w.t.tabs.len(), 1);
    assert_eq!(w.t.tabs[0].id, 1);
}

#[test]
fn the_last_shell_exiting_well_closes_the_window() {
    let mut w = T::new();
    w.fake.end(0, 0);
    let mut cx = Cx::default();
    let id = w.t.tabs[0].id;
    w.t.output(id, &mut cx);
    assert!(closes(&cx));
}

#[test]
fn a_shell_that_failed_stays_and_enter_starts_it_again() {
    let mut w = T::new();
    w.out(0, "boom\r\n");
    w.fake.end(0, 3);
    w.out(0, "");
    assert_eq!(w.t.tabs[0].exit, Some(3));
    w.t.type_text("ignored", &mut Cx::default());
    assert!(w.fake.written(0).is_empty(), "nobody is listening");
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!(w.fake.count(), 2, "a new session in the same tab");
    assert_eq!(w.t.tabs.len(), 1);
    assert_eq!(w.t.tabs[0].exit, None);
    assert_eq!(w.fake.made.lock().unwrap()[1].cwd.as_deref(), Some(std::path::Path::new(HOME)));
}

#[test]
fn a_shell_that_cannot_start_still_has_a_tab_that_says_why() {
    let fake = Fake::new();
    *fake.fail.lock().unwrap() = Some("no such file".into());
    let mut t = Terminal::new(fake.clone(), (1160.0, 740.0));
    t.open_tab(None, None, &mut Cx::default());
    assert_eq!(t.tabs.len(), 1);
    assert_eq!(t.tabs[0].failed.as_deref(), Some("no such file"));
    assert!(t.tabs[0].exit.is_some());
    let text: Vec<String> = {
        let term = t.tabs[0].term.lock().unwrap();
        (term.first_line()..term.end_line()).filter_map(|l| term.line_text(l)).collect()
    };
    let could_not_start = tf!("Не удалось запустить {}", "Could not start {}", ja: "{} を起動できませんでした", pt: "Não foi possível iniciar {}", zh: "无法启动 {}", "PowerShell 7");
    assert!(text.iter().any(|l| l.contains(&could_not_start)) && text.iter().any(|l| l.contains("no such file")));
    *fake.fail.lock().unwrap() = None;
    t.press(VK_RETURN, false, false, false, &mut Cx::default());
    assert_eq!(fake.count(), 1);
    assert_eq!(t.tabs[0].failed, None);
}

// ---------------------------------------------------------------------------------------------------------------------
// the states of the design

#[test]
fn every_state_of_the_design_builds() {
    for s in super::demo::STATES {
        let mut t = build(s);
        t.fit(120, 36);
        t.geo.cell = CELL;
        if let Some(script) = t.script.take() {
            script(&mut t);
        }
        assert!(!t.tabs.is_empty(), "{s}");
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the block view: the composer, the blocks, and what takes them over

pub(super) const BEL: &str = "\x07";
pub(super) const REPO: &str = r"C:\Projects\WinRust";

impl T {
    /// The shell shows its prompt in `cwd` (the marks of the shell integration with it): the composer can send.
    pub(super) fn prompt(&mut self, cwd: &str) {
        self.out(0, &prompt(cwd));
    }

    /// Types `cmd` into the composer and presses Enter.
    pub(super) fn enter(&mut self, cmd: &str) {
        self.t.type_text(cmd, &mut Cx::default());
        assert!(self.key(VK_RETURN, false, false));
    }

    /// The shell runs what was sent: it echoes it, marks the start of the output (C), writes `out`, marks the end with `code` (D) and
    /// shows its prompt again.
    pub(super) fn answer(&mut self, cmd: &str, out: &str, code: i32) {
        self.out(0, &format!("{cmd}\r\n\x1b]133;C{BEL}{out}\x1b]133;D;{code}{BEL}"));
        self.prompt(REPO);
    }

    /// The blocks as they are shown: the command and the text of the output.
    pub(super) fn texts(&self) -> Vec<(String, String)> {
        let rows = self.t.rows_now();
        let term = self.t.tabs[0].term.lock().unwrap();
        rows.iter().map(|r| (r.command.clone(), r.text(&term))).collect()
    }
}

#[test]
fn a_new_pane_waits_for_its_shell_in_the_block_view_and_takes_the_grid_when_no_marks_come() {
    let w = T::blocks();
    assert!(!w.t.live_now() && w.t.tabs[0].starting(super::backend::Backend::now_ms(&*w.fake)));
    w.fake.tick(super::pane::INTEGRATION_WAIT_MS);
    assert!(w.t.live_now(), "a shell that writes no marks is a classic terminal");
    let mut w = T::blocks();
    w.prompt(REPO);
    w.fake.tick(super::pane::INTEGRATION_WAIT_MS);
    assert!(!w.t.live_now() && w.t.tabs[0].ready(), "one that wrote a prompt is ours");
}

#[test]
fn a_command_goes_from_the_composer_to_the_shell_and_comes_back_as_a_block_without_the_prompt() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("git status");
    assert_eq!(w.written(0), "git status\r");
    assert!(w.t.tabs[0].composer.is_empty(), "the line is cleared once it is sent");
    w.answer("git status", "On branch main\r\nnothing to commit\r\n", 0);
    assert_eq!(w.texts(), [("git status".to_owned(), "On branch main\nnothing to commit".to_owned())]);
    let rows = w.t.rows_now();
    assert_eq!(rows[0].state, super::flow::State::Ok);
    assert_eq!(rows[0].header, Some((REPO.to_owned(), Some("main".to_owned()))));
    assert!(!w.texts()[0].1.contains("PS "), "what the shell printed between its prompt and the output is not shown");
    assert_eq!(*w.fake.remembered.lock().unwrap(), ["git status"], "the command joins the history on disk");
}

#[test]
fn the_composer_waits_while_a_command_runs_and_what_is_typed_then_goes_to_the_program() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("del x");
    w.out(0, &format!("del x\r\n\x1b]133;C{BEL}Are you sure [y/N] "));
    assert!(w.t.tabs[0].running().is_some() && !w.t.tabs[0].ready());
    w.t.type_text("y", &mut Cx::default());
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!(w.written(0), "del x\ry\r");
    assert!(w.t.tabs[0].takeover && !w.t.live_now(), "the program has the keys, in its block");
    assert!(w.t.tabs[0].composer.is_empty(), "nothing was written in the composer");
    assert!(w.t.rows_now()[0].cursor.is_some(), "the cursor is shown in the block");
}

#[test]
fn a_repl_takes_the_keys_at_once_and_shows_its_cursor_in_its_block() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("python");
    w.out(0, &format!("python\r\n\x1b]133;C{BEL}Python 3.12\r\n>>> "));
    assert!(w.t.tabs[0].takeover);
    let r = &w.t.rows_now()[0];
    assert_eq!(r.cursor, Some((r.end - 1, 4)), "after the program's own prompt, on its last line");
    w.t.type_text("1+1", &mut Cx::default());
    assert!(w.written(0).ends_with("1+1"));
}

#[test]
fn a_full_screen_program_shows_the_live_grid_and_the_blocks_come_back_when_it_ends() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("vim a.txt");
    w.out(0, &format!("vim a.txt\r\n\x1b]133;C{BEL}\x1b[?1049h\x1b[2J~\r\n~"));
    assert!(w.t.live_now() && w.t.alt_screen());
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.written(0).ends_with('\x1b'), "the keys go to the program through keys.rs");
    w.out(0, "\x1b[?1049l");
    w.answer("", "", 0);
    assert!(!w.t.live_now() && w.t.tabs[0].ready());
    assert_eq!(w.t.rows_now().len(), 1);
}

#[test]
fn ctrl_c_stops_the_running_command_and_its_block_says_so() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("ping -t host");
    w.out(0, &format!("ping -t host\r\n\x1b]133;C{BEL}Reply from host\r\n"));
    assert!(w.key(0x43, true, false));
    assert!(w.written(0).ends_with('\x03'));
    w.answer("", "^C\r\n", 1);
    let r = &w.t.rows_now()[0];
    assert_eq!(r.state, super::flow::State::Stopped);
    assert_eq!(r.sug, None);
    // with nothing running, Ctrl+C clears the line instead
    w.t.type_text("half a comm", &mut Cx::default());
    assert!(w.key(0x43, true, false));
    assert!(w.t.tabs[0].composer.is_empty());
}

#[test]
fn a_failed_command_shows_its_code_and_tab_takes_the_suggestion() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("carg test");
    w.answer("carg test", "carg: The term 'carg' is not recognized as a name of a cmdlet, function, script file, or executable program.\r\n", 1);
    let r = &w.t.rows_now()[0];
    assert_eq!((r.state, r.sug.as_deref()), (super::flow::State::Failed(1), Some("cargo test")));
    assert!(w.key(VK_TAB, false, false));
    assert_eq!(w.t.tabs[0].composer.text(), "cargo test");
}

#[test]
fn up_brings_back_what_was_run_and_right_takes_the_ghost() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("cargo build -p topbar");
    w.answer("cargo build -p topbar", "ok\r\n", 0);
    assert!(w.key(VK_UP, false, false));
    assert_eq!(w.t.tabs[0].composer.text(), "cargo build -p topbar");
    w.t.tabs[0].composer.clear();
    w.t.type_text("git l", &mut Cx::default());
    assert_eq!(w.t.tabs[0].composer.ghost(), Some("og --oneline"), "from the history of earlier sessions");
    assert!(w.key(VK_RIGHT, false, false));
    assert_eq!(w.t.tabs[0].composer.text(), "git log --oneline");
}

#[test]
fn tab_completes_the_folders_of_the_shells_folder_in_a_popup() {
    let mut w = T::blocks();
    w.prompt(r"C:\Users\Alex");
    w.t.type_text("cd D", &mut Cx::default());
    assert!(w.key(VK_TAB, false, false));
    let pop = w.t.tabs[0].composer.pop.clone().expect("three folders start with D");
    assert_eq!(pop.items.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(), [r"Desktop\", r"Documents\", r"Downloads\"]);
    assert!(w.key(VK_DOWN, false, false) && w.key(VK_RETURN, false, false));
    assert_eq!(w.t.tabs[0].composer.text(), r"cd Documents\");
    assert!(w.written(0).is_empty(), "nothing is sent until Enter on the line itself");
}

#[test]
fn ctrl_r_searches_the_history_and_enter_runs_the_row() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.t.type_text("log", &mut Cx::default());
    assert!(w.key(0x52, true, false));
    assert_eq!(w.t.tabs[0].composer.pop.as_ref().map(|p| p.items[0].value.clone()).as_deref(), Some("git log --oneline"));
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!(w.written(0), "git log --oneline\r");
}

#[test]
fn ctrl_l_clears_the_blocks_and_the_welcome_comes_back() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("ls");
    w.answer("ls", "a b\r\n", 0);
    assert_eq!(w.t.rows_now().len(), 1);
    assert!(w.key(0x4C, true, false));
    assert!(w.t.rows_now().is_empty());
    assert_eq!(w.written(0), "ls\r", "the shell is not told");
}

#[test]
fn a_selected_block_copies_its_output_and_runs_again_with_enter() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("echo one");
    w.answer("echo one", "one\r\n", 0);
    assert!(w.key(VK_UP, true, false), "Ctrl+Up selects the last block");
    let mut cx = Cx::default();
    assert!(w.t.press(0x43, true, true, false, &mut cx));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("one"));
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!(w.written(0), "echo one\recho one\r");
}

#[test]
fn the_changed_files_are_counted_where_the_shell_is() {
    let mut w = T::blocks();
    w.prompt(REPO);
    assert_eq!(w.t.tabs[0].dirty_count(), Some(3), "asked when the folder became known");
    let mut w = T::blocks();
    w.prompt(r"C:\Users\Alex");
    assert_eq!(w.t.tabs[0].dirty_count(), None, "no work tree, no count");
}

#[test]
fn a_shell_that_ended_keeps_its_blocks_and_enter_starts_it_again() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("exit 3");
    w.out(0, &format!("exit 3\r\n\x1b]133;C{BEL}"));
    w.fake.end(0, 3);
    w.out(0, "");
    assert!(!w.t.live_now(), "the blocks stay");
    assert_eq!(w.t.rows_now()[0].state, super::flow::State::Failed(3), "the last command ended with the shell");
    assert!(w.key(VK_RETURN, false, false));
    assert_eq!((w.fake.count(), w.t.tabs.len()), (2, 1), "a new session in the same tab");
}

#[test]
fn a_paste_goes_into_the_composer_on_one_line() {
    let mut w = T::blocks();
    w.prompt(REPO);
    *w.fake.clip.lock().unwrap() = Some("git add\r\n-A".to_owned());
    w.t.run(Action::Paste, &mut Cx::default());
    assert_eq!(w.t.tabs[0].composer.text(), "git add -A");
    assert!(w.written(0).is_empty());
}

#[test]
fn help_is_the_terminal_s_own_block_and_goes_before_the_next_command() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("help");
    assert!(w.written(0).is_empty(), "the shell is not asked");
    let texts = w.texts();
    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].0, "help");
    let try_these = t!("Попробуйте:", "Try these:", ja: "お試しください:", pt: "Experimente:", zh: "试试这些：");
    assert!(texts[0].1.starts_with(try_these) && texts[0].1.contains("Ctrl+R"));
    w.enter("ls");
    w.answer("ls", "a b\r\n", 0);
    assert_eq!(w.texts().iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["help", "ls"]);
    let rows = w.t.rows_now();
    assert!(rows[0].header.is_some() && rows[1].header.is_none(), "the same folder is written once");
    // its menu copies it like any block
    w.t.block_command(rows[0].key, 1, &mut Cx::default());
    assert!(w.fake.clip.lock().unwrap().as_deref().is_some_and(|c| c.starts_with(try_these)));
}

#[test]
fn clear_and_cls_clear_the_blocks_without_the_shell() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("echo x");
    w.answer("echo x", "x\r\n", 0);
    w.enter("help");
    w.enter("cls");
    assert!(w.t.rows_now().is_empty());
    assert_eq!(w.written(0), "echo x\r");
}

#[test]
fn a_drag_over_the_output_selects_its_text_and_ctrl_c_copies_it_without_stopping_anything() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("echo two");
    w.answer("echo two", "alpha beta\r\ngamma\r\n", 0);
    w.enter("echo three");
    w.answer("echo three", "delta\r\n", 0);
    let rows = w.t.rows_now();
    // where the last frame drew the two outputs: lines of 20 DIPs, cells of 10
    w.t.geo.bcell = (10.0, 20.0);
    w.t.geo.outs = vec![Some(OutArea { r: Rect::new(50.0, 100.0, 800.0, 40.0), first: rows[0].first, lines: 2 }), Some(OutArea { r: Rect::new(50.0, 200.0, 800.0, 20.0), first: rows[1].first, lines: 1 })];
    let mut cx = Cx::default();
    w.t.pick_down(0, 55.0, 105.0, false);
    w.t.pick_drag(95.0, 125.0, &mut cx);
    w.t.pick_up();
    assert!(w.t.picked());
    assert!(w.key(0x43, true, false));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("alpha beta\ngamma"));
    assert!(!w.t.picked(), "the selection is let go of once copied");
    assert_eq!(w.written(0), "echo two\recho three\r", "Ctrl+C with text selected is a copy, not an interrupt");
    // a drag that goes on into the next block stays in the one it began in
    w.t.pick_down(0, 55.0, 105.0, false);
    w.t.pick_drag(300.0, 210.0, &mut cx);
    w.t.pick_up();
    assert!(w.t.copy(&mut cx));
    assert_eq!(w.fake.clip.lock().unwrap().as_deref(), Some("alpha beta\ngamma"), "not the shell's prompt and echo between the blocks");
    // a click that does not move selects no text
    w.t.pick_down(0, 55.0, 105.0, false);
    w.t.pick_up();
    assert!(!w.t.picked());
}

#[test]
fn the_starter_chips_follow_the_folder() {
    let mut w = T::blocks();
    assert_eq!(w.t.tabs[0].starters, ["help", "ls", "z atlas"], "the home folder: no work tree, no project");
    w.prompt(REPO);
    assert_eq!(w.t.tabs[0].starters, ["help", "ls", "git status", "cargo build"], "a work tree with a Cargo.toml");
    w.prompt(r"C:\Projects\atlas");
    assert_eq!(w.t.tabs[0].starters[2..], ["git status", "git log --oneline"], "cargo only where there is a Cargo.toml");
    // a chip runs its command
    w.prompt(REPO);
    w.t.click(super::draw::ID_START + 2, Button::Left, 0.0, 0.0, &mut Cx::default());
    assert_eq!(w.written(0), "git status\r");
}
