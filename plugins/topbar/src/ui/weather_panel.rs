//! The weather panel: the place, the sky drawn by hand (`Canvas` shapes, no icon font has a weather set — the same way the
//! old chip drew it), the current temperature and the five-day forecast as five equal cards. The city can be changed in the
//! field at the bottom: Enter (or the button) resolves it through Open-Meteo's geocoding in `crate::weather::set_city` and
//! saves the place for the next start. All data comes from [`crate::weather`]; the panel only draws it and asks for a
//! repaint when the background fetch finishes.

use winrust_common::style::{Side, pal};

use super::anim::EASE;
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Entry, Frame, Id, Look, Origin, Place, Shadow};
use crate::weather::{self, Day, Sky};

const W: f32 = 380.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 116.0;
const FORECAST: f32 = 116.0;
const FOOT_H: f32 = 48.0;

const T1: Rgba = Rgba::css(236, 238, 244, 1.0);
const T2: Rgba = Rgba::css(163, 169, 184, 1.0);
const T3: Rgba = Rgba::css(138, 144, 162, 1.0);
const WARN: Rgba = Rgba::css(255, 154, 154, 1.0);
const SUN: Rgba = Rgba::pair(0xffc857, 0xe09000);
const CLOUD: Rgba = Rgba::pair(0xdbe1ec, 0x6b768c);
const CLOUD2: Rgba = Rgba::pair(0xb8c1d2, 0x566176);
const DROP: Rgba = Rgba::pair(0x74b9ff, 0x2b7bd6);

const OPEN_APP: i32 = 1;
const FIELD: i32 = 2;
const SUBMIT: i32 = 3;

const EXTERNAL: &str = "M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5";

/// A cloud drawn from three round puffs and a rounded base, `s` = 1 is about 40 DIPs wide.
fn cloud(c: &mut Canvas<'_>, cx: f32, cy: f32, s: f32, col: Rgba) {
    c.circle(cx - 10.0 * s, cy + 2.0 * s, 8.0 * s, col);
    c.circle(cx - 1.0 * s, cy - 4.0 * s, 11.0 * s, col);
    c.circle(cx + 10.0 * s, cy + 1.0 * s, 8.5 * s, col);
    c.fill(Rect::new(cx - 18.0 * s, cy + 1.0 * s, 36.0 * s, 10.0 * s), 5.0 * s, col);
}

