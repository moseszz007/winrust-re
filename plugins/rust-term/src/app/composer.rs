//! The command composer: the card at the bottom of a pane where a command is written. The text is a `winrust-ui` [`TextField`] (so it
//! has the caret, the selection, the word keys and the undo of every field of the suite); this adds what a command line has: the history
//! of what was run (Up and Down, the grey suggestion that Right accepts, Ctrl+R) and the popup of completions. It knows nothing of the
//! shell, the disk or the window: what a key means is told with [`Out`], and the model does the rest (`complete` brings the items).
use winrust_common::t;
use winrust_ui::frame::Mods;
use winrust_ui::widgets::field_model::{Clip, Ev, TextField};

use super::input::{VK_DOWN, VK_END, VK_ESCAPE, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP};

/// How many commands are remembered.
pub const KEEP: usize = 500;
/// How many rows the popup shows.
pub const ROWS: usize = 8;

/// What an item of the popup is, for its icon and the word on its right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Command,
    Dir,
    File,
    History,
}

impl Kind {
    /// The small word at the right end of a row.
    #[must_use]
    pub fn meta(self) -> &'static str {
        match self {
            Kind::Command => t!("команда", "command", ja: "コマンド", pt: "comando", zh: "命令"),
            Kind::Dir => t!("папка", "folder", ja: "フォルダー", pt: "pasta", zh: "文件夹"),
            Kind::File => t!("файл", "file", ja: "ファイル", pt: "arquivo", zh: "文件"),
            Kind::History => "",
        }
    }
}

/// A row of the popup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The whole line the composer holds when this row is taken.
    pub value: String,
    /// What the row shows, and which part of it (characters `hit .. hit + len`) the typed text matched.
    pub label: String,
    pub hit: usize,
    pub len: usize,
    pub kind: Kind,
}

impl Item {
    /// A row whose label starts with what was typed.
    #[must_use]
    pub fn prefixed(value: String, label: String, typed: usize, kind: Kind) -> Self {
        Self { value, label, hit: 0, len: typed, kind }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopKind {
    Completions,
    History,
}

/// The popup over the card: the completions of Tab or the history Ctrl+R searches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Popup {
    pub kind: PopKind,
    pub items: Vec<Item>,
    pub sel: usize,
}

impl Popup {
    /// The rows that are shown.
    #[must_use]
    pub fn shown(&self) -> &[Item] {
        &self.items[..self.items.len().min(ROWS)]
    }
}

/// What a key did, for the model to carry on with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// Not the composer's key.
    Ignored,
    /// Used; the text did not change.
    Used,
    /// The text changed (a popup that is open follows it).
    Edited,
    /// Enter: run this line.
    Submit(String),
    /// Ctrl+C with nothing selected: stop what runs, or clear the line.
    Interrupt,
    /// Ctrl+L.
    ClearScreen,
    /// Ctrl+Up (-1) and Ctrl+Down (1): another block.
    Block(i8),
    /// Ctrl+R: the model fills the history popup.
    Search,
    /// Tab with no popup: the model finds the completions.
    Tab,
    /// Escape with nothing of the composer's to close.
    Esc,
}

#[derive(Default)]
pub struct Composer {
    pub tf: TextField,
    /// What was run, the newest first, each once.
    pub hist: Vec<String>,
    /// Where Up has got to in `hist`; `None` while the line is the one being written.
    at: Option<usize>,
    /// What was being written when Up was first pressed, for Down to bring back.
    draft: String,
    pub pop: Option<Popup>,
    /// The grey rest of a command from the history is offered (the setting "Suggestions from history").
    pub suggest: bool,
}

impl Composer {
    #[must_use]
    pub fn new(hist: Vec<String>) -> Self {
        Self { hist, suggest: true, ..Self::default() }
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.tf.text
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tf.text.is_empty()
    }

    /// The rest of the newest remembered command that starts with what is written, shown in grey after the caret (Right takes it).
    #[must_use]
    pub fn ghost(&self) -> Option<&str> {
        let t = self.text();
        if !self.suggest || t.is_empty() || self.pop.is_some() || self.tf.caret != t.len() || self.tf.anchor != t.len() {
            return None;
        }
        self.hist.iter().find(|h| h.len() > t.len() && h.starts_with(t)).map(|h| &h[t.len()..])
    }

    /// Replaces the line (a suggestion, a completion, a command taken from the history) with the caret at its end.
    pub fn set(&mut self, text: &str) {
        self.tf.set_text(text);
        self.at = None;
    }

    pub fn clear(&mut self) {
        self.set("");
        self.pop = None;
    }

