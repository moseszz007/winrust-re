//! The per-application volume mixer (`.mixer`): every program playing on the default output with its icon, name, volume
//! slider and mute button. The sessions come from [`crate::audio::sessions`]; dragging a slider sets that application's
//! volume through Core Audio (`ISimpleAudioVolume`), the speaker button mutes it. A list longer than six rows scrolls with
//! the wheel. Drawn as a dense panel of the quick settings family: 360 wide, radius 22, glass tint and soft shadow.

use std::collections::HashMap;
use std::rc::Rc;

use winrust_common::style::{Side, pal};

use super::anim::{EASE, SPRING};
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::panel::{Along, Button, Content, Cx, Entry, Frame, Id, Look, Origin, Place, Shadow};
use super::taskview::OwnedIcon;
use crate::audio::{self, AppSession};

const W: f32 = 360.0;
const PAD: f32 = 14.0;
/// Title and the name of the output above the rows.
const HEAD: f32 = 58.0;
const ROW_H: f32 = 54.0;
const MAX_ROWS: usize = 6;
const EMPTY_H: f32 = 104.0;
const PLATE: f32 = 28.0;
const ICON_GAP: f32 = 10.0;
const TRACK_H: f32 = 16.0;
const KNOB: f32 = 16.0;
const MUTE_W: f32 = 30.0;
const VALUE_W: f32 = 42.0;

const T1: Rgba = Rgba::css(236, 238, 244, 1.0);
const T2: Rgba = Rgba::css(163, 169, 184, 1.0);
const T3: Rgba = Rgba::css(138, 144, 162, 1.0);
const MUTED: Rgba = Rgba::css(255, 154, 154, 1.0);

const SLIDER: i32 = 0;
const MUTE: i32 = 1000;
const ROW: i32 = 2000;

const SPEAKER_MUTED: &str = "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM16 9.5l5 5M21 9.5l-5 5";
const SPEAKER_1: &str = "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM15.5 9a4 4 0 0 1 0 6";
const SPEAKER_2: &str = "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11";

/// Where the slider track of a row stands.
fn track(ry: f32) -> Rect {
    let x = PAD + PLATE + ICON_GAP;
    let right = W - PAD - MUTE_W - 6.0 - VALUE_W - 4.0;
    Rect::new(x, ry + 28.0, right - x, TRACK_H)
}

/// The mute button of a row.
fn mute_rect(ry: f32) -> Rect {
    Rect::new(W - PAD - MUTE_W, ry + 12.0, MUTE_W, MUTE_W)
}

