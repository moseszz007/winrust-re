//! Battery levels of wireless devices (mouse, keyboard, headset, gamepad) from BatteryHub's history
//! (`crate::wireless`). A dense panel of the quick settings family, 360 wide: a glyph plate, the device name, a level bar
//! coloured by charge and the percentage; the footer says when BatteryHub last wrote the history. Up to six devices fit,
//! more scroll with the wheel. The panel refreshes itself every two seconds while open.

use winrust_common::style::{Side, pal};

use super::anim::EASE;
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Content, Cx, Entry, Frame, Id, Look, Origin, Place, Shadow};
use crate::wireless::{self, Dev, Kind};

const W: f32 = 360.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 58.0;
const ROW_H: f32 = 60.0;
const MAX_ROWS: usize = 6;
const EMPTY_H: f32 = 132.0;
const FOOT_H: f32 = 26.0;

const T1: Rgba = Rgba::css(236, 238, 244, 1.0);
const T2: Rgba = Rgba::css(163, 169, 184, 1.0);
const T3: Rgba = Rgba::css(138, 144, 162, 1.0);
const LOW: Rgba = Rgba::pair(0xffb340, 0xc97800);
const CRIT: Rgba = Rgba::pair(0xff8a80, 0xc62828);
const CHARGE: Rgba = Rgba::pair(0x30d158, 0x1f9d46);

const MOUSE: &str = "M12 3a6 6 0 0 0-6 6v6a6 6 0 0 0 12 0V9a6 6 0 0 0-6-6zM12 3v6";
const KEYBOARD: &str = "M3 6.5h18a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1zM6 10h.01M9.5 10h.01M13 10h.01M16.5 10h.01M7.5 13.5h9";
const HEADSET: &str = "M4 14v-2a8 8 0 0 1 16 0v2M4 14h3v6H5a1 1 0 0 1-1-1zM20 14h-3v6h2a1 1 0 0 0 1-1z";
const GAMEPAD: &str = "M7 8.5h10a4 4 0 0 1 3.9 4.9l-.8 3.4a2 2 0 0 1-3.6.8L15 15.5H9l-1.5 2.1a2 2 0 0 1-3.6-.8l-.8-3.4A4 4 0 0 1 7 8.5zM8 11v3M6.5 12.5h3M15.5 12h.01M17.5 13.5h.01";
const BLUETOOTH: &str = "M7 7l10 10-5 4V3l5 4L7 17";

/// The stroke glyph of a device: a gamepad goes by its name, the rest by their kind.
pub(crate) fn glyph(d: &Dev) -> &'static str {
    if d.gamepad() {
        return GAMEPAD;
    }
    match d.kind {
        Kind::Headset => HEADSET,
        Kind::Mouse => MOUSE,
        Kind::Keyboard => KEYBOARD,
        Kind::Other => BLUETOOTH,
    }
}

