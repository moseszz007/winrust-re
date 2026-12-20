//! Find in output without a window: what is looked through (the output of the blocks, the live grid with its history), how the current
//! match moves and is brought into view, who has the keys while the bar is open.
use winrust_common::{t, tf};
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx};

use super::actions::Action;
use super::draw::ID_INPUT;
use super::input::*;
use super::tests::{BEL, REPO, T};

/// A pane with two blocks: `git status` (main twice in its output) and `echo` (once, in a line that says `main` as a word).
fn blocks() -> T {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("git status");
    w.answer("git status", "On branch main\r\nYour branch is up to date with 'origin/main'.\r\n", 0);
    w.enter("echo main");
    w.answer("echo main", "MAIN street\r\n", 0);
    w
}

fn find(w: &T) -> &super::find::Find {
    w.t.find.as_ref().expect("the bar is open")
}

#[test]
fn ctrl_f_opens_the_bar_and_what_is_typed_is_looked_for_in_the_output_of_the_blocks() {
    let mut w = blocks();
    assert!(w.key(0x46, true, false), "Ctrl+F");
    assert!(w.t.finding());
    w.t.type_text("main", &mut Cx::default());
    assert!(w.t.tabs[0].composer.is_empty(), "the field has the keys, not the composer");
    // the folder line's branch and the commands are not output: two in git status, one in MAIN street (any case)
    assert_eq!(find(&w).hits.len(), 3);
    assert_eq!(find(&w).count(), (tf!("{} из {}", "{} of {}", ja: "{} / {}", pt: "{} de {}", zh: "{} / {}", 1, 3), false));
    let rows = w.t.rows_now();
    assert_eq!((find(&w).hits[0].key, find(&w).hits[0].start, find(&w).hits[0].end), (rows[0].key, 10, 14));
    assert_eq!(find(&w).hits[2].key, rows[1].key);
}

#[test]
fn enter_and_shift_enter_go_through_the_matches_and_wrap_round() {
    let mut w = blocks();
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("main", &mut Cx::default());
    assert!(w.key(VK_RETURN, false, false));
    let count_of = |a: usize, b: usize| tf!("{} из {}", "{} of {}", ja: "{} / {}", pt: "{} de {}", zh: "{} / {}", a, b);
    assert_eq!(find(&w).count().0, count_of(2, 3));
    w.key(VK_RETURN, false, false);
    w.key(VK_RETURN, false, false);
    assert_eq!(find(&w).count().0, count_of(1, 3), "past the last is the first");
    w.key(VK_RETURN, false, true);
    assert_eq!(find(&w).count().0, count_of(3, 3), "Shift+Enter goes back");
    assert!(w.t.tabs[0].flow.reveal_line.is_some(), "the blocks bring it to the middle at the next frame");
    assert!(w.written(0).ends_with("echo main\r"), "Enter in the bar runs nothing");
}

#[test]
fn text_that_is_nowhere_says_so_in_red() {
    let mut w = blocks();
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("tokio", &mut Cx::default());
    assert_eq!(find(&w).count(), (t!("Ничего не найдено", "No results", ja: "結果なし", pt: "Sem resultados", zh: "无结果").to_owned(), true));
    let mut w2 = blocks();
    w2.t.run(Action::Find, &mut Cx::default());
    assert_eq!(find(&w2).count(), (String::new(), false), "an empty field says nothing");
}

#[test]
fn escape_closes_the_bar_and_the_composer_has_the_keys_again() {
    let mut w = blocks();
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("main", &mut Cx::default());
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.t.find.is_none());
    w.t.type_text("ls", &mut Cx::default());
    assert_eq!(w.t.tabs[0].composer.text(), "ls");
}

#[test]
fn a_click_on_the_pane_gives_the_keys_back_and_the_bar_stays_with_its_marks() {
    let mut w = blocks();
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("main", &mut Cx::default());
    w.t.down(ID_INPUT, Button::Left, 100.0, 750.0, &mut Cx::default());
    assert!(!w.t.finding() && find(&w).hits.len() == 3);
    w.t.type_text("git", &mut Cx::default());
    assert_eq!(w.t.tabs[0].composer.text(), "git");
    // with nothing else to let go of, Esc in the composer closes the bar, as in the design
    w.t.tabs[0].composer.clear();
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.t.find.is_none());
}

#[test]
fn new_output_is_looked_through_again() {
    let mut w = blocks();
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("main", &mut Cx::default());
    w.t.down(ID_INPUT, Button::Left, 100.0, 750.0, &mut Cx::default());
    w.enter("git branch");
    w.answer("git branch", "* main\r\n  ui-v2\r\n", 0);
    w.t.refresh_find();
    assert_eq!(find(&w).hits.len(), 4);
    assert_eq!(find(&w).cur, 0, "the current match stays where it was");
}

#[test]
fn a_match_in_the_hidden_part_of_a_long_output_opens_it() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("cargo test");
    let mut out: String = (0..30).map(|i| format!("test case_{i:02} ... ok\r\n")).collect();
    out += "test result: needle\r\n";
    w.answer("cargo test", &out, 0);
    let key = w.t.rows_now()[0].key;
    assert_eq!(w.t.rows_now()[0].shown().1, 17, "cut to 14 lines");
    w.t.run(Action::Find, &mut Cx::default());
    w.t.type_text("needle", &mut Cx::default());
    assert_eq!(w.t.rows_now()[0].shown().1, 0, "the block shows all of it");
    assert_eq!(w.t.tabs[0].flow.reveal_line.map(|r| r.0), Some(key));
}

#[test]
fn on_the_live_grid_ctrl_shift_f_finds_in_the_history_and_scrolls_to_it() {
    let mut w = T::new();
    let lines: String = (0..100).map(|i| if i == 10 { "the needle is here\r\n".to_owned() } else { format!("line {i}\r\n") }).collect();
    w.out(0, &lines);
    assert!(w.t.live_now());
    assert!(w.key(0x46, true, false), "Ctrl+F is the program's on the live grid");
    assert_eq!(w.written(0), "\x06");
    assert!(w.t.find.is_none());
    assert!(w.key(0x46, true, true), "Ctrl+Shift+F");
    w.t.type_text("needle", &mut Cx::default());
    assert_eq!((find(&w).hits.len(), find(&w).hits[0].key, find(&w).hits[0].start), (1, 0, 4));
    let line = find(&w).hits[0].line;
    let top = w.t.top_line();
    assert!(line >= top && line < top + 30, "the view went back to the match: {line} in {top}..");
}

#[test]
fn a_program_that_has_the_keys_gets_ctrl_f() {
    let mut w = T::blocks();
    w.prompt(REPO);
    w.enter("python");
    w.out(0, &format!("python\r\n\x1b]133;C{BEL}>>> "));
    assert!(w.key(0x46, true, false));
    assert!(w.t.find.is_none() && w.written(0).ends_with('\x06'));
}

#[test]
fn a_paste_goes_into_the_field_and_another_tab_closes_the_bar() {
    let mut w = blocks();
    *w.fake.clip.lock().unwrap() = Some("origin".to_owned());
    w.t.run(Action::Find, &mut Cx::default());
    w.t.run(Action::Paste, &mut Cx::default());
    assert_eq!((find(&w).query(), find(&w).hits.len()), ("origin", 1));
    assert!(w.t.tabs[0].composer.is_empty());
    w.t.open_tab(None, None, &mut Cx::default());
    w.t.go_tab(0, &mut Cx::default());
    assert!(w.t.find.is_none());
}
