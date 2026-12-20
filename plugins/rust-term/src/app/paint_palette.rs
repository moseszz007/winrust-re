//! Painting the command palette (the design's `.pal`): the window dimmed, a card of 520 at the top middle with the field, "Esc", and the
//! commands the text leaves, the part of each name up to where the text was found in the accent, its keys at the right.
use winrust_common::t;
use winrust_ui::anim::{EASE, SPRING};
use winrust_ui::frame::{Frame, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::field::{FieldStyle, field_with};
use winrust_ui::widgets::look::{T1, T2, T3, T4, accent};

use super::draw::{CAPTION_H, Edge, plate};
use super::model::Terminal;
use super::over::{ID_OVER_BACK, Over};
use super::palette::ROWS;

pub const ID_PAL_FIELD: Id = 712;
pub const ID_PAL_ROW: Id = 720;

const EDGE: Edge = Edge { dy: 30.0, blur: 80.0, shadow: 0.55, outer: 0.55, inner: 0.1 };
const W: f32 = 520.0;
const HEAD_H: f32 = 48.0;
const PAD: f32 = 6.0;
const ROW_H: f32 = 36.0;
const GLASS: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4";

impl Terminal {
    /// The palette over the window `win`.
    pub(super) fn paint_palette(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, win: Rect) {
        let k = f.tween(ID_PAL_FIELD - 1, 3, 1.0, 200, SPRING);
        let dim = f.tween(ID_PAL_FIELD - 1, 4, 1.0, 200, EASE);
        let (all, shown) = self.palette_rows();
        let dimmed = self.settings.dim;
        let hover = f.hover;
        let Some(Over::Palette(p)) = self.over.as_mut() else { return };
        p.keep(shown.len());
        // the design's `.dim`: the window behind goes darker, and a click on it closes the palette
        if dimmed {
            c.fill(win, 0.0, Rgba::css(0, 0, 0, 0.35 * dim));
        }
        f.item(ID_OVER_BACK, win);
        let w = W.min(win.w - 20.0);
        let rows = shown.len().min(ROWS);
        let list_h = if shown.is_empty() { PAD + 24.0 + 20.0 + 24.0 + PAD } else { PAD + rows as f32 * (ROW_H + 1.0) - 1.0 + PAD };
        let r = Rect::new(((win.w - w) / 2.0).round(), CAPTION_H + 10.0 - 8.0 * (1.0 - k), w, HEAD_H + 1.0 + list_h);
        f.mo.hits.focus = Some(ID_PAL_FIELD);
        f.mo.hits.focus_visible = false;
        c.faded(k, |c| {
            c.transformed(r.cx(), r.y, 0.98 + 0.02 * k, 0.0, 0.0, |c| {
                plate(c, r, 14.0, &EDGE);
                f.item(ID_PAL_FIELD - 1, r);
                // the field: the magnifier, the text, "Esc"
                c.icon(GLASS, (r.x + 16.0 + 8.0, r.y + HEAD_H / 2.0), 16.0, 2.2, T3, 0.0);
                let mono = c.mono_cell(11.0, 1.0);
                let esc_w = mono.0 * 3.0;
                c.mono_text("Esc", r.x + r.w - 16.0 - esc_w, r.y + (HEAD_H - mono.1) / 2.0, mono, 11.0, false, false, T4);
                let field = Rect::new(r.x + 16.0 + 16.0 + 10.0, r.y, (r.w - 42.0 - 16.0 - esc_w - 10.0).max(40.0), HEAD_H);
                let style = FieldStyle { font: Font::new(14.0, 400), icon: None, clear: false, bare: true, radius: 0.0, pad: 0.0 };
                field_with(c, f, ID_PAL_FIELD, field, &mut p.tf, t!("Введите команду", "Type a command", ja: "コマンドを入力", pt: "Digite um comando", zh: "输入命令"), &style);
                c.fill(Rect::new(r.x, r.y + HEAD_H, r.w, 1.0), 0.0, Rgba::white(0.07));
                let list = Rect::new(r.x, r.y + HEAD_H + 1.0, r.w, list_h);
                if shown.is_empty() {
                    c.text(t!("Нет подходящих команд", "No commands match", ja: "一致するコマンドはありません", pt: "Nenhum comando corresponde", zh: "没有匹配的命令"), list, Font::new(13.0, 400), T3, Align::Center);
                    return;
                }
                let qn = p.query().trim().chars().count();
                let mut hovered = None;
                for (n, &(i, at)) in shown.iter().enumerate().skip(p.top).take(ROWS) {
                    let e = &all[i];
                    let row = Rect::new(list.x + PAD, list.y + PAD + (n - p.top) as f32 * (ROW_H + 1.0), list.w - 2.0 * PAD, ROW_H);
                    let id = ID_PAL_ROW + (n - p.top) as Id;
                    f.item(id, row);
                    f.hand();
                    if hover == Some(id) {
                        hovered = Some(n);
                        if p.hovered != Some(n) {
                            p.sel = n;
                        }
                    }
                    if n == p.sel {
                        c.fill(row, 8.0, Rgba::white(0.08));
                    }
                    c.icon(e.icon, (row.x + 10.0 + 8.0, row.cy()), 16.0, 1.9, T2, 0.0);
                    let font = Font::new(13.0, 400);
                    let kw = mono.0 * e.kbd.chars().count() as f32;
                    if !e.kbd.is_empty() {
                        c.mono_text(&e.kbd, row.x + row.w - 10.0 - kw, row.cy() - mono.1 / 2.0, mono, 11.0, false, false, T3);
                    }
                    // the design's `m`: the name up to the end of what was typed, in the accent
                    let x = row.x + 10.0 + 16.0 + 12.0;
                    let room = (row.x + row.w - 10.0 - kw - 12.0 - x).max(0.0);
                    let cut = at.map_or(0, |a| a + qn);
                    let head: String = e.label.chars().take(cut).collect();
                    let rest: String = e.label.chars().skip(cut).collect();
                    let hw = if head.is_empty() { 0.0 } else { c.measure(&head, font) };
                    if !head.is_empty() {
                        c.text_fit(&head, Rect::new(x, row.y, room, row.h), font, accent().accent_text(), Align::Start);
                    }
                    c.text_fit(&rest, Rect::new(x + hw, row.y, (room - hw).max(0.0), row.h), font, T1, Align::Start);
                }
                p.hovered = hovered;
            });
        });
    }
}
