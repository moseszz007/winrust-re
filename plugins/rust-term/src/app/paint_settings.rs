//! The settings panel: the design's preview panel (`.stpPanel`, at the top right under the caption) made the product's own. Its sections
//! are the design's (Theme, Session, Typing, Overlays, Text size, Window), each a row of chips as there; a lit chip is what is set, and a
//! click sets it at once and writes it down. Reset puts everything back; Esc or a click outside closes it.
use winrust_common::t;
use winrust_ui::anim::SPRING;
use winrust_ui::frame::{Cx, Frame, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::look::{ON_ACCENT, T1, T2, T3, T4, accent};
use winrust_ui::widgets::scroll::scroll;
use winrust_ui::widgets::scroll_model::Scroll;

use super::draw::{CAPTION_H, Edge, plate};
use super::model::Terminal;
use super::over::{ID_OVER_BACK, Over};
use super::settings::{Flag, SIZES, Settings, Theme};

pub const ID_SET_PANEL: Id = 900;
pub const ID_SET_RESET: Id = 901;
/// The scrolled body (its bar is the next id), for a window too low for the whole panel.
pub const ID_SET_BODY: Id = 902;
pub const ID_SET_CHIP: Id = 910;
pub const MAX_CHIPS: usize = 64;

/// The design's `.stpPanel` shadow and edge, in the window's own colours.
const EDGE: Edge = Edge { dy: 20.0, blur: 50.0, shadow: 0.6, outer: 0.5, inner: 0.1 };
const W: f32 = 300.0;
const PAD: f32 = 12.0;
const CHIP_H: f32 = 26.0;
const GAP: f32 = 4.0;
fn note() -> &'static str {
    t!(
        "Хранится в %APPDATA%\\WinRust\\rs-term.txt",
        "Kept in %APPDATA%\\WinRust\\rs-term.txt",
        ja: "%APPDATA%\\WinRust\\rs-term.txt に保存されます",
        pt: "Mantido em %APPDATA%\\WinRust\\rs-term.txt",
        zh: "保存在 %APPDATA%\\WinRust\\rs-term.txt"
    )
}

/// The open panel.
#[derive(Default)]
pub struct Panel {
    pub scroll: Scroll,
}

/// What a chip sets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Theme(Theme),
    /// The shell new tabs open with (an index into the profiles).
    Shell(usize),
    Flag(Flag),
    Size(f32),
}

pub struct Chip {
    pub label: String,
    pub on: bool,
    pub choice: Choice,
}

/// A section: its title and its rows of chips (a row wraps when it is too long for the panel).
pub struct Group {
    pub title: &'static str,
    pub rows: Vec<Vec<Chip>>,
}

fn flags(s: &Settings, fs: &[Flag]) -> Vec<Chip> {
    fs.iter().map(|&f| Chip { label: f.label().to_owned(), on: s.flag(f), choice: Choice::Flag(f) }).collect()
}

/// The sections as the window is now, in the design's order.
#[must_use]
pub fn groups(t: &Terminal) -> Vec<Group> {
    let s = &t.settings;
    let mut sizes: Vec<f32> = SIZES.to_vec();
    if !sizes.iter().any(|v| (v - t.px).abs() < 0.5) {
        // a size the keys reached is shown among the others, lit
        sizes.push(t.px);
        sizes.sort_by(f32::total_cmp);
    }
    vec![
        Group { title: t!("Тема", "Theme", ja: "テーマ", pt: "Tema", zh: "主题"), rows: vec![Theme::ALL.iter().map(|&th| Chip { label: th.label().to_owned(), on: s.theme == th, choice: Choice::Theme(th) }).collect()] },
        Group {
            title: t!("Сеанс", "Session", ja: "セッション", pt: "Sessão", zh: "会话"),
            rows: vec![t.profiles.iter().enumerate().map(|(i, p)| Chip { label: p.name.clone(), on: i == t.default, choice: Choice::Shell(i) }).collect(), flags(s, &[Flag::Here, Flag::ExitCloses])],
        },
        Group { title: t!("Ввод", "Typing", ja: "入力", pt: "Digitação", zh: "输入"), rows: vec![flags(s, &[Flag::Ghost, Flag::DidYouMean, Flag::Blink])] },
        Group { title: t!("Оверлеи", "Overlays", ja: "オーバーレイ", pt: "Sobreposições", zh: "浮层"), rows: vec![flags(s, &[Flag::Hints, Flag::Dim, Flag::FindCase])] },
        Group { title: t!("Размер текста", "Text size", ja: "文字サイズ", pt: "Tamanho do texto", zh: "文字大小"), rows: vec![sizes.iter().map(|&v| Chip { label: format!("{v}"), on: (v - t.px).abs() < 0.5, choice: Choice::Size(v) }).collect()] },
        Group { title: t!("Окно", "Window", ja: "ウィンドウ", pt: "Janela", zh: "窗口"), rows: vec![flags(s, &[Flag::ConfirmClose])] },
    ]
}

/// The chips in the order their ids count them.
fn chips(gs: &[Group]) -> impl Iterator<Item = &Chip> {
    gs.iter().flat_map(|g| g.rows.iter().flatten())
}

