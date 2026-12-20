//! A tab: the panes it is divided into and the one that has the keys. Everything a window does to "the tab" it does to the focused
//! pane, which a tab derefs to; the design splits a tab in two side by side ("Split pane right", Ctrl+Shift+D), each pane a session
//! of its own, and the tab's label then says so ("WinRust · 2 panes").
use std::ops::{Deref, DerefMut};

use winrust_common::tf;

use super::pane::Pane;

/// The design's limit: a tab holds two panes at most ("Two panes per tab for now").
pub const MAX_PANES: usize = 2;

pub struct Tab {
    pub panes: Vec<Pane>,
    /// The index of the pane that has the keys.
    pub focus: usize,
}

impl Tab {
    #[must_use]
    pub fn new(pane: Pane) -> Self {
        Self { panes: vec![pane], focus: 0 }
    }

    #[must_use]
    pub fn pane(&self) -> &Pane {
        &self.panes[self.focus.min(self.panes.len() - 1)]
    }

    pub fn pane_mut(&mut self) -> &mut Pane {
        let i = self.focus.min(self.panes.len() - 1);
        &mut self.panes[i]
    }

    /// The place of the pane whose session is `id`.
    #[must_use]
    pub fn index_of(&self, id: u32) -> Option<usize> {
        self.panes.iter().position(|p| p.id == id)
    }

    /// The tab is divided: it has more than one pane.
    #[must_use]
    pub fn split(&self) -> bool {
        self.panes.len() > 1
    }

    /// A command runs in one of the panes (the tab's badge is the spinner then).
    #[must_use]
    pub fn busy(&self) -> bool {
        self.panes.iter().any(|p| p.running().is_some())
    }

    /// The text of the tab: the focused pane's, and how many panes there are when there is more than one.
    #[must_use]
    pub fn title(&self, home: &str) -> String {
        let label = self.pane().label(home);
        if self.split() { tf!("{} \u{b7} {} панели", "{} \u{b7} {} panes", ja: "{} \u{b7} {} ペイン", pt: "{} \u{b7} {} painéis", zh: "{} \u{b7} {} 个窗格", label, self.panes.len()) } else { label }
    }

    /// Takes pane `i` out of the tab (its session ends with it). The pane that had the keys keeps them; when it is the one that goes,
    /// the first pane takes them, as in the design. `Some(true)` when the keys moved, `None` when `i` was the last pane: the tab itself
    /// is to be closed.
    pub fn remove(&mut self, i: usize) -> Option<bool> {
        if self.panes.len() <= 1 || i >= self.panes.len() {
            return None;
        }
        self.panes.remove(i);
        let moved = i == self.focus;
        if moved {
            self.focus = 0;
        } else if i < self.focus {
            self.focus -= 1;
        }
        Some(moved)
    }
}

impl Deref for Tab {
    type Target = Pane;
    fn deref(&self) -> &Pane {
        self.pane()
    }
}

impl DerefMut for Tab {
    fn deref_mut(&mut self) -> &mut Pane {
        self.pane_mut()
    }
}
