//! Painting the find bar (the design's `.find`: the magnifier, the field, "1 of 2", previous, next, close) at the top right of the
//! focused pane, and the matches it found: every match on a soft yellow, the current one on a strong yellow with dark text, in the
//! blocks and on the live grid alike.
use winrust_common::t;
use winrust_ui::anim::SPRING;
use winrust_ui::frame::{Frame, Id};
use winrust_ui::gfx::{Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::field::{FieldStyle, field_with};
use winrust_ui::widgets::look::{T1, T2, T3};

use super::draw::{Edge, plate};
use super::look::RED;
use super::model::Terminal;
use crate::vt::grid::Cell;

pub const ID_FIND_BAR: Id = 700;
pub const ID_FIND_FIELD: Id = 701;
pub const ID_FIND_PREV: Id = 703;
pub const ID_FIND_NEXT: Id = 704;
pub const ID_FIND_CLOSE: Id = 705;

/// The bar's shadow and edges (`0 0 0 1px rgba(0,0,0,.5), inset 0 0 0 1px rgba(ink,.1), 0 10px 30px rgba(0,0,0,.45)`).
const EDGE: Edge = Edge { dy: 10.0, blur: 30.0, shadow: 0.45, outer: 0.5, inner: 0.1 };
/// The bar without its count: 10 in, the magnifier 13, the field 170, three buttons of 26, gaps of 4, 4 at the end; the count is 56
/// at least, and the bar grows to the left for a longer one ("No results").
const BAR_W: f32 = 10.0 + 13.0 + 4.0 + 170.0 + 4.0 + 3.0 * (4.0 + 26.0) + 4.0;
const COUNT_W: f32 = 56.0;
pub const BAR_H: f32 = 36.0;
/// How much lower the blocks begin while the bar is open (the design's `padTop`: 56 for 12).
pub const PAD_FIND: f32 = 44.0;

const GLASS: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4";
const UP: &str = "M6 15l6-6 6 6";
const DOWN: &str = "M6 9l6 6 6-6";
const CLOSE: &str = "M6 6l12 12M18 6L6 18";

/// The marks of the design, the same in both modes: `rgba(242,204,107,.25)`, the current one at `.85` with `#15161b` on it.
fn mark(a: f32) -> Rgba {
    Rgba::new(242.0 / 255.0, 204.0 / 255.0, 107.0 / 255.0, a)
}
const ON_MARK: Rgba = Rgba::new(0x15 as f32 / 255.0, 0x16 as f32 / 255.0, 0x1b as f32 / 255.0, 1.0);

impl Terminal {
    /// How far the bar has come in (0 while it is closed): it slides down and fades in over 200 ms, as `findIn` does.
    pub(super) fn find_shown(&self, f: &mut Frame<'_>) -> f32 {
        if self.find.is_some() && self.ids == 0 { f.tween(ID_FIND_BAR, 3, 1.0, 200, SPRING) } else { 0.0 }
    }

    /// The bar at the top right of the focused pane `pane`.
    pub(super) fn paint_find_bar(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, pane: Rect) {
        let k = self.find_shown(f);
        let Some(find) = self.find.as_mut() else { return };
        let (count, none) = find.count();
        let mono = c.mono_cell(11.5, 1.0);
        let count_w = (count.chars().count() as f32 * mono.0).ceil().max(COUNT_W);
        let w = BAR_W + count_w;
        let r = Rect::new((pane.x + pane.w - 14.0 - w).max(pane.x + 4.0), pane.y + 10.0 - 6.0 * (1.0 - k), w.min(pane.w - 8.0), BAR_H);
        // the field shows the caret while it has the keys (the model says who has them, not the window's focus)
        if find.typing {
            f.mo.hits.focus = Some(ID_FIND_FIELD);
            f.mo.hits.focus_visible = false;
        } else if f.mo.hits.focus == Some(ID_FIND_FIELD) {
            f.mo.hits.focus = None;
        }
        c.faded(k, |c| {
            plate(c, r, 10.0, &EDGE);
            f.item(ID_FIND_BAR, r);
            c.icon(GLASS, (r.x + 10.0 + 6.5, r.cy()), 13.0, 2.2, T3, 0.0);
            let field = Rect::new(r.x + 27.0, r.y, 170.0, r.h);
            let style = FieldStyle { font: Font::new(13.0, 400), icon: None, clear: false, bare: true, radius: 0.0, pad: 4.0 };
            field_with(c, f, ID_FIND_FIELD, field, &mut find.tf, t!("Найти в выводе", "Find in output", ja: "出力を検索", pt: "Localizar na saída", zh: "在输出中查找"), &style);
            let n = count.chars().count() as f32;
            let cx = field.x + field.w + 4.0;
            c.mono_text(&count, cx + count_w - n * mono.0, r.cy() - mono.1 / 2.0, mono, 11.5, false, false, if none { RED } else { T3 });
            let mut x = cx + count_w + 4.0;
            for (id, d, size, stroke, tip) in [
                (ID_FIND_PREV, UP, 12.0, 2.6, t!("Предыдущее (Shift+Enter)", "Previous (Shift+Enter)", ja: "前へ (Shift+Enter)", pt: "Anterior (Shift+Enter)", zh: "上一个 (Shift+Enter)")),
                (ID_FIND_NEXT, DOWN, 12.0, 2.6, t!("Следующее (Enter)", "Next (Enter)", ja: "次へ (Enter)", pt: "Próximo (Enter)", zh: "下一个 (Enter)")),
                (ID_FIND_CLOSE, CLOSE, 10.0, 2.8, t!("Закрыть (Esc)", "Close (Esc)", ja: "閉じる (Esc)", pt: "Fechar (Esc)", zh: "关闭 (Esc)")),
            ] {
                let b = Rect::new(x, r.cy() - 13.0, 26.0, 26.0);
                let hot = f.item(id, b);
                f.hand();
                f.tip(tip);
                c.transformed(b.cx(), b.cy(), 1.0 - 0.06 * hot.press, 0.0, 0.0, |c| {
                    c.fill(b, 7.0, Rgba::white(0.08 * hot.hover));
                    c.icon(d, (b.cx(), b.cy()), size, stroke, T2.mix(T1, hot.hover), 0.0);
                });
                x += 30.0;
            }
        });
    }

    /// The matches on one line of block `key` (0: the live grid) drawn at `(x0, y)`: under the text the plates (`over` false), over it
    /// the current match again with its dark text (`over` true).
    #[allow(clippy::too_many_arguments)] // which line, its cells, where, and which half of the drawing
    pub(super) fn paint_found(&self, c: &mut Canvas<'_>, key: u64, line: u64, cells: &[Cell], x0: f32, y: f32, cell: (f32, f32), over: bool) {
        if self.ids != 0 {
            return;
        }
        let Some(find) = self.find.as_ref() else { return };
        for (s, e, cur) in find.on_line(key, line) {
            let r = Rect::new(x0 + s as f32 * cell.0, y, (e - s) as f32 * cell.0, cell.1);
            if !over {
                if !cur {
                    c.fill(r, 2.0, mark(0.25));
                }
                continue;
            }
            if !cur {
                continue;
            }
            c.fill(r, 2.0, mark(0.85));
            for (col, cl) in cells.iter().enumerate().take(e).skip(s) {
                if cl.width == 0 || cl.ch == ' ' || cl.ch == '\0' {
                    continue;
                }
                let bold = cl.pen.flags.contains(crate::vt::grid::Flags::BOLD);
                c.mono_text(&cl.ch.to_string(), x0 + col as f32 * cell.0, y, cell, self.px, bold, false, ON_MARK);
            }
        }
    }
}