/// `s` cut with an ellipsis when it does not fit in `w` DIPs.
fn fit_text<'a>(c: &mut Canvas<'_>, s: &'a str, font: Font, w: f32) -> std::borrow::Cow<'a, str> {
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

/// The value (0..1) a pointer at `x` means on a track with a 16 px knob.
fn slider_value(t: Rect, x: f32) -> f32 {
    ((x - t.x - KNOB / 2.0) / (t.w - KNOB)).clamp(0.0, 1.0)
}

/// A slim slider: a 16 px track, the fill and a 16 px knob that grows under the pointer.
fn slider(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: i32, t: Rect, v: f32, fill: Rgba) {
    let v = f.tween(id, 1, v, 110, EASE);
    let (hot, held) = (f.hover(id, 180, EASE), f32::from(f.press == Some(id)));
    let grow = f.tween(id, 2, 1.0 + 0.14 * hot + 0.08 * held, 220, SPRING);
    c.fill(t, TRACK_H / 2.0, Rgba::white(0.1));
    let fw = KNOB + (t.w - KNOB) * v;
    c.fill(Rect::new(t.x, t.y, fw, t.h), TRACK_H / 2.0, fill);
    let knob = Rect::new(t.x + (t.w - KNOB) * v, t.y, KNOB, KNOB);
    c.transformed(knob.cx(), knob.cy(), grow, 0.0, 0.0, |c| {
        c.shadow(knob, KNOB / 2.0, 1.0, 3.0, Rgba::css(0, 0, 0, 0.35));
        c.circle(knob.cx(), knob.cy(), KNOB / 2.0, Rgba::pure_white(1.0));
        c.ring(knob, KNOB / 2.0, 0.5, Rgba::css(0, 0, 0, 0.2));
    });
}

pub struct MixerPanel {
    side: Side,
    rows: Vec<AppSession>,
    /// Loaded process icons, by exe path; `None` when the shell has none (the letter plate is drawn instead).
    icons: HashMap<String, Option<Rc<OwnedIcon>>>,
    /// The name of the output the sessions are playing on.
    output: String,
    /// The first visible row.
    scroll: usize,
    /// Milliseconds since opening at the last re-read of the sessions.
    last: u64,
    size: (f32, f32),
}

impl MixerPanel {
    #[must_use]
    pub fn new(side: Side) -> Self {
        // read the sessions, the output's name and the programs' icons before the first frame
        let mut p = Self::with_rows(side, Vec::new());
        p.reload();
        p.size = (W, p.height());
        p
    }

    fn with_rows(side: Side, rows: Vec<AppSession>) -> Self {
        let mut p = Self { side, rows, icons: HashMap::new(), output: String::new(), scroll: 0, last: 0, size: (W, 0.0) };
        p.size = (W, p.height());
        p
    }

    /// Made-up sessions for `--render-panel mixer` (and the tests): three programs, one of them muted, with real icons
    /// when the shell has them.
    #[must_use]
    pub fn demo(muted: bool) -> Self {
        let row = |pid, exe: &str, name: &str, volume: f32, muted: bool| AppSession { pid, exe: exe.into(), name: name.into(), volume, muted };
        let rows = vec![
            row(101, r"C:\Windows\System32\notepad.exe", "Notepad", 0.72, false),
            row(102, r"C:\Windows\System32\mspaint.exe", "mspaint", 0.34, false),
            row(103, r"C:\Windows\System32\calc.exe", "Calculator", 0.55, muted),
        ];
        let mut p = Self::with_rows(Side::Bottom, rows);
        p.output = "Динамики (Realtek(R) Audio)".into();
        if muted {
            p.output = "Наушники (WH-1000XM5)".into();
        }
        p.load_icons();
        p
    }

    fn visible(&self) -> usize {
        self.rows.len().min(MAX_ROWS).max(1)
    }

    fn height(&self) -> f32 {
        if self.rows.is_empty() { HEAD + EMPTY_H } else { HEAD + self.visible() as f32 * ROW_H + 10.0 }
    }

    /// Reads the sessions again; called on opening and once a second while the panel stands open.
    fn reload(&mut self) {
        self.rows = audio::sessions();
        if self.output.is_empty() {
            self.output = audio::read().outputs.into_iter().find(|d| d.current).map(|d| d.name).unwrap_or_default();
        }
        self.clamp_scroll();
        self.load_icons();
    }

    fn clamp_scroll(&mut self) {
        let max = self.rows.len().saturating_sub(self.visible());
        self.scroll = self.scroll.min(max);
    }

    /// Loads the icon of every program that has none yet and forgets the icons of programs that have gone.
    fn load_icons(&mut self) {
        let rows = &self.rows;
        self.icons.retain(|exe, _| rows.iter().any(|r| &r.exe == exe));
        for r in &self.rows {
            if r.exe.is_empty() || self.icons.contains_key(&r.exe) {
                continue;
            }
            // SAFETY: the shell hands out an icon copy; `OwnedIcon` destroys it with the cache.
            let ic = unsafe { crate::icons::item_icon(&r.exe, 32) };
            let ic = if ic.is_null() { None } else { Some(Rc::new(OwnedIcon(windows::Win32::UI::WindowsAndMessaging::HICON(ic)))) };
            self.icons.insert(r.exe.clone(), ic);
        }
    }

    /// The session under a visible row number (0 = the top visible row).
    fn session_at(&self, row: usize) -> Option<&AppSession> {
        self.rows.get(self.scroll + row)
    }

    fn session_at_mut(&mut self, row: usize) -> Option<&mut AppSession> {
        let i = self.scroll + row;
        self.rows.get_mut(i)
    }

    fn subtitle(&self) -> String {
        if self.output.is_empty() {
            t!("Громкость приложений", "Application volume", ja: "アプリごとの音量", pt: "Volume por aplicativo", zh: "应用音量").to_string()
        } else {
            self.output.clone()
        }
    }
}

impl Content for MixerPanel {
    fn id(&self) -> Id {
        Id::Mixer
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

    /// The panel follows the number of rows: a program closed or started while the mixer is open.
    fn resized(&mut self, _g: &mut Gfx, _now: u64) -> Option<(f32, f32)> {
        let new = (W, self.height());
        (new != std::mem::replace(&mut self.size, new)).then_some(new)
    }

    fn pulse(&self) -> u32 {
        1000
    }

    fn tick(&mut self, age: u64, _cx: &mut Cx) {
        if age.saturating_sub(self.last) >= 1000 {
            self.last = age;
            self.reload();
        }
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let fill = accent.accent_fill();
        // the title and the output below it
        c.text(t!("Микшер громкости", "Volume mixer", ja: "音量ミキサー", pt: "Mixer de volume", zh: "音量合成器"), Rect::new(PAD, 13.0, W - 2.0 * PAD, 20.0), Font::new(15.0, 600), T1, Align::Start);
        let subtitle = self.subtitle();
        let sub = fit_text(c, &subtitle, Font::new(11.5, 400), W - 2.0 * PAD);
        c.text(&sub, Rect::new(PAD, 34.0, W - 2.0 * PAD, 15.0), Font::new(11.5, 400), T3, Align::Start);
        c.fill(Rect::new(PAD, HEAD - 3.0, W - 2.0 * PAD, 1.0), 0.0, Rgba::white(0.08));

        if self.rows.is_empty() {
            // nothing is playing: a quiet speaker and two lines that say what will appear here
            let cy = HEAD + 30.0;
            c.circle(W / 2.0, cy, 22.0, Rgba::white(0.07));
            c.icon(SPEAKER_1, (W / 2.0, cy), 22.0, 2.0, T3, 0.0);
            c.text(t!("Нет активных приложений", "No active applications", ja: "アクティブなアプリはありません", pt: "Nenhum aplicativo ativo", zh: "没有活动的应用"), Rect::new(PAD, cy + 32.0, W - 2.0 * PAD, 18.0), Font::new(13.0, 500), T2, Align::Center);
            c.text(t!("Запустите музыку или видео — они появятся здесь", "Play music or a video and it will show up here", ja: "音楽や動画を再生するとここに表示されます", pt: "Reproduza música ou vídeo e ele aparecerá aqui", zh: "播放音乐或视频后，它们会显示在这里"), Rect::new(PAD, cy + 53.0, W - 2.0 * PAD, 15.0), Font::new(11.5, 400), T3, Align::Center);
            return;
        }

        let visible = self.visible();
        let rows_h = visible as f32 * ROW_H;
        c.clipped(Rect::new(0.0, HEAD, W, rows_h), |c| {
            for row in 0..visible {
                let i = self.scroll + row;
                let Some(s) = self.rows.get(i) else { break };
                let ry = HEAD + row as f32 * ROW_H;
                let row_id = ROW + row as i32;
                let hot = f.hover(row_id, 160, EASE);
                if hot > 0.01 {
                    c.fill(Rect::new(PAD - 4.0, ry + 3.0, W - 2.0 * (PAD - 4.0), ROW_H - 6.0), 12.0, Rgba::white(0.045 * hot));
                }
                // the program's icon on a soft plate, or the first letter when the shell has no icon
                let plate = Rect::new(PAD, ry + 13.0, PLATE, PLATE);
                c.fill(plate, 8.0, Rgba::white(0.08));
                match self.icons.get(&s.exe).and_then(|i| i.as_ref()) {
                    Some(icon) => c.hicon(icon.0, Rect::new(plate.x + 3.0, plate.y + 3.0, PLATE - 6.0, PLATE - 6.0), 1.0),
                    None => {
                        let letter: String = s.name.chars().next().map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
                        c.text(&letter, plate, Font::new(13.0, 600), accent.accent_text(), Align::Center);
                    }
                }
                // name, mute button and the percentage
                let slider_x = PAD + PLATE + ICON_GAP;
                let text_w = W - PAD - MUTE_W - 6.0 - VALUE_W - 4.0 - slider_x;
                c.text_fit(&s.name, Rect::new(slider_x, ry + 7.0, text_w, 17.0), Font::new(13.0, 500), if s.muted { T2 } else { T1 }, Align::Start);
                let vol = s.volume.clamp(0.0, 1.0);
                let label = if s.muted { t!("Выкл.", "Muted", ja: "ミュート", pt: "Mudo", zh: "静音").to_string() } else { format!("{}%", (vol * 100.0).round() as i32) };
                c.text(&label, Rect::new(W - PAD - MUTE_W - 6.0 - VALUE_W, ry + 7.0, VALUE_W, 17.0), Font::new(12.0, 600).tabular(), if s.muted { MUTED } else { T2 }, Align::End);
                // the mute button
                let mb = mute_rect(ry);
                let mid = MUTE + row as i32;
                let mhot = f.hover(mid, 160, EASE);
                let muted_t = f.tween(mid, 1, f32::from(s.muted), 200, EASE);
                c.fill(mb, 9.0, Rgba::white(0.07 * mhot + 0.05 * muted_t));
                let glyph = if s.muted || vol < 0.005 {
                    SPEAKER_MUTED
                } else if vol < 0.5 {
                    SPEAKER_1
                } else {
                    SPEAKER_2
                };
                c.icon(glyph, (mb.cx(), mb.cy()), 17.0, 2.0, T1.mix(MUTED, muted_t), 0.0);
                // the volume slider
                let t = track(ry);
                let sid = SLIDER + row as i32;
                slider(c, f, sid, t, vol, if s.muted { Rgba::white(0.3) } else { fill });
            }
        });

        // the scrollbar when there are more programs than fit
        if self.rows.len() > visible {
            let track_r = Rect::new(W - 5.0, HEAD + 7.0, 3.0, rows_h - 14.0);
            c.fill(track_r, 1.5, Rgba::white(0.06));
            let thumb_h = (track_r.h * visible as f32 / self.rows.len() as f32).max(18.0);
            let max = self.rows.len() - visible;
            let y = track_r.y + (track_r.h - thumb_h) * (self.scroll as f32 / max as f32);
            c.fill(Rect::new(track_r.x, y, 3.0, thumb_h), 1.5, Rgba::white(0.28));
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        if self.rows.is_empty() || y < HEAD || x < 0.0 || x > W {
            return None;
        }
        let row = ((y - HEAD) / ROW_H) as usize;
        if row >= self.visible() || self.scroll + row >= self.rows.len() {
            return None;
        }
        let ry = HEAD + row as f32 * ROW_H;
        if mute_rect(ry).inset(3.0).contains(x, y) {
            return Some(MUTE + row as i32);
        }
        let t = track(ry);
        if Rect::new(t.x - 6.0, t.y - 8.0, t.w + 12.0, t.h + 16.0).contains(x, y) {
            return Some(SLIDER + row as i32);
        }
        Some(ROW + row as i32)
    }

    fn click(&mut self, id: i32, b: Button, _cx: &mut Cx) {
        if b != Button::Left {
            return;
        }
        if (MUTE..MUTE + MAX_ROWS as i32).contains(&id) {
            let row = (id - MUTE) as usize;
            if let Some(s) = self.session_at_mut(row) {
                s.muted = !s.muted;
                audio::set_app_mute(s.pid, s.muted);
            }
        }
    }

    fn drag(&mut self, id: i32, x: f32, _y: f32) {
        if !(SLIDER..SLIDER + MAX_ROWS as i32).contains(&id) {
            return;
        }
        let row = (id - SLIDER) as usize;
        let v = slider_value(track(HEAD), x);
        if let Some(s) = self.session_at_mut(row) {
            s.volume = v;
            // moving a muted program's slider keeps it muted; unmuting is the speaker button's job
            audio::set_app_volume(s.pid, v);
        }
    }

    fn wheel(&mut self, _x: f32, _y: f32, up: bool) {
        let visible = self.visible();
        let max = self.rows.len().saturating_sub(visible);
        if max == 0 {
            return;
        }
        let to = if up { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(max) };
        self.scroll = to;
    }

    fn tip(&self, id: i32) -> Option<(String, Rect)> {
        if (MUTE..MUTE + MAX_ROWS as i32).contains(&id) {
            let row = (id - MUTE) as usize;
            let ry = HEAD + row as f32 * ROW_H;
            let text = match self.session_at(row) {
                Some(s) if s.muted => t!("Включить звук", "Unmute", ja: "ミュート解除", pt: "Ativar som", zh: "取消静音"),
                _ => t!("Выключить звук", "Mute", ja: "ミュート", pt: "Silenciar", zh: "静音"),
            };
            return Some((text.to_string(), mute_rect(ry)));
        }
        None
    }

    fn animating(&self, now: u64) -> bool {
        let _ = now;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<AppSession> {
        (0..8)
            .map(|i| AppSession { pid: 100 + i, exe: format!(r"C:\apps\app{i}.exe"), name: format!("App {i}"), volume: i as f32 / 10.0, muted: i == 1 })
            .collect()
    }

    #[test]
    fn a_slider_maps_the_pointer_between_the_centres_of_its_knob() {
        let t = Rect::new(52.0, 100.0, 200.0, 16.0);
        assert_eq!(slider_value(t, 52.0), 0.0);
        assert_eq!(slider_value(t, 52.0 + 8.0), 0.0);
        assert_eq!(slider_value(t, 52.0 + 200.0 - 8.0), 1.0);
        assert!((slider_value(t, 52.0 + 8.0 + 92.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_mixer_opens_from_the_right_edge_and_follows_its_rows() {
        let p = MixerPanel::with_rows(Side::Bottom, Vec::new());
        assert_eq!(p.id(), Id::Mixer);
        assert_eq!(p.place().along, Along::ScreenEnd);
        assert_eq!(p.rows.len(), 0);
        assert_eq!(p.size, (W, HEAD + EMPTY_H));
        let p = MixerPanel::with_rows(Side::Bottom, rows());
        assert_eq!(p.size, (W, HEAD + MAX_ROWS as f32 * ROW_H + 10.0));
        assert_eq!(p.hit(10.0, 10.0), None, "the header has no row");
        assert_eq!(p.hit(100.0, HEAD - 1.0), None);
        // the first row: its slider, its mute button and the rest of the row
        let t = track(HEAD);
        let first = p.hit(t.cx(), t.cy());
        assert!(matches!(first, Some(id) if id >= SLIDER && id < MUTE));
        let mb = mute_rect(HEAD);
        assert_eq!(p.hit(mb.cx(), mb.cy()), Some(MUTE));
        assert_eq!(p.hit(4.0, HEAD + 4.0), Some(ROW));
        // below the six visible rows nothing is hit
        assert_eq!(p.hit(100.0, HEAD + MAX_ROWS as f32 * ROW_H + 2.0), None);
    }

    #[test]
    fn a_slider_and_a_mute_button_act_on_their_own_row_and_the_wheel_scrolls() {
        let mut p = MixerPanel::with_rows(Side::Bottom, rows());
        let mut cx = Cx::default();
        p.click(MUTE, Button::Left, &mut cx);
        assert!(p.rows[0].muted);
        p.click(MUTE, Button::Left, &mut cx);
        assert!(!p.rows[0].muted);
        p.click(MUTE + 1, Button::Right, &mut cx);
        assert!(p.rows[1].muted, "only the left button toggles");
        let t = track(HEAD);
        p.drag(SLIDER + 1, t.x + KNOB / 2.0 + (t.w - KNOB) * 0.25, 0.0);
        assert!((p.rows[1].volume - 0.25).abs() < 1e-6);
        assert!((p.rows[2].volume - 0.2).abs() < 1e-6, "the other rows keep their volumes");
        // wheel: three rows are out of sight
        assert_eq!(p.scroll, 0);
        p.wheel(0.0, 0.0, false);
        assert_eq!(p.scroll, 1);
        p.wheel(0.0, 0.0, false);
        assert_eq!(p.scroll, 2);
        p.wheel(0.0, 0.0, false);
        assert_eq!(p.scroll, 2, "it stops at the last page");
        p.wheel(0.0, 0.0, true);
        assert_eq!(p.scroll, 1);
        // after scrolling, the first hit row is session 1 and its tooltip says it is muted
        let tip = p.tip(MUTE).expect("a tooltip for the mute button");
        assert_eq!(tip.0, t!("Включить звук", "Unmute", ja: "ミュート解除", pt: "Ativar som", zh: "取消静音"));
    }
}
