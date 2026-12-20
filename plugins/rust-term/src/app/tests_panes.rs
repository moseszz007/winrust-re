//! Split panes without a window: a tab divided in two, each pane a session of its own, the keys and the wheel going to the right one,
//! a pane that ends or is closed leaving the other.
use std::path::Path;

use winrust_common::{t, tf};
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx, Mods};
use winrust_ui::gfx::Rect;

use super::actions::Action;
use super::draw::ID_PANE;
use super::input::*;
use super::states::prompt;
use super::tests::{BEL, REPO, T, closes, toasts};

/// Session `i` (in the order they were started) writes `s`; the window takes it in.
fn feed(w: &mut T, i: usize, s: &str) {
    w.fake.feed(i, s.as_bytes());
    w.t.output_all(&mut Cx::default());
}

/// The first tab, split once, both shells at their prompt in the repository.
fn two() -> T {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.t.run(Action::Split, &mut Cx::default());
    feed(&mut w, 1, &prompt(REPO));
    w
}

#[test]
fn a_split_opens_the_same_shell_where_the_pane_is_and_takes_the_keys() {
    let w = two();
    let tab = &w.t.tabs[0];
    assert_eq!((tab.panes.len(), tab.focus), (2, 1));
    assert_eq!(tab.panes[1].profile.short, tab.panes[0].profile.short);
    assert_eq!(w.fake.made.lock().unwrap()[1].cwd.as_deref(), Some(Path::new(REPO)), "where the first pane's shell is");
    assert_eq!(tab.title(&w.t.home), tf!("{} \u{b7} {} панели", "{} \u{b7} {} panes", ja: "{} \u{b7} {} ペイン", pt: "{} \u{b7} {} painéis", zh: "{} \u{b7} {} 个窗格", "WinRust", 2));
    let (left, right) = (tab.panes[0].size, tab.panes[1].size);
    assert!(right.0 < left.0 && right.0 > 40, "the new console is made for half the window: {right:?}");
}

#[test]
fn a_tab_holds_two_panes_for_now() {
    let mut w = two();
    let mut cx = Cx::default();
    w.t.run(Action::Split, &mut cx);
    assert_eq!(toasts(&cx), [t!("Пока что две панели на вкладку", "Two panes per tab for now", ja: "当面は 1 タブに 2 ペインまでです", pt: "Por enquanto, dois painéis por aba", zh: "目前每个标签页最多两个窗格")]);
    assert_eq!((w.t.tabs[0].panes.len(), w.fake.count()), (2, 2));
}

#[test]
fn what_is_typed_goes_to_the_pane_with_the_keys_and_alt_arrows_move_them() {
    let mut w = two();
    w.t.type_text("ls", &mut Cx::default());
    assert_eq!((w.t.tabs[0].panes[0].composer.text(), w.t.tabs[0].panes[1].composer.text()), ("", "ls"));
    assert!(w.t.press(VK_LEFT, false, false, true, &mut Cx::default()), "Alt+Left");
    assert_eq!(w.t.tabs[0].focus, 0);
    w.enter("git status");
    assert_eq!((w.written(0), w.written(1)), ("git status\r".to_owned(), String::new()));
    assert!(w.t.press(VK_RIGHT, false, false, true, &mut Cx::default()), "Alt+Right");
    assert_eq!(w.t.tabs[0].focus, 1);
}

#[test]
fn with_one_pane_alt_and_an_arrow_are_the_programs() {
    let mut w = T::new();
    assert!(w.t.press(VK_LEFT, false, false, true, &mut Cx::default()));
    assert_eq!(w.written(0), "\x1b[1;3D");
}

#[test]
fn closing_a_pane_leaves_the_other_and_the_last_one_takes_the_tab() {
    let mut w = two();
    let mut cx = Cx::default();
    assert!(w.t.press('W' as u32, true, true, false, &mut cx), "Ctrl+Shift+W");
    assert_eq!((w.t.tabs.len(), w.t.tabs[0].panes.len(), w.t.tabs[0].focus), (1, 1, 0));
    assert!(!closes(&cx));
    assert_eq!(w.t.tabs[0].title(&w.t.home), "WinRust");
    w.t.press('W' as u32, true, true, false, &mut cx);
    assert!(closes(&cx), "the last pane of the last tab closes the window");
}

#[test]
fn a_shell_that_ends_well_closes_only_its_pane() {
    let mut w = two();
    let right = w.t.tabs[0].panes[1].id;
    w.fake.end(0, 0);
    feed(&mut w, 0, "");
    let tab = &w.t.tabs[0];
    assert_eq!((tab.panes.len(), tab.focus), (1, 0));
    assert_eq!(tab.panes[0].id, right, "the pane that is left is the one that had the keys");
}

#[test]
fn the_output_of_a_pane_without_the_keys_goes_to_its_blocks() {
    let mut w = two();
    assert!(w.t.press(VK_LEFT, false, false, true, &mut Cx::default()));
    w.enter("echo left");
    w.t.press(VK_RIGHT, false, false, true, &mut Cx::default());
    feed(&mut w, 0, &format!("echo left\r\n\x1b]133;C{BEL}left\r\n\x1b]133;D;0{BEL}"));
    feed(&mut w, 0, &prompt(REPO));
    let home = w.t.home.clone();
    assert_eq!(w.t.tabs[0].panes[0].rows(&home).len(), 1);
    assert!(w.t.tabs[0].panes[1].rows(&home).is_empty() && w.t.rows_now().is_empty(), "the focused pane has none");
}

#[test]
fn a_click_gives_the_other_pane_the_keys_and_the_wheel_scrolls_the_pane_under_it() {
    // two classic panes (their shells write no marks), the left one with a long history
    let mut w = T::new();
    w.t.run(Action::Split, &mut Cx::default());
    w.fake.tick(super::pane::INTEGRATION_WAIT_MS);
    let lines: String = (0..200).map(|i| format!("line {i}\r\n")).collect();
    feed(&mut w, 0, &lines);
    w.t.bar.panes = vec![Rect::new(0.0, 46.0, 579.0, 694.0), Rect::new(580.0, 46.0, 580.0, 694.0)];
    let mut cx = Cx::default();
    w.t.wheel_at(None, 100.0, 300.0, 0.0, 1.0, Mods::default(), &mut cx);
    assert!(w.t.tabs[0].panes[0].scroll > 0 && w.t.tabs[0].panes[1].scroll == 0);
    assert_eq!(w.t.tabs[0].focus, 1, "the wheel does not move the keys");
    w.t.down(ID_PANE, Button::Left, 100.0, 300.0, &mut cx);
    assert_eq!(w.t.tabs[0].focus, 0);
}

#[test]
fn each_pane_keeps_where_its_things_were_drawn() {
    let mut w = two();
    let right = Rect::new(600.0, 700.0, 500.0, 22.0);
    w.t.geo.input = right;
    w.t.focus_pane(0, &mut Cx::default());
    assert_ne!(w.t.geo.input, right, "the window's geometry is the left pane's now");
    assert_eq!(w.t.tabs[0].panes[1].geo.input, right);
    w.t.focus_pane(1, &mut Cx::default());
    assert_eq!(w.t.geo.input, right);
}