impl Terminal {
    /// What chip `i` (in the order of the panel) sets is set.
    pub fn choose(&mut self, i: usize, cx: &mut Cx) {
        let gs = groups(self);
        let Some(choice) = chips(&gs).nth(i).map(|c| c.choice) else { return };
        match choice {
            Choice::Theme(th) => self.change(|s| s.theme = th, cx),
            Choice::Shell(p) => self.make_default(p, cx),
            Choice::Flag(f) => self.change(|s| s.set_flag(f, !s.flag(f)), cx),
            Choice::Size(v) => self.change(|s| s.px = v, cx),
        }
    }

    /// Reset: everything as it was before it was ever changed.
    pub fn reset_settings(&mut self, cx: &mut Cx) {
        let first = self.profiles.first().map(|p| p.short.clone());
        self.change(|s| *s = Settings { shell: first, ..Settings::default() }, cx);
    }

    /// The panel at the top right of the window `win`.
    pub(super) fn paint_settings(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, win: Rect) {
        let k = f.tween(ID_SET_PANEL, 3, 1.0, 200, SPRING);
        let gs = groups(self);
        f.item(ID_OVER_BACK, win);
        // where every chip goes, the rows wrapped to the panel's width
        let inner = W - 2.0 * PAD;
        let font = Font::new(12.0, 500);
        let title_f = Font::new(11.0, 500);
        let mut y = 0.0f32;
        let mut places: Vec<(f32, f32, f32)> = Vec::new();
        let mut titles: Vec<f32> = Vec::new();
        for g in &gs {
            titles.push(y);
            y += 14.0 + 6.0;
            for row in &g.rows {
                let mut x = 0.0f32;
                for ch in row {
                    let w = (c.measure(&ch.label, font) + 18.0).ceil().min(inner);
                    if x > 0.0 && x + w > inner {
                        x = 0.0;
                        y += CHIP_H + GAP;
                    }
                    places.push((x, y, w));
                    x += w + GAP;
                }
                y += CHIP_H + GAP;
            }
            y += 10.0 - GAP;
        }
        let body_h = y + 16.0;
        let head_h = CHIP_H + 10.0;
        let full = PAD + head_h + body_h + PAD;
        let top = CAPTION_H + 6.0;
        let h = full.min(win.h - top - 10.0).max(head_h + 2.0 * PAD);
        let r = Rect::new(win.w - 10.0 - W, top - 6.0 * (1.0 - k), W, h);
        let Some(Over::Settings(panel)) = self.over.as_mut() else { return };
        c.faded(k, |c| {
            c.transformed(r.x + r.w, r.y, 0.98 + 0.02 * k, 0.0, 0.0, |c| {
                plate(c, r, 14.0, &EDGE);
                f.item(ID_SET_PANEL, r);
                let head = Rect::new(r.x + PAD, r.y + PAD, inner, CHIP_H);
                c.text(t!("Настройки", "Settings", ja: "設定", pt: "Configurações", zh: "设置"), head, Font::new(12.5, 600), T1, Align::Start);
                let reset = t!("Сброс", "Reset", ja: "リセット", pt: "Redefinir", zh: "重置");
                let rw = (c.measure(reset, font) + 18.0).ceil();
                chip(c, f, ID_SET_RESET, Rect::new(head.x + head.w - rw, head.y, rw, CHIP_H), reset, false, font);
                let body = Rect::new(r.x, r.y + PAD + head_h, r.w, r.h - PAD - head_h - PAD);
                scroll(c, f, ID_SET_BODY, body, &mut panel.scroll, body_h, |c, f, view| {
                    for (g, ty) in gs.iter().zip(&titles) {
                        c.text(g.title, Rect::new(r.x + PAD + 2.0, view.at(*ty), inner, 14.0), title_f, T3, Align::Start);
                    }
                    for (i, (ch, (x, y, w))) in chips(&gs).zip(&places).enumerate().take(MAX_CHIPS) {
                        let cr = Rect::new(r.x + PAD + x, view.at(*y), *w, CHIP_H);
                        chip(c, f, ID_SET_CHIP + i as Id, cr, &ch.label, ch.on, font);
                    }
                    c.text(note(), Rect::new(r.x + PAD + 2.0, view.at(body_h - 16.0), inner, 16.0), Font::new(11.0, 400), T4, Align::Start);
                });
            });
        });
    }
}

/// A chip of the design's panel (`.stpChip`): lit in the accent when it is what is set.
#[allow(clippy::too_many_arguments)] // where, what it says, whether it is lit, and in which face
fn chip(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: Id, r: Rect, label: &str, on: bool, font: Font) {
    let hot = f.item(id, r);
    f.hand();
    c.transformed(r.cx(), r.cy(), 1.0 - 0.04 * hot.press, 0.0, 0.0, |c| {
        if on {
            // the suite's ink on an accent fill: dark on the dark style's bright accent, white on the light style's deeper one
            c.fill(r, 7.0, accent().accent_fill());
            c.text(label, r, font, if winrust_common::style::light() { Rgba::pure_white(1.0) } else { ON_ACCENT }, Align::Center);
        } else {
            c.fill(r, 7.0, Rgba::white(0.06 + 0.06 * hot.hover));
            c.text(label, r, font, T2.mix(T1, hot.hover), Align::Center);
        }
    });
}