/// The sky of a weather code in a square `size` DIPs around `(cx, cy)`; `cut` is the background the night's crescent is cut
/// from (the panel's tone, or the bar's colour on the bar chip).
pub(crate) fn draw_sky(c: &mut Canvas<'_>, (cx, cy): (f32, f32), size: f32, sky: Sky, night: bool, cut: Rgba) {
    let s = size / 56.0;
    let sun = |c: &mut Canvas<'_>, x: f32, y: f32, r: f32| {
        if night {
            // a crescent: the light disc and a shadow disc cut out of it by the background tone
            c.circle(x, y, r, SUN);
            c.circle(x + r * 0.42, y - r * 0.28, r * 0.86, cut);
        } else {
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                let (dx, dy) = (a.cos(), a.sin());
                c.line(x + dx * (r + 2.6 * s), y + dy * (r + 2.6 * s), x + dx * (r + 6.0 * s), y + dy * (r + 6.0 * s), 2.0 * s, SUN);
            }
            c.circle(x, y, r, SUN);
        }
    };
    match sky {
        Sky::Clear => sun(c, cx, cy, 11.0 * s),
        Sky::Partly => {
            sun(c, cx - 8.0 * s, cy - 8.0 * s, 8.5 * s);
            cloud(c, cx + 3.0 * s, cy + 6.0 * s, 0.78 * s, CLOUD);
        }
        Sky::Cloudy => {
            cloud(c, cx - 7.0 * s, cy - 5.0 * s, 0.62 * s, CLOUD2);
            cloud(c, cx + 4.0 * s, cy + 5.0 * s, 0.85 * s, CLOUD);
        }
        Sky::Fog => {
            cloud(c, cx, cy - 6.0 * s, 0.85 * s, CLOUD);
            for i in 0..3 {
                let y = cy + 12.0 * s + i as f32 * 5.0 * s;
                let inset = if i == 1 { 7.0 * s } else { 2.0 * s };
                c.line(cx - 18.0 * s + inset, y, cx + 18.0 * s - inset, y, 2.0 * s, T3);
            }
        }
        Sky::Rain => {
            cloud(c, cx, cy - 7.0 * s, 0.85 * s, CLOUD);
            for i in 0..3 {
                let x = cx - 11.0 * s + i as f32 * 10.0 * s;
                c.line(x + 2.0 * s, cy + 10.0 * s, x - 2.0 * s, cy + 19.0 * s, 2.2 * s, DROP);
            }
        }
        Sky::Snow => {
            cloud(c, cx, cy - 7.0 * s, 0.85 * s, CLOUD);
            for i in 0..3 {
                let (x, y) = (cx - 11.0 * s + i as f32 * 10.0 * s, cy + 14.5 * s);
                c.line(x - 3.0 * s, y, x + 3.0 * s, y, 1.8 * s, DROP);
                c.line(x, y - 3.0 * s, x, y + 3.0 * s, 1.8 * s, DROP);
            }
        }
        Sky::Thunder => {
            cloud(c, cx, cy - 8.0 * s, 0.85 * s, CLOUD2);
            c.line(cx + 2.0 * s, cy + 6.0 * s, cx - 4.0 * s, cy + 15.0 * s, 2.4 * s, SUN);
            c.line(cx - 4.0 * s, cy + 15.0 * s, cx + 2.0 * s, cy + 15.0 * s, 2.4 * s, SUN);
            c.line(cx + 2.0 * s, cy + 15.0 * s, cx - 3.0 * s, cy + 24.0 * s, 2.4 * s, SUN);
        }
    }
}