fn kind_label(kind: Kind) -> String {
    match kind {
        Kind::Headset => t!("Наушники", "Headset", ja: "ヘッドセット", pt: "Fones", zh: "耳机").to_string(),
        Kind::Mouse => t!("Мышь", "Mouse", ja: "マウス", pt: "Mouse", zh: "鼠标").to_string(),
        Kind::Keyboard => t!("Клавиатура", "Keyboard", ja: "キーボード", pt: "Teclado", zh: "键盘").to_string(),
        Kind::Other => t!("Устройство", "Device", ja: "デバイス", pt: "Dispositivo", zh: "设备").to_string(),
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

/// "Updated just now / N min ago / N h ago".
fn updated(age: u64) -> String {
    if age < 45 {
        t!("Обновлено только что", "Updated just now", ja: "たった今更新されました", pt: "Atualizado agora mesmo", zh: "刚刚更新").to_string()
    } else if age < 3600 {
        let m = (age / 60).max(1);
        tf!("Обновлено {} мин назад", "Updated {} min ago", ja: "{} 分前に更新", pt: "Atualizado há {} min", zh: "{} 分钟前更新", m)
    } else {
        let h = age / 3600;
        tf!("Обновлено {} ч назад", "Updated {} h ago", ja: "{} 時間前に更新", pt: "Atualizado há {} h", zh: "{} 小时前更新", h)
    }
}

pub struct WirelessPanel {
    side: Side,
    rows: Vec<Dev>,
    scroll: usize,
    /// Seconds since BatteryHub last wrote its history.
    age: u64,
    /// Milliseconds since opening at the last re-read.
    last: u64,
    size: (f32, f32),
}

impl WirelessPanel {
    #[must_use]
    pub fn new(side: Side) -> Self {
        wireless::ensure_running();
        let rows = wireless::devices();
        let age = wireless::age_secs();
        let mut p = Self { side, rows, scroll: 0, age, last: 0, size: (W, 0.0) };
        p.size = (W, p.height());
        p
    }

    /// Made-up devices for `--render-panel wireless` and the tests.
    #[must_use]
    pub fn demo() -> Self {
        let dev = |name: &str, kind, pct, charging| Dev { name: name.into(), kind, pct, charging };
        let rows = vec![
            dev("Xbox Wireless Controller", Kind::Other, 30, false),
            dev("Logitech MX Keys", Kind::Keyboard, 62, false),
            dev("Logitech MX Master 3S", Kind::Mouse, 78, false),
            dev("Sony WH-1000XM5", Kind::Headset, 45, true),
        ];
        let mut p = Self { side: Side::Bottom, rows, scroll: 0, age: 42, last: 0, size: (W, 0.0) };
        p.size = (W, p.height());
        p
    }

    fn visible(&self) -> usize {
        self.rows.len().min(MAX_ROWS).max(1)
    }

    fn height(&self) -> f32 {
        if self.rows.is_empty() { HEAD + EMPTY_H } else { HEAD + self.visible() as f32 * ROW_H + FOOT_H }
    }

    fn clamp_scroll(&mut self) {
        let max = self.rows.len().saturating_sub(self.visible());
        self.scroll = self.scroll.min(max);
    }

    fn reload(&mut self) {
        wireless::ensure_running();
        self.rows = wireless::devices();
        self.age = wireless::age_secs();
        self.clamp_scroll();
    }
}

impl Content for WirelessPanel {
    fn id(&self) -> Id {
        Id::Wireless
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
        self.size = (W, self.height());
        self.size
    }

    fn resized(&mut self, _g: &mut Gfx, _now: u64) -> Option<(f32, f32)> {
        let new = (W, self.height());
        (new != std::mem::replace(&mut self.size, new)).then_some(new)
    }

    fn pulse(&self) -> u32 {
        2000
    }

    fn tick(&mut self, age: u64, _cx: &mut Cx) {
        if age.saturating_sub(self.last) >= 2000 {
            self.last = age;
            self.reload();
        }
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let accent_fill = accent.accent_fill();
        c.text(t!("Беспроводные устройства", "Wireless devices", ja: "ワイヤレス デバイス", pt: "Dispositivos sem fio", zh: "无线设备"), Rect::new(PAD, 13.0, W - 2.0 * PAD, 20.0), Font::new(15.0, 600), T1, Align::Start);
        let count = self.rows.len();
        let sub = if count == 0 {
            t!("Заряд мышей, клавиатур и наушников", "Battery of mice, keyboards and headsets", ja: "マウス、キーボード、ヘッドセットのバッテリー", pt: "Bateria de mouses, teclados e fones", zh: "鼠标、键盘和耳机的电量").to_string()
        } else {
            tf!("Устройств: {}", "Devices: {}", ja: "デバイス: {}", pt: "Dispositivos: {}", zh: "设备：{}", count)
        };
        let sub = fits(c, &sub, Font::new(11.5, 400), W - 2.0 * PAD);
        c.text(&sub, Rect::new(PAD, 34.0, W - 2.0 * PAD, 15.0), Font::new(11.5, 400), T3, Align::Start);
        c.fill(Rect::new(PAD, HEAD - 3.0, W - 2.0 * PAD, 1.0), 0.0, Rgba::white(0.08));

        if self.rows.is_empty() {
            // nothing to show: BatteryHub is missing or no device has reported for three hours
            let cy = HEAD + 34.0;
            c.circle(W / 2.0, cy, 23.0, Rgba::white(0.07));
            c.icon(BLUETOOTH, (W / 2.0, cy), 23.0, 2.0, T3, 0.0);
            c.text(t!("Нет данных об устройствах", "No device data", ja: "デバイスのデータがありません", pt: "Sem dados de dispositivos", zh: "没有设备数据"), Rect::new(PAD, cy + 34.0, W - 2.0 * PAD, 18.0), Font::new(13.0, 500), T2, Align::Center);
            c.text(t!("Нужна программа BatteryHub", "BatteryHub is required", ja: "BatteryHub が必要です", pt: "O BatteryHub é necessário", zh: "需要 BatteryHub"), Rect::new(PAD, cy + 56.0, W - 2.0 * PAD, 15.0), Font::new(11.5, 500), T3, Align::Center);
            c.text(t!("Она передаёт заряд подключённых мышей, клавиатур и наушников", "It reports the charge of connected mice, keyboards and headsets", ja: "接続されたマウス、キーボード、ヘッドセットの充電量を通知します", pt: "Ele informa a carga de mouses, teclados e fones conectados", zh: "它会上报已连接鼠标、键盘和耳机的电量"), Rect::new(PAD, cy + 74.0, W - 2.0 * PAD, 15.0), Font::new(11.0, 400), T3, Align::Center);
            return;
        }

        let visible = self.visible();
        let rows_h = visible as f32 * ROW_H;
        c.clipped(Rect::new(0.0, HEAD, W, rows_h), |c| {
            for row in 0..visible {
                let Some(d) = self.rows.get(self.scroll + row) else { break };
                let ry = HEAD + row as f32 * ROW_H;
                let id = row as i32;
                let hot = f.hover(id, 160, EASE);
                if hot > 0.01 {
                    c.fill(Rect::new(PAD - 4.0, ry + 4.0, W - 2.0 * (PAD - 4.0), ROW_H - 8.0), 12.0, Rgba::white(0.045 * hot));
                }
                let pct = d.pct.clamp(0, 100);
                let level = if pct <= 10 { CRIT } else if pct <= 20 { LOW } else { accent_fill };
                let plate = Rect::new(PAD, ry + 15.0, 30.0, 30.0);
                c.fill(plate, 9.0, Rgba::white(0.08));
                c.icon(glyph(d), (plate.cx(), plate.cy()), 18.0, 2.0, if d.charging { CHARGE } else { T1 }, 0.0);
                let text_x = PAD + 42.0;
                let right = 66.0;
                let name_w = W - 2.0 * PAD - 42.0 - right;
                c.text_fit(&d.name, Rect::new(text_x, ry + 10.0, name_w, 18.0), Font::new(13.0, 500), T1, Align::Start);
                // the charge bar
                let track = Rect::new(text_x, ry + 35.0, name_w, 6.0);
                c.fill(track, 3.0, Rgba::white(0.09));
                let w = (track.w * pct as f32 / 100.0).max(6.0);
                c.fill(Rect::new(track.x, track.y, w, track.h), 3.0, level);
                // the percentage, and under it whether it is charging or what the device is
                let ink = if d.charging { CHARGE } else { level };
                let num = format!("{pct}%");
                c.text(&num, Rect::new(W - PAD - right, ry + 9.0, right, 22.0), Font::new(16.0, 600).tabular(), ink, Align::End);
                let small = if d.charging {
                    t!("Зарядка", "Charging", ja: "充電中", pt: "Carregando", zh: "充电中").to_string()
                } else if d.gamepad() {
                    t!("Геймпад", "Gamepad", ja: "ゲームパッド", pt: "Controle", zh: "游戏手柄").to_string()
                } else {
                    kind_label(d.kind)
                };
                c.text_fit(&small, Rect::new(W - PAD - 100.0, ry + 34.0, 100.0, 14.0), Font::new(10.5, 500), if d.charging { CHARGE } else { T3 }, Align::End);
            }
        });

        if self.rows.len() > visible {
            let track_r = Rect::new(W - 5.0, HEAD + 7.0, 3.0, rows_h - 14.0);
            c.fill(track_r, 1.5, Rgba::white(0.06));
            let thumb_h = (track_r.h * visible as f32 / self.rows.len() as f32).max(18.0);
            let max = self.rows.len() - visible;
            let y = track_r.y + (track_r.h - thumb_h) * (self.scroll as f32 / max as f32);
            c.fill(Rect::new(track_r.x, y, 3.0, thumb_h), 1.5, Rgba::white(0.28));
        }

        // when BatteryHub last wrote the history
        let foot_y = HEAD + rows_h + 6.0;
        c.fill(Rect::new(PAD, foot_y - 2.0, W - 2.0 * PAD, 1.0), 0.0, Rgba::white(0.06));
        let label = updated(self.age);
        c.text(&label, Rect::new(PAD, foot_y + 3.0, W - 2.0 * PAD, 14.0), Font::new(10.5, 400), T3, Align::Start);
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        if self.rows.is_empty() || y < HEAD || x < 0.0 || x > W {
            return None;
        }
        let row = ((y - HEAD) / ROW_H) as usize;
        (row < self.visible() && self.scroll + row < self.rows.len()).then_some(row as i32)
    }

    fn wheel(&mut self, _x: f32, _y: f32, up: bool) {
        let visible = self.visible();
        let max = self.rows.len().saturating_sub(visible);
        if max == 0 {
            return;
        }
        self.scroll = if up { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(max) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_lists_demo_devices_and_scrolls_when_they_do_not_fit() {
        let p = WirelessPanel::demo();
        assert_eq!(p.id(), Id::Wireless);
        assert_eq!(p.rows.len(), 4);
        assert_eq!(p.size, (W, HEAD + 4.0 * ROW_H + FOOT_H));
        assert_eq!(p.hit(100.0, HEAD + 10.0), Some(0));
        assert_eq!(p.hit(100.0, HEAD + ROW_H + 10.0), Some(1));
        assert_eq!(p.hit(100.0, 10.0), None);
        assert_eq!(p.hit(100.0, HEAD + 4.0 * ROW_H + 5.0), None, "the footer is not a row");
    }

    #[test]
    fn the_update_line_counts_minutes_and_hours() {
        assert_eq!(updated(10), t!("Обновлено только что", "Updated just now", ja: "たった今更新されました", pt: "Atualizado agora mesmo", zh: "刚刚更新"));
        assert!(updated(125).contains('2'));
        assert!(updated(7200).contains('2'));
    }

    #[test]
    fn a_gamepad_is_drawn_as_a_controller() {
        let d = Dev { name: "Xbox Wireless Controller".into(), kind: Kind::Other, pct: 30, charging: false };
        assert_eq!(glyph(&d), GAMEPAD);
        let d = Dev { name: "MX Keys".into(), kind: Kind::Keyboard, pct: 60, charging: false };
        assert_eq!(glyph(&d), KEYBOARD);
    }
}
