//! The shell picker (the design's "New tab with" menu under the new tab button's chevron): a row for each shell with its chip, the word
//! "Default" on the one new tabs open with and the keys that open it, then "Split pane right". The arrows and Enter or the pointer pick
//! one; Esc or a click outside closes it.
use winrust_common::t;
use winrust_ui::anim::SPRING;
use winrust_ui::frame::{Cx, Frame, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::look::{T1, T2, T3, T4};

use super::actions::Action;
use super::draw::{POP_EDGE, plate};
use super::input::{VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP};
use super::look;
use super::model::Terminal;
use super::over::{ID_OVER_BACK, Over};

pub const ID_PICK_ROW: Id = 760;
const SPLIT_ICON: &str = "M4 5h16v14H4zM12 5v14";
const W: f32 = 310.0;
const PAD: f32 = 6.0;
const TITLE_H: f32 = 26.0;
const ROW_H: f32 = 36.0;
/// The hairline between the shells and "Split pane right": 1 with 5 above and below.
const SEP_H: f32 = 11.0;
const SPLIT_H: f32 = 32.0;

/// The open picker: the row the arrows or the pointer are on (the shells, then "Split pane right" last).
#[derive(Default)]
pub struct Picker {
    pub sel: Option<usize>,
    /// The row the pointer was over at the last frame.
    pub hovered: Option<usize>,
}

impl Terminal {
    /// The chevron beside the new tab button: the picker opens under it (the shells that were found since are in it).
    pub fn open_picker(&mut self, cx: &mut Cx) {
        self.refresh_profiles();
        self.over = Some(Over::Picker(Picker::default()));
        cx.invalidate();
    }

    /// What row `i` of the picker does: a new tab with a shell, or the split.
    fn picker_action(&self, i: usize) -> Option<Action> {
        if i < self.profiles.len() {
            Some(Action::NewTab(Some(i)))
        } else if i == self.profiles.len() {
            Some(Action::Split)
        } else {
            None
        }
    }

    /// Row `i` is picked: the picker closes and does it.
    pub fn picker_run(&mut self, i: usize, cx: &mut Cx) {
        let Some(a) = self.picker_action(i) else { return };
        self.over = None;
        self.run(a, cx);
        cx.invalidate();
    }

    /// A key while the picker is open.
    pub fn picker_key(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool, cx: &mut Cx) {
        let n = self.profiles.len() + 1;
        let plain = !ctrl && !shift && !alt;
        let Some(Over::Picker(p)) = self.over.as_mut() else { return };
        match vk {
            VK_ESCAPE if plain => self.over = None,
            VK_DOWN if plain => p.sel = Some(p.sel.map_or(0, |s| (s + 1) % n)),
            VK_UP if plain => p.sel = Some(p.sel.map_or(n - 1, |s| (s + n - 1) % n)),
            VK_RETURN if plain => {
                let sel = p.sel.unwrap_or(self.default);
                self.picker_run(sel, cx);
            }
            _ => {}
        }
        cx.invalidate();
    }

    /// The picker under the chevron: the design's `.cm`, 310 wide, opening from its top left corner.
    pub(super) fn paint_picker(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, win: Rect) {
        let k = f.tween(ID_PICK_ROW - 1, 3, 1.0, 160, SPRING);
        let n = self.profiles.len();
        let h = PAD + TITLE_H + n as f32 * ROW_H + SEP_H + SPLIT_H + PAD;
        let at = self.bar.picker;
        let x = (at.x - 30.0).clamp(4.0, (win.w - W - 4.0).max(4.0));
        let r = Rect::new(x, at.y + at.h + 6.0, W, h);
        f.item(ID_OVER_BACK, win);
        let hover = f.hover;
        let (default, profiles) = (self.default, self.profiles.clone());
        let Some(Over::Picker(p)) = self.over.as_mut() else { return };
        c.faded(k, |c| {
            c.transformed(r.x, r.y, 0.96 + 0.04 * k, 0.0, 0.0, |c| {
                plate(c, r, 12.0, &POP_EDGE);
                f.item(ID_PICK_ROW - 1, r);
                let title = Rect::new(r.x + PAD + 10.0, r.y + PAD, W - 2.0 * PAD - 20.0, TITLE_H);
                c.text(t!("Новая вкладка с оболочкой", "New tab with", ja: "新しいタブのシェル", pt: "Nova aba com", zh: "新建标签页使用"), title, Font::new(12.0, 500), T3, Align::Start);
                let mut y = r.y + PAD + TITLE_H;
                let kfont = Font::new(11.0, 400);
                let mono = c.mono_cell(11.0, 1.0);
                for (i, prof) in profiles.iter().map(Some).chain(std::iter::once(None)).enumerate() {
                    let split = prof.is_none();
                    if split {
                        c.fill(Rect::new(r.x + PAD + 8.0, y + 5.0, W - 2.0 * PAD - 16.0, 1.0), 0.0, Rgba::white(0.07));
                        y += SEP_H;
                    }
                    let row = Rect::new(r.x + PAD, y, W - 2.0 * PAD, if split { SPLIT_H } else { ROW_H });
                    let id = ID_PICK_ROW + i as Id;
                    let hot = f.item(id, row);
                    f.hand();
                    if hover == Some(id) && p.hovered != Some(i) {
                        p.sel = Some(i);
                    }
                    let lit = hot.hover.max(f32::from(p.sel == Some(i)));
                    c.fill(row, 8.0, Rgba::white(0.08 * lit));
                    let (label, kbd) = match prof {
                        None => (t!("Разделить панель вправо", "Split pane right", ja: "ペインを右に分割", pt: "Dividir painel à direita", zh: "向右拆分窗格").to_owned(), Action::Split.hint()),
                        Some(pr) => (pr.name.clone(), Action::NewTab(Some(i)).hint()),
                    };
                    let kw = mono.0 * kbd.chars().count() as f32;
                    let mut right = row.x + row.w - 10.0;
                    c.mono_text(&kbd, right - kw, row.cy() - mono.1 / 2.0, mono, 11.0, false, false, T4);
                    right -= kw + 10.0;
                    if let Some(pr) = prof {
                        let chip = Rect::new(row.x + 10.0, row.cy() - 10.0, 20.0, 20.0);
                        c.fill(chip, 5.0, look::plain(look::chip(pr.kind).bg));
                        let g = pr.glyph();
                        let cell = c.mono_cell(9.0, 1.0);
                        c.mono_text(g, chip.cx() - cell.0 * g.chars().count() as f32 / 2.0, chip.cy() - cell.1 / 2.0, cell, 9.0, true, false, Rgba::pure_white(1.0));
                        if i == default {
                            let default_label = t!("По умолчанию", "Default", ja: "既定", pt: "Padrão", zh: "默认");
                            let dw = c.measure(default_label, kfont).ceil();
                            c.text(default_label, Rect::new(right - dw, row.y, dw + 1.0, row.h), kfont, T3, Align::Start);
                            right -= dw + 10.0;
                        }
                    } else {
                        c.icon(SPLIT_ICON, (row.x + 10.0 + 2.0 + 8.0, row.cy()), 16.0, 1.9, T2, 0.0);
                    }
                    let lx = row.x + 10.0 + 20.0 + 10.0;
                    let font = if split { Font::new(13.0, 400) } else { Font::new(13.0, 500) };
                    c.text_fit(&label, Rect::new(lx, row.y, (right - lx).max(0.0), row.h), font, T1, Align::Start);
                    y += row.h;
                }
            });
        });
        p.hovered = hover.and_then(|h| (ID_PICK_ROW..=ID_PICK_ROW + n as Id).contains(&h).then(|| (h - ID_PICK_ROW) as usize));
    }
}