fn fits<'a>(c: &mut Canvas<'_>, s: &'a str, font: Font, w: f32) -> std::borrow::Cow<'a, str> {
    if c.measure(s, font) <= w {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut t = s.to_string();
    while t.pop().is_some() {
        let cand = format!("{}…", t.trim_end());
        if c.measure(&cand, font) <= w {
            return std::borrow::Cow::Owned(cand);
        }
    }
    std::borrow::Cow::Borrowed("")
}

pub struct WeatherPanel {
    side: Side,
    /// The city field is active: characters go to `input`.
    editing: bool,
    input: String,
    size: (f32, f32),
}

impl WeatherPanel {
    #[must_use]
    pub fn new(side: Side) -> Self {
        let h = Self::height(&weather::note());
        Self { side, editing: false, input: String::new(), size: (W, h) }
    }

    fn height(note: &str) -> f32 {
        let note_h = if note.is_empty() { 0.0 } else { 20.0 };
        HEAD + FORECAST + FOOT_H + note_h + PAD
    }

    fn field(&self) -> Rect {
        let note_h = if weather::note().is_empty() { 0.0 } else { 20.0 };
        Rect::new(PAD, HEAD + FORECAST + note_h + 4.0, W - 2.0 * PAD - 76.0, 34.0)
    }

    fn submit_rect(&self) -> Rect {
        let f = self.field();
        Rect::new(W - PAD - 68.0, f.y, 68.0, 34.0)
    }

    fn open_rect(&self) -> Rect {
        Rect::new(W - PAD - 28.0, 10.0, 28.0, 28.0)
    }

    fn submit(&mut self) {
        let name = self.input.trim().to_string();
        if !name.is_empty() {
            weather::set_city(&name);
        }
        self.editing = false;
        self.input.clear();
    }
}

impl Content for WeatherPanel {
    fn id(&self) -> Id {
        Id::Weather
    }

    fn look(&self) -> Look {
        Look::dense(22.0, Shadow { dy: 30.0, blur: 80.0, color: Rgba::css(4, 6, 20, 0.65) })
    }

    fn entry(&self) -> Entry {
        Entry { origin: if self.side == Side::Bottom { Origin::Frac(1.0, 1.0) } else { Origin::Button }, ..Entry::pop() }
    }

    fn place(&self) -> Place {
        Place { along: Along::ScreenEnd, ..Place::default() }
    }

    fn size(&mut self, _g: &mut Gfx) -> (f32, f32) {
        self.size = (W, Self::height(&weather::note()));
        self.size
    }

    fn resized(&mut self, _g: &mut Gfx, _now: u64) -> Option<(f32, f32)> {
        let new = (W, Self::height(&weather::note()));
        (new != std::mem::replace(&mut self.size, new)).then_some(new)
    }

    fn pulse(&self) -> u32 {
        1000
    }

    fn typing(&self) -> bool {
        self.editing
    }

    fn text(&mut self, ch: char, _cx: &mut Cx) {
        if self.editing && !ch.is_control() && self.input.chars().count() < 40 {
            self.input.push(ch);
        }
    }

    fn key(&mut self, vk: u32, _cx: &mut Cx) -> bool {
        const BACKSPACE: u32 = 0x08;
        const RETURN: u32 = 0x0D;
        const ESCAPE: u32 = 0x1B;
        if !self.editing {
            return false;
        }
        match vk {
            RETURN => self.submit(),
            ESCAPE => {
                self.editing = false;
                self.input.clear();
            }
            BACKSPACE => {
                self.input.pop();
            }
            _ => {}
        }
        true
    }

    fn escape(&mut self) -> bool {
        if self.editing {
            self.editing = false;
            self.input.clear();
            true
        } else {
            false
        }
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let place = weather::place_name();
        let place_title = if place.is_empty() { t!("Погода", "Weather", ja: "天気", pt: "Clima", zh: "天气").to_string() } else { place };
        let title = fits(c, &place_title, Font::new(15.0, 600), W - 2.0 * PAD - 40.0);
        c.text_fit(&title, Rect::new(PAD, 14.0, W - 2.0 * PAD - 40.0, 20.0), Font::new(15.0, 600), T1, Align::Start);

        // open the Windows Weather app (or the forecast page)
        let ob = self.open_rect();
        let hot = f.hover(OPEN_APP, 200, EASE);
        c.fill(ob, 9.0, Rgba::white(0.06 + 0.07 * hot));
        c.icon(EXTERNAL, (ob.cx(), ob.cy()), 15.0, 2.0, T2, 0.0);

        let night = weather::night();
        let panel_cut = Rgba::pair(0x191a20, 0xf4f6fa);
        match weather::value() {
            Some((temp, code)) => {
                draw_sky(c, (PAD + 32.0, 74.0), 64.0, weather::sky(code, night), night, panel_cut);
                let big = format!("{temp}°");
                let bf = Font::new(42.0, 600).tracking(-0.02).tabular();
                let bw = c.measure(&big, bf);
                c.text(&big, Rect::new(PAD + 76.0, 42.0, 140.0, 50.0), bf, T1, Align::Start);
                let cond = weather::condition(code);
                c.text(cond, Rect::new(PAD + 76.0 + bw + 8.0, 64.0, W - PAD - (PAD + 76.0 + bw + 8.0), 20.0), Font::new(14.0, 400), T2, Align::Start);
                if let Some(d) = weather::days().first() {
                    let range = tf!("Макс. {}°  ·  Мин. {}°", "High {}°  ·  Low {}°", ja: "最高 {}°  ·  最低 {}°", pt: "Máx. {}°  ·  Mín. {}°", zh: "最高 {}°  ·  最低 {}°", d.max, d.min);
                    c.text(&range, Rect::new(PAD + 78.0, 92.0, W - 2.0 * PAD - 78.0, 16.0), Font::new(11.5, 400), T3, Align::Start);
                }
            }
            None => {
                // still loading (the background thread retries every 20 seconds when the network was not ready)
                c.circle(PAD + 32.0, 74.0, 22.0, Rgba::white(0.07));
                c.icon(EXTERNAL, (PAD + 32.0, 74.0), 18.0, 2.0, T3, 0.0);
                c.text("—°", Rect::new(PAD + 76.0, 42.0, 140.0, 50.0), Font::new(42.0, 600).tabular(), T3, Align::Start);
                c.text(t!("Загрузка…", "Loading…", ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…"), Rect::new(PAD + 76.0, 64.0, 200.0, 20.0), Font::new(14.0, 400), T3, Align::Start);
            }
        }

        c.fill(Rect::new(PAD, HEAD - 2.0, W - 2.0 * PAD, 1.0), 0.0, Rgba::white(0.08));

        // the five-day forecast: one card per day
        let days = weather::days();
        let today = weather::local_date();
        if days.is_empty() {
            c.text(t!("Прогноз пока недоступен", "Forecast is not available yet", ja: "予報はまだ取得できていません", pt: "A previsão ainda não está disponível", zh: "预报尚不可用"), Rect::new(PAD, HEAD + 44.0, W - 2.0 * PAD, 20.0), Font::new(12.0, 400), T3, Align::Center);
        } else {
            let inner = W - 2.0 * PAD;
            let col = inner / 5.0;
            for (i, d) in days.iter().take(5).enumerate() {
                draw_day(c, f, PAD + col * i as f32, HEAD + 6.0, col, i, d, &today, accent, panel_cut);
            }
        }

        // the note ("city not found"), the city field and its button
        let note = weather::note();
        if !note.is_empty() {
            let n = fits(c, &note, Font::new(11.5, 400), W - 2.0 * PAD);
            c.text(&n, Rect::new(PAD, HEAD + FORECAST, W - 2.0 * PAD, 16.0), Font::new(11.5, 400), WARN, Align::Start);
        }
        let field = self.field();
        let fhot = f.hover(FIELD, 180, EASE);
        let active = f.tween(FIELD, 1, f32::from(self.editing), 180, EASE);
        c.fill(field, 10.0, Rgba::white(0.06 + 0.03 * fhot + 0.03 * active));
        c.ring(field, 10.0, 1.0, if self.editing { accent.alpha(0.35 + 0.55 * active) } else { Rgba::white(0.06 + 0.08 * fhot) });
        let name_font = Font::new(12.5, 400);
        if self.editing {
            if self.input.is_empty() {
                c.text(t!("Название города…", "City name…", ja: "都市名…", pt: "Nome da cidade…", zh: "城市名称…"), Rect::new(field.x + 12.0, field.y, field.w - 24.0, field.h), name_font, T3, Align::Start);
            } else {
                let shown = fits(c, &self.input, name_font, field.w - 30.0);
                c.text(&shown, Rect::new(field.x + 12.0, field.y, field.w - 24.0, field.h), name_font, T1, Align::Start);
            }
            // a steady accent caret after what has been typed
            let w = c.measure(&self.input, name_font).min(field.w - 22.0);
            let cx = (field.x + 12.0 + w + 2.0).min(field.x + field.w - 8.0);
            c.fill(Rect::new(cx, field.y + 8.0, 1.5, field.h - 16.0), 0.75, accent);
        } else {
            let hint = t!("Изменить город…", "Change city…", ja: "都市を変更…", pt: "Alterar cidade…", zh: "更改城市…");
            c.text(hint, Rect::new(field.x + 12.0, field.y, field.w - 24.0, field.h), name_font, T3, Align::Start);
        }
        let sb = self.submit_rect();
        let shot = f.hover(SUBMIT, 180, EASE);
        let can = self.editing && !self.input.trim().is_empty();
        let s_bg = if can { accent.accent_fill() } else { Rgba::white(0.07) };
        c.fill(sb, 10.0, s_bg);
        if shot > 0.0 {
            c.fill(sb, 10.0, Rgba::white(0.08 * shot));
        }
        c.text(t!("Найти", "Find", ja: "検索", pt: "Buscar", zh: "查找"), sb, Font::new(12.5, 600), if can { Rgba::pair(0x0b1220, 0xffffff) } else { T3 }, Align::Center);
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        if self.open_rect().contains(x, y) {
            return Some(OPEN_APP);
        }
        if self.submit_rect().contains(x, y) {
            return Some(SUBMIT);
        }
        if self.field().contains(x, y) {
            return Some(FIELD);
        }
        None
    }

    fn click(&mut self, id: i32, b: Button, _cx: &mut Cx) {
        if b != Button::Left {
            return;
        }
        match id {
            OPEN_APP => weather::open_app(),
            FIELD => {
                self.editing = true;
            }
            SUBMIT => self.submit(),
            _ => {}
        }
    }

    fn animating(&self, _now: u64) -> bool {
        false
    }
}

/// One column of the forecast: the day, its sky, the high and the low.
fn draw_day(c: &mut Canvas<'_>, f: &mut Frame<'_>, x: f32, y: f32, col: f32, i: usize, d: &Day, today: &str, accent: Rgba, cut: Rgba) {
    let card = Rect::new(x + 3.0, y, col - 6.0, 106.0);
    let first = i == 0 || d.date == today;
    let hover = f.hover(100 + i as i32, 180, EASE);
    c.fill(card, 14.0, if first { accent.accent_fill().alpha(0.2) } else { Rgba::white(0.045 + 0.03 * hover) });
    if first {
        c.ring(card, 14.0, 1.0, accent.accent_fill().alpha(0.35));
    }
    let label = weather::day_label(&d.date, today);
    c.text_fit(&label, Rect::new(card.x, card.y + 9.0, card.w, 16.0), Font::new(12.0, 600), if first { T1 } else { T2 }, Align::Center);
    draw_sky(c, (card.cx(), card.y + 46.0), 32.0, weather::sky(d.code, false), false, cut);
    c.text(&format!("{}°", d.max), Rect::new(card.x, card.y + 66.0, card.w, 18.0), Font::new(13.0, 600).tabular(), T1, Align::Center);
    c.text(&format!("{}°", d.min), Rect::new(card.x, card.y + 84.0, card.w, 16.0), Font::new(11.5, 400).tabular(), T3, Align::Center);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_380_wide_and_the_field_and_button_take_clicks() {
        let mut p = WeatherPanel::new(Side::Bottom);
        assert_eq!(p.id(), Id::Weather);
        assert_eq!(p.place().along, Along::ScreenEnd);
        assert_eq!(p.size.0, W);
        assert!(!p.typing());
        let field = p.field();
        assert_eq!(p.hit(field.cx(), field.cy()), Some(FIELD));
        let submit = p.submit_rect();
        assert_eq!(p.hit(submit.cx(), submit.cy()), Some(SUBMIT));
        let mut cx = Cx::default();
        p.click(FIELD, Button::Left, &mut cx);
        assert!(p.typing());
        p.text('М', &mut cx);
        p.text('о', &mut cx);
        p.text('с', &mut cx);
        p.key(0x08, &mut cx); // Backspace goes through `key`, as the panel sends it
        assert_eq!(p.input, "Мо");
        // Esc leaves the field without closing the panel
        assert!(p.key(0x1B, &mut cx));
        assert!(!p.typing() && p.input.is_empty());
        assert!(!p.escape(), "a second Esc closes the panel");
        // a right click does nothing
        p.click(FIELD, Button::Right, &mut cx);
        assert!(!p.typing());
    }

    #[test]
    fn a_note_makes_room_for_itself_under_the_forecast() {
        assert_eq!(WeatherPanel::height(""), HEAD + FORECAST + FOOT_H + PAD);
        assert_eq!(WeatherPanel::height("Город не найден"), HEAD + FORECAST + FOOT_H + PAD + 20.0);
    }
}
