//! Selecting the text of the blocks with the mouse: a drag over the output of a block selects from where it went down to where the
//! pointer is, within that block (between two blocks lie the shell's prompt and echo, which are not shown and are not copied); a double
//! click selects a word; Ctrl+C or the copy keys copy it. The output is the terminal's lines, so the selection is the live grid's own
//! [`Selection`] on them; where each block's output was drawn is in `Geo::outs`.
use winrust_ui::frame::Cx;

use super::model::{OutArea, Terminal, copied_text};
use super::select::{Pos, Selection};

/// The place in the output under a point: in the area of block `prefer` when it is given and has output, else in the area nearest to
/// the point (above the first line is its first line, below the last its last).
#[must_use]
pub fn pos_in(outs: &[Option<OutArea>], cell: (f32, f32), x: f32, y: f32, prefer: Option<usize>) -> Option<Pos> {
    let distance = |a: &OutArea| if y < a.r.y { a.r.y - y } else if y > a.r.y + a.r.h { y - a.r.y - a.r.h } else { 0.0 };
    let area = prefer.and_then(|i| outs.get(i).copied().flatten()).filter(|a| distance(a) == 0.0).or_else(|| {
        outs.iter().flatten().copied().min_by(|a, b| distance(a).total_cmp(&distance(b)))
    })?;
    let row = ((y - area.r.y) / cell.1.max(1.0)).floor().clamp(0.0, area.lines.saturating_sub(1) as f32) as u64;
    let col = ((x - area.r.x) / cell.0.max(1.0)).floor().max(0.0) as usize;
    Some(Pos { line: area.first + row, col })
}

impl Terminal {
    fn flow_pos(&self, x: f32, y: f32, prefer: Option<usize>) -> Option<Pos> {
        pos_in(&self.geo.outs, self.geo.bcell, x, y, prefer)
    }

    /// The button went down on block `vi` of the view: a selection of its text starts there (Shift extends the one there is).
    pub fn pick_down(&mut self, vi: usize, x: f32, y: f32, shift: bool) {
        let at = self.flow_pos(x, y, Some(vi)).filter(|_| self.geo.outs.get(vi).is_some_and(Option::is_some));
        let Some(t) = self.tab_mut() else { return };
        match (at, t.sel.as_mut()) {
            (Some(at), Some(s)) if shift => s.head = at,
            (Some(at), _) => t.sel = Some(Selection::start(at)),
            (None, _) => t.sel = None,
        }
        t.dragging = at.is_some();
    }

    /// The pointer moved with the button held: the selection follows it.
    pub fn pick_drag(&mut self, x: f32, y: f32, cx: &mut Cx) {
        if !self.tab().is_some_and(|t| t.dragging) {
            return;
        }
        // the block the selection began in is where it stays
        let anchor = self.tab().and_then(|t| t.sel).map(|s| s.anchor.line);
        let area = self.geo.outs.iter().flatten().copied().find(|a| anchor.is_some_and(|l| l >= a.first && l < a.first + a.lines as u64));
        let at = area.and_then(|a| pos_in(&[Some(a)], self.geo.bcell, x, y, None));
        if let (Some(at), Some(t)) = (at, self.tab_mut())
            && let Some(s) = t.sel.as_mut()
        {
            s.drag(at);
        }
        cx.invalidate();
    }

    /// The button was let go of: a click that did not move selects no text (it selects the block, see `click_block`).
    pub fn pick_up(&mut self) {
        if let Some(t) = self.tab_mut() {
            t.dragging = false;
            if t.sel.is_some_and(|s| s.is_empty()) {
                t.sel = None;
            }
        }
    }

    /// A double click on the output of block `vi`: the word under it.
    pub fn pick_word(&mut self, vi: usize, x: f32, y: f32) {
        let Some(at) = self.flow_pos(x, y, Some(vi)).filter(|_| self.geo.outs.get(vi).is_some_and(Option::is_some)) else { return };
        let Some(t) = self.tab_mut() else { return };
        let word = Selection::word(&t.term.lock().unwrap_or_else(|e| e.into_inner()), at);
        t.sel = Some(word);
    }

    /// Text of the output is selected.
    #[must_use]
    pub fn picked(&self) -> bool {
        self.tab().is_some_and(|t| t.sel.is_some_and(|s| !s.is_empty()))
    }

    /// Copies the selected text of the output and lets go of it; false when nothing is selected.
    pub fn copy_picked(&mut self, cx: &mut Cx) -> bool {
        let Some(t) = self.tab() else { return false };
        let Some(sel) = t.sel.filter(|s| !s.is_empty()) else { return false };
        let text = sel.text(&t.term.lock().unwrap_or_else(|e| e.into_inner()));
        if let Some(t) = self.tab_mut() {
            t.sel = None;
        }
        if text.is_empty() {
            return false;
        }
        let lines = text.lines().count();
        self.be.set_clipboard(&text);
        cx.toast(copied_text(lines), None);
        cx.invalidate();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_ui::gfx::Rect;

    const CELL: (f32, f32) = (10.0, 20.0);

    fn outs() -> Vec<Option<OutArea>> {
        vec![Some(OutArea { r: Rect::new(50.0, 100.0, 800.0, 60.0), first: 10, lines: 3 }), None, Some(OutArea { r: Rect::new(50.0, 300.0, 800.0, 40.0), first: 40, lines: 2 })]
    }

    #[test]
    fn a_point_on_the_output_is_its_line_and_column() {
        assert_eq!(pos_in(&outs(), CELL, 75.0, 125.0, Some(0)), Some(Pos { line: 11, col: 2 }));
        assert_eq!(pos_in(&outs(), CELL, 51.0, 339.0, Some(2)), Some(Pos { line: 41, col: 0 }));
    }

    #[test]
    fn between_and_beyond_the_areas_the_nearest_line_is_taken() {
        // just under the first block's output: its last line
        assert_eq!(pos_in(&outs(), CELL, 60.0, 170.0, None), Some(Pos { line: 12, col: 1 }));
        // above everything: the first line; left of the text: column 0
        assert_eq!(pos_in(&outs(), CELL, 0.0, 0.0, None), Some(Pos { line: 10, col: 0 }));
        // a block with no output is passed over
        assert_eq!(pos_in(&outs(), CELL, 60.0, 290.0, Some(1)), Some(Pos { line: 40, col: 1 }));
        assert_eq!(pos_in(&[None], CELL, 1.0, 1.0, None), None);
    }
}