    /// Typed or pasted text, as the window gives it.
    pub fn typed(&mut self, s: &str, now: u64) {
        self.tf.typed(s, now);
        self.at = None;
    }

    /// Pasted text: on one line, a line break a blank.
    pub fn pasted(&mut self, s: &str) {
        self.tf.paste(s);
        self.at = None;
    }

    /// A command was run: it is the newest of the history now.
    pub fn remember(&mut self, cmd: &str) {
        let cmd = cmd.trim();
        if cmd.is_empty() {
            return;
        }
        self.hist.retain(|h| h != cmd);
        self.hist.insert(0, cmd.to_owned());
        self.hist.truncate(KEEP);
    }

    /// The history that contains `query` (all of it for an empty one), as popup rows, the newest first.
    #[must_use]
    pub fn matches(&self, query: &str) -> Vec<Item> {
        let q = query.to_lowercase();
        self.hist
            .iter()
            .filter_map(|h| {
                let at = if q.is_empty() { Some(0) } else { h.to_lowercase().find(&q) }?;
                Some(Item { value: h.clone(), label: h.clone(), hit: h[..at].chars().count(), len: q.chars().count(), kind: Kind::History })
            })
            .collect()
    }

    /// Ctrl+R: the popup of the history that contains what is written.
    pub fn search(&mut self) {
        let items = self.matches(&self.tf.text.clone());
        self.pop = (!items.is_empty()).then_some(Popup { kind: PopKind::History, items, sel: 0 });
    }

    /// The text changed: a popup that is open follows it (the history is searched for the new text; a completion that is no longer
    /// one closes, the model brings the new ones through `show`).
    pub fn follow(&mut self) {
        if let Some(PopKind::History) = self.pop.as_ref().map(|p| p.kind) {
            self.search();
        } else {
            self.pop = None;
        }
    }

    /// Opens the popup with `items` (the completions of Tab).
    pub fn show(&mut self, items: Vec<Item>) {
        self.pop = (!items.is_empty()).then_some(Popup { kind: PopKind::Completions, items, sel: 0 });
    }

    fn step(&mut self, d: isize) {
        if let Some(p) = self.pop.as_mut() {
            let n = p.items.len().min(ROWS) as isize;
            p.sel = (p.sel as isize + d).rem_euclid(n.max(1)) as usize;
        }
    }

    /// Up (older) or Down (newer) through the history.
    fn walk(&mut self, up: bool) -> Out {
        let next = if up {
            if self.hist.is_empty() {
                return Out::Used;
            }
            if self.at.is_none() {
                self.draft = self.tf.text.clone();
            }
            Some((self.at.map_or(0, |i| i + 1)).min(self.hist.len() - 1))
        } else {
            match self.at {
                None => return Out::Used,
                Some(0) => None,
                Some(i) => Some(i - 1),
            }
        };
        let text = next.map_or_else(|| std::mem::take(&mut self.draft), |i| self.hist[i].clone());
        self.tf.set_text(&text);
        self.at = next;
        Out::Edited
    }

    /// The row the popup has selected is taken: a completion fills the line, a history entry is run.
    fn accept(&mut self) -> Out {
        let Some(p) = self.pop.take() else { return Out::Used };
        let Some(it) = p.items.get(p.sel).cloned() else { return Out::Used };
        match p.kind {
            PopKind::History => Out::Submit(it.value),
            PopKind::Completions => {
                self.set(&it.value);
                Out::Edited
            }
        }
    }

    /// A key down. `alt` is held too (AltGr is Ctrl+Alt: a letter with it is a character, not a shortcut).
    pub fn key(&mut self, vk: u32, m: Mods, alt: bool, now: u64, clip: &mut dyn Clip) -> Out {
        let ctrl = m.ctrl && !alt;
        if ctrl {
            match vk {
                0x4C => return Out::ClearScreen, // L
                0x52 => return Out::Search,      // R
                VK_UP => return Out::Block(-1),
                VK_DOWN => return Out::Block(1),
                // Ctrl+C copies a selection; with none it is the shell's interrupt
                0x43 if self.tf.selection().is_empty() => return Out::Interrupt,
                _ => {}
            }
        }
        let plain = !m.ctrl && !m.shift && !alt;
        if self.pop.is_some() {
            match vk {
                VK_DOWN => {
                    self.step(1);
                    return Out::Used;
                }
                VK_UP => {
                    self.step(-1);
                    return Out::Used;
                }
                VK_TAB => {
                    self.step(if m.shift { -1 } else { 1 });
                    return Out::Used;
                }
                VK_RETURN => return self.accept(),
                VK_ESCAPE => {
                    self.pop = None;
                    return Out::Used;
                }
                _ => {}
            }
        }
        match vk {
            VK_RETURN if plain || m.shift => {
                let line = self.tf.text.trim().to_owned();
                Out::Submit(line)
            }
            VK_TAB if plain && self.pop.is_none() => Out::Tab,
            VK_RIGHT | VK_END if plain => match self.ghost().map(str::to_owned) {
                Some(g) => {
                    let line = format!("{}{g}", self.tf.text);
                    self.set(&line);
                    Out::Edited
                }
                None => self.edit(vk, m, alt, now, clip),
            },
            VK_UP if plain => self.walk(true),
            VK_DOWN if plain => self.walk(false),
            VK_ESCAPE if plain => Out::Esc,
            _ => self.edit(vk, m, alt, now, clip),
        }
    }

