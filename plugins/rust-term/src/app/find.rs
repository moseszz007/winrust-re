//! Find in output (the design's find bar, Ctrl+F): what is typed is looked for in what the focused pane shows, the output of its blocks
//! or the whole live grid with its history. The matches are marked, one of them is the current one; Enter and Shift+Enter go from one
//! to the next and bring it into view, Esc closes the bar. The bar stays while the composer has the keys again (a click on the pane),
//! so that the marks can be read while a command is written.
use std::collections::HashMap;
use std::sync::Arc;

use winrust_common::{t, tf};
use winrust_ui::frame::{Cx, Mods};
use winrust_ui::widgets::field_model::{Ev, TextField};

use super::flow::{COLLAPSED, Row};
use super::input::{VK_ESCAPE, VK_RETURN};
use super::model::{BeClip, Terminal};
use super::pane::Pane;
use crate::vt::search;
use crate::vt::term::Term;

/// A match: the block it is in (0 on the live grid), its line (the terminal's, or the index of the line in a block the terminal wrote
/// itself), the columns it starts at and ends before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub key: u64,
    pub line: u64,
    pub start: usize,
    pub end: usize,
}

/// What the matches were found for: when any of it changes, they are looked for again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    pane: u32,
    fed: u64,
    query: String,
    case: bool,
    live: bool,
    hidden: u64,
    local: usize,
}

#[derive(Default)]
pub struct Find {
    pub tf: TextField,
    /// The field has the keys (what is typed goes into it).
    pub typing: bool,
    pub hits: Vec<Hit>,
    /// The current match, an index into `hits`.
    pub cur: usize,
    stamp: Option<Stamp>,
    by_line: HashMap<(u64, u64), Vec<usize>>,
}

impl Find {
    #[must_use]
    pub fn new() -> Self {
        Self { typing: true, ..Self::default() }
    }

    #[must_use]
    pub fn query(&self) -> &str {
        &self.tf.text
    }

    /// What the bar says of the matches: "2 of 5", "No results", nothing while the field is empty; true when it is the red of none.
    #[must_use]
    pub fn count(&self) -> (String, bool) {
        if self.query().is_empty() {
            (String::new(), false)
        } else if self.hits.is_empty() {
            (t!("Ничего не найдено", "No results", ja: "結果なし", pt: "Sem resultados", zh: "无结果").to_owned(), true)
        } else {
            (tf!("{} из {}", "{} of {}", ja: "{} / {}", pt: "{} de {}", zh: "{} / {}", self.cur.min(self.hits.len() - 1) + 1, self.hits.len()), false)
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<Hit> {
        self.hits.get(self.cur).copied()
    }

    /// The matches on line `line` of block `key`: their columns, and whether each is the current one.
    pub fn on_line(&self, key: u64, line: u64) -> impl Iterator<Item = (usize, usize, bool)> + '_ {
        self.by_line.get(&(key, line)).into_iter().flatten().map(|&i| (self.hits[i].start, self.hits[i].end, i == self.cur))
    }

    /// The match `d` places from the current one (the list wraps round).
    pub fn step(&mut self, d: i64) {
        let n = self.hits.len() as i64;
        if n > 0 {
            self.cur = (self.cur as i64 + d).rem_euclid(n) as usize;
        }
    }

    /// Looks for the text again if the pane, its output, the text or the view changed since the last time; true when it did. `rows`:
    /// the blocks as they are shown (`None` when the pane shows the live grid).
    pub fn refresh(&mut self, pane: &Pane, rows: Option<&[Row]>, case: bool) -> bool {
        let stamp = Stamp { pane: pane.id, fed: pane.fed, query: self.query().to_owned(), case, live: rows.is_none(), hidden: pane.flow.hidden_before, local: pane.flow.local.len() };
        if self.stamp.as_ref() == Some(&stamp) {
            return false;
        }
        let needle: Vec<char> = self.query().chars().collect();
        let term = pane.term.lock().unwrap_or_else(|e| e.into_inner());
        self.hits = match rows {
            _ if needle.is_empty() => Vec::new(),
            Some(rows) => in_rows(rows, &term, &needle, case),
            None => search::find(&term, self.query(), case).into_iter().map(|m| Hit { key: 0, line: m.line, start: m.start_col, end: m.end_col }).collect(),
        };
        drop(term);
        self.by_line.clear();
        for (i, h) in self.hits.iter().enumerate() {
            self.by_line.entry((h.key, h.line)).or_default().push(i);
        }
        // the same text in more output keeps its place; another text starts from the first match
        if self.stamp.as_ref().is_none_or(|s| s.query != stamp.query || s.case != stamp.case || s.pane != stamp.pane) {
            self.cur = 0;
        }
        self.cur = self.cur.min(self.hits.len().saturating_sub(1));
        self.stamp = Some(stamp);
        true
    }
}

/// The matches in the output of the blocks as they are shown, top to bottom.
fn in_rows(rows: &[Row], term: &Term, needle: &[char], case: bool) -> Vec<Hit> {
    let mut out = Vec::new();
    for r in rows {
        match &r.own {
            Some(lines) => {
                for (k, cells) in lines.iter().enumerate() {
                    out.extend(search::find_in(cells, needle, case).into_iter().map(|(start, end)| Hit { key: r.key, line: k as u64, start, end }));
                }
            }
            None => {
                for line in r.first..r.end {
                    if let Some(cells) = term.line(line) {
                        out.extend(search::find_in(cells, needle, case).into_iter().map(|(start, end)| Hit { key: r.key, line, start, end }));
                    }
                }
            }
        }
    }
    out
}

impl Terminal {
    /// Ctrl+F: the bar opens with the keys (the text it had is selected, so that typing replaces it).
    pub fn open_find(&mut self, cx: &mut Cx) {
        let f = self.find.get_or_insert_with(Find::new);
        f.typing = true;
        f.tf.select_all();
        self.refresh_find();
        cx.invalidate();
    }

    /// Esc: the bar closes and the pane has the keys again.
    pub fn close_find(&mut self, cx: &mut Cx) {
        self.find = None;
        cx.invalidate();
    }

    /// The matches follow the focused pane: looked for again when what they were found in changed.
    pub fn refresh_find(&mut self) {
        let Some(mut find) = self.find.take() else { return };
        let now = self.be.now_ms();
        let case = self.settings.find_case;
        if let Some(pane) = self.tab() {
            let rows = (!pane.live(now)).then(|| pane.rows(&self.home));
            find.refresh(pane, rows.as_deref(), case);
        }
        self.find = Some(find);
    }

    /// The current match `d` places on (Enter: 1, Shift+Enter: -1), brought into view.
    pub fn find_step(&mut self, d: i64, cx: &mut Cx) {
        self.refresh_find();
        if let Some(f) = self.find.as_mut() {
            f.step(d);
        }
        self.reveal_found();
        cx.invalidate();
    }

    /// Brings the current match into view: the live grid scrolls to it, a block that hides it in its long output opens, and the blocks
    /// scroll to it at the next frame.
    pub fn reveal_found(&mut self) {
        let Some(hit) = self.find.as_ref().and_then(Find::current) else { return };
        let live = self.live_now();
        let home = self.home.clone();
        let Some(pane) = self.tab_mut() else { return };
        if live {
            let (rows, end, top) = {
                let t = pane.term.lock().unwrap_or_else(|e| e.into_inner());
                (t.grid().rows() as u64, t.end_line(), pane.view_top(&t))
            };
            if hit.line < top || hit.line >= top + rows {
                let want = hit.line.saturating_sub(rows / 2);
                let back = end.saturating_sub(rows).saturating_sub(want) as usize;
                pane.scroll = back.min(pane.max_scroll());
            }
            return;
        }
        let rows = pane.rows(&home);
        if let Some(r) = rows.iter().find(|r| r.key == hit.key) {
            let k = hit.line.saturating_sub(r.first) as usize;
            if r.collapsible() && k >= COLLAPSED
                && let Some(m) = pane.flow.row_meta_mut(hit.key)
            {
                m.open = true;
            }
        }
        pane.flow.reveal_line = Some((hit.key, hit.line));
        pane.flow.follow = false;
    }

    /// A key while the field has the keys: Enter and Shift+Enter go through the matches, Esc closes, the rest edits the text.
    pub fn find_key(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool, cx: &mut Cx) {
        let plain = !ctrl && !alt;
        if plain && vk == VK_RETURN {
            self.find_step(if shift { -1 } else { 1 }, cx);
            return;
        }
        if plain && !shift && vk == VK_ESCAPE {
            self.close_find(cx);
            return;
        }
        let be = Arc::clone(&self.be);
        let now = winrust_ui::anim::now_ms();
        let Some(f) = self.find.as_mut() else { return };
        if ctrl && !shift && !alt && vk == 0x46 {
            // Ctrl+F again: the text is selected
            f.tf.select_all();
        } else if f.tf.key(vk, Mods { ctrl, shift }, alt, now, &mut BeClip(&*be)) == Ev::Edited {
            self.found_new_text();
        }
        cx.invalidate();
    }

    /// Text typed into the field.
    pub fn find_text(&mut self, s: &str, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if let Some(f) = self.find.as_mut() {
            f.tf.typed(s, now);
        }
        self.found_new_text();
        cx.invalidate();
    }

    /// The clipboard pasted into the field.
    pub fn find_paste(&mut self, cx: &mut Cx) {
        let Some(text) = self.be.clipboard().filter(|t| !t.is_empty()) else { return };
        if let Some(f) = self.find.as_mut() {
            f.tf.paste(&text);
        }
        self.found_new_text();
        cx.invalidate();
    }

    /// The text changed: the matches are looked for again, from the first, which is brought into view.
    fn found_new_text(&mut self) {
        self.refresh_find();
        self.reveal_found();
    }

    /// The field has the keys.
    #[must_use]
    pub fn finding(&self) -> bool {
        self.find.as_ref().is_some_and(|f| f.typing)
    }
}