    fn edit(&mut self, vk: u32, m: Mods, alt: bool, now: u64, clip: &mut dyn Clip) -> Out {
        match self.tf.key(vk, m, alt, now, clip) {
            Ev::Ignored => Out::Ignored,
            Ev::Edited => {
                self.at = None;
                Out::Edited
            }
            _ => Out::Used,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_ui::widgets::field_model::MemClip;

    const CTRL: Mods = Mods { ctrl: true, shift: false };
    const NONE: Mods = Mods { ctrl: false, shift: false };
    const SHIFT: Mods = Mods { ctrl: false, shift: true };

    fn composer() -> Composer {
        Composer::new(vec!["git status".into(), "cargo build".into(), "cargo test".into(), "ls".into()])
    }

    fn press(c: &mut Composer, vk: u32, m: Mods) -> Out {
        c.key(vk, m, false, 0, &mut MemClip::default())
    }

    #[test]
    fn typing_edits_and_enter_submits_the_trimmed_line() {
        let mut c = composer();
        c.typed("  ls -la ", 0);
        assert_eq!(press(&mut c, VK_RETURN, NONE), Out::Submit("ls -la".into()));
        // an editing key goes to the field
        assert_eq!(press(&mut c, 0x08, NONE), Out::Edited);
        assert_eq!(c.text(), "  ls -la");
    }

    #[test]
    fn up_and_down_walk_the_history_and_bring_the_draft_back() {
        let mut c = composer();
        c.typed("half", 0);
        assert_eq!(press(&mut c, VK_UP, NONE), Out::Edited);
        assert_eq!(c.text(), "git status");
        press(&mut c, VK_UP, NONE);
        assert_eq!(c.text(), "cargo build");
        for _ in 0..9 {
            press(&mut c, VK_UP, NONE);
        }
        assert_eq!(c.text(), "ls", "the oldest is where it stops");
        for _ in 0..9 {
            press(&mut c, VK_DOWN, NONE);
        }
        assert_eq!(c.text(), "half", "past the newest the line being written is back");
        assert_eq!(press(&mut c, VK_DOWN, NONE), Out::Used);
    }

    #[test]
    fn editing_ends_the_walk() {
        let mut c = composer();
        press(&mut c, VK_UP, NONE);
        c.typed("x", 0);
        press(&mut c, VK_UP, NONE);
        assert_eq!(c.text(), "git status", "Up starts again from the newest");
    }

    #[test]
    fn the_ghost_is_the_newest_command_that_starts_with_the_text() {
        let mut c = composer();
        assert_eq!(c.ghost(), None, "nothing written, nothing suggested");
        c.typed("cargo", 0);
        assert_eq!(c.ghost(), Some(" build"));
        c.typed(" t", 0);
        assert_eq!(c.ghost(), Some("est"));
        c.typed("est", 0);
        assert_eq!(c.ghost(), None, "what is written in full is not suggested again");
    }

    #[test]
    fn right_takes_the_ghost_and_otherwise_moves_the_caret() {
        let mut c = composer();
        c.typed("git", 0);
        assert_eq!(press(&mut c, VK_RIGHT, NONE), Out::Edited);
        assert_eq!(c.text(), "git status");
        assert_eq!(press(&mut c, VK_RIGHT, NONE), Out::Used);
        c.typed("zzz", 0);
        press(&mut c, 0x25, NONE); // Left: the caret is no longer at the end, so there is no ghost
        assert_eq!(c.ghost(), None);
    }

    #[test]
    fn end_takes_the_ghost_too() {
        let mut c = composer();
        c.typed("ca", 0);
        press(&mut c, VK_END, NONE);
        assert_eq!(c.text(), "cargo build");
    }

    #[test]
    fn a_command_run_again_moves_to_the_front_without_a_copy() {
        let mut c = composer();
        c.remember("cargo test");
        assert_eq!(c.hist[0], "cargo test");
        assert_eq!(c.hist.iter().filter(|h| *h == "cargo test").count(), 1);
        c.remember("   ");
        assert_eq!(c.hist.len(), 4);
        for i in 0..KEEP + 20 {
            c.remember(&format!("c{i}"));
        }
        assert_eq!(c.hist.len(), KEEP);
    }

    #[test]
    fn ctrl_r_searches_the_history_for_what_is_written() {
        let mut c = composer();
        c.typed("cargo", 0);
        assert_eq!(press(&mut c, 0x52, CTRL), Out::Search);
        c.search();
        let p = c.pop.clone().unwrap();
        assert_eq!(p.kind, PopKind::History);
        assert_eq!(p.items.iter().map(|i| i.value.as_str()).collect::<Vec<_>>(), ["cargo build", "cargo test"]);
        // typing narrows it
        c.typed(" t", 0);
        c.follow();
        assert_eq!(c.pop.as_ref().unwrap().items.len(), 1);
        // a miss closes it
        c.typed("zz", 0);
        c.follow();
        assert_eq!(c.pop, None);
    }

    #[test]
    fn the_match_is_marked_wherever_it_is_in_the_entry() {
        let c = composer();
        let m = c.matches("build");
        assert_eq!((m[0].hit, m[0].len), (6, 5));
        assert_eq!(c.matches("").len(), 4, "an empty search lists everything");
    }

    #[test]
    fn enter_in_the_history_runs_the_row_and_tab_and_arrows_move_in_it() {
        let mut c = composer();
        c.search();
        assert_eq!(press(&mut c, VK_DOWN, NONE), Out::Used);
        assert_eq!(c.pop.as_ref().unwrap().sel, 1);
        assert_eq!(press(&mut c, VK_TAB, SHIFT), Out::Used);
        assert_eq!(c.pop.as_ref().unwrap().sel, 0);
        press(&mut c, VK_UP, NONE);
        assert_eq!(c.pop.as_ref().unwrap().sel, 3, "the list wraps");
        assert_eq!(press(&mut c, VK_RETURN, NONE), Out::Submit("ls".into()));
        assert_eq!(c.pop, None);
    }

    #[test]
    fn enter_on_a_completion_fills_the_line() {
        let mut c = composer();
        c.typed("ca", 0);
        c.show(vec![Item::prefixed("cargo ".into(), "cargo".into(), 2, Kind::Command), Item::prefixed("cat ".into(), "cat".into(), 2, Kind::Command)]);
        press(&mut c, VK_TAB, NONE);
        assert_eq!(press(&mut c, VK_RETURN, NONE), Out::Edited);
        assert_eq!(c.text(), "cat ");
        assert_eq!(c.pop, None);
    }

    #[test]
    fn escape_closes_the_popup_first() {
        let mut c = composer();
        c.search();
        assert_eq!(press(&mut c, VK_ESCAPE, NONE), Out::Used);
        assert_eq!(c.pop, None);
        assert_eq!(press(&mut c, VK_ESCAPE, NONE), Out::Esc);
    }

    #[test]
    fn tab_asks_for_completions_only_when_no_popup_is_open() {
        let mut c = composer();
        assert_eq!(press(&mut c, VK_TAB, NONE), Out::Tab);
        c.search();
        assert_eq!(press(&mut c, VK_TAB, NONE), Out::Used);
    }

    #[test]
    fn the_keys_of_the_screen() {
        let mut c = composer();
        assert_eq!(press(&mut c, 0x4C, CTRL), Out::ClearScreen);
        assert_eq!(press(&mut c, VK_UP, CTRL), Out::Block(-1));
        assert_eq!(press(&mut c, VK_DOWN, CTRL), Out::Block(1));
    }

    #[test]
    fn ctrl_c_copies_a_selection_and_otherwise_interrupts() {
        let mut c = composer();
        assert_eq!(press(&mut c, 0x43, CTRL), Out::Interrupt);
        c.typed("abc", 0);
        let mut clip = MemClip::default();
        c.key(0x41, CTRL, false, 0, &mut clip); // Ctrl+A
        assert_eq!(c.key(0x43, CTRL, false, 0, &mut clip), Out::Used);
        assert_eq!(clip.0.as_deref(), Some("abc"));
    }

    #[test]
    fn a_paste_is_one_line() {
        let mut c = composer();
        let mut clip = MemClip(Some("a\r\nb\nc".into()));
        assert_eq!(c.key(0x56, CTRL, false, 0, &mut clip), Out::Edited);
        assert_eq!(c.text(), "a b c");
    }
}
