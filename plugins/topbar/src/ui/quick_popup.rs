//! The quick settings panel (the network, volume and battery buttons of the bar), and the Wi-Fi page that opens inside it.
//!
//! The first page is the mockup's: a 3x3 grid of switches, the sound card (volume, and brightness on a laptop), the player and
//! the footer with the battery and the gear. A tile fills with the accent from its chip outwards when it goes on; the Wi-Fi
//! tile has a chevron that leads to the second page.
//!
//! The Wi-Fi page is not in the mockup. It is a page of the same panel, in the manner of the bar settings' pages: a back
//! button, a title with a switch, the connected network on its own card, the other networks as rows (an open network joins at
//! once, a saved one connects, a new one asks for its password right on the page), a way into Windows' network settings, and
//! a context menu on a right click (connect or disconnect, forget). The page slides in like `pgF` and back like `pgB`.
//!
//! The tiles stand in the order the user gave them: a tile that is pressed and dragged lifts, follows the pointer and lands
//! in the slot the others have opened for it, and Alt with an arrow moves the focused tile by the keys. The order itself is
//! `qs_order`'s.
//!
//! The panel owns the look and the input; what is on and what a click does belongs to a [`Host`].

use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

use super::anim::{self, CubicBezier, EASE, SNAP, SPRING, Transition};
use super::gfx::{Align, Canvas, Font, Gfx, Rect, Rgba};
use super::icons;
use super::panel::{Along, Button, Content, Cx, Dir, Entry, Frame, Id, Look, Origin, Place, Shadow};
use super::qs_order::{self, Order};
use winrust_common::style::{self, Side, pal};

mod draw;
mod order;
mod wifi;
use draw::*;

const W: f32 = 380.0;
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const TILE_H: f32 = 86.0;
const INNER: f32 = W - 2.0 * PAD;

// the ids of what can be hit
const MORE: i32 = 9;
const MUTE: i32 = 20;
const VOL: i32 = 21;
const BRIGHT: i32 = 22;
const DEVICE: i32 = 23;
const MEDIA: i32 = 24; // 24 previous, 25 play / pause, 26 next
const GEAR: i32 = 27;
/// Not an item: the key of the tweens that belong to a drag as a whole (the dimming of everything but the dragged tile).
const DRAG_FX: i32 = 60;
// The devices and networks come in any number, so each has a range of its own (a row's id is its place in the list): the outputs from
// DEV, the inputs from DEV + IN_AT, the networks from NET; 1000 each, clear of the fixed ids and of MENU.
const DEV: i32 = 2000;
const IN_AT: i32 = 500;
const LISTED: i32 = 500; // how many of a kind are told apart
const SOUND_MORE: i32 = 380;
const MIXER: i32 = 381;
const BACK: i32 = 40;
const SWITCH: i32 = 41;
const NETWORKS: i32 = 42;
const DISCONNECT: i32 = 43;
const DISMISS: i32 = 44;
const RESCAN: i32 = 45;
const NET: i32 = 1000; // 1000.. the networks in the order they are listed
const MENU: i32 = 90; // 90.. the items of the context menu

const INK: Rgba = Rgba::css(236, 238, 244, 1.0);
const DIM: Rgba = Rgba::css(163, 169, 184, 1.0);
const DIM2: Rgba = Rgba::css(138, 144, 162, 1.0);
/// Text on an accent fill (the design's `onA`): ink on the dark style, white on the light one.
const ON_ACCENT: Rgba = Rgba::pair(0x0b1220, 0xffffff);
const MUTED: Rgba = Rgba::css(255, 154, 154, 1.0);
const RED: Rgba = Rgba::css(255, 69, 58, 1.0);
const GREEN: Rgba = Rgba::css(48, 209, 88, 1.0);
const AMBER: Rgba = Rgba::css(255, 214, 10, 1.0);

/// The mockup's `cubic-bezier(.32,.72,0,1)`: the strip and the list of devices changing places.
const SHEET: CubicBezier = CubicBezier::new(0.32, 0.72, 0.0, 1.0);

/// `ease-out`, what the slider's `transition: width .12s ease-out` uses.
const EASE_OUT: CubicBezier = CubicBezier::new(0.0, 0.0, 0.58, 1.0);

const CHEVRON_RIGHT: &str = "M9 6l6 6-6 6";
const CHEVRON_LEFT: &str = "M15 5l-7 7 7 7";
const CHEVRON_DOWN: &str = "M6 9l6 6 6-6";
const CHECK: &str = "M5 12.5l4.5 4.5L19 7.5";
const REFRESH: &str = "M20 11a8 8 0 0 0-14.2-4.2L4 9M4 4v5h5M4 13a8 8 0 0 0 14.2 4.2L20 15M20 20v-5h-5";
const LOCK: &str = "M7 11V8a5 5 0 0 1 10 0v3M5 11h14v9H5z";
const GLOBE: &str = "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c2.5 2.6 3.7 5.6 3.7 9s-1.2 6.4-3.7 9c-2.5-2.6-3.7-5.6-3.7-9S9.5 5.6 12 3z";
const SUN: &str = "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M18.7 5.3l-1.4 1.4M6.7 17.3l-1.4 1.4";
const SPEAKER_0: &str = "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM16 9.5l5 5M21 9.5l-5 5";
const SPEAKER_1: &str = "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM15.5 9a4 4 0 0 1 0 6";
const SPEAKER_2: &str = "M4 9.5h3.5L12 6v12l-4.5-3.5H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11";
const PREVIOUS: &str = "M19 5L9 12l10 7zM5 5v14";
const PLAY: &str = "M7 4.5v15l12-7.5z";
const PAUSE: &str = "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z";
const NEXT: &str = "M5 5l10 7-10 7zM19 5v14";
const HEADPHONES: &str = "M4 14v-2a8 8 0 0 1 16 0v2M4 14h3v6H5a1 1 0 0 1-1-1zM20 14h-3v6h2a1 1 0 0 0 1-1z";
const MONITOR: &str = "M3 4h18v12H3zM8 20h8M12 16v4";
const MICROPHONE: &str = "M12 3a3 3 0 0 1 3 3v5a3 3 0 0 1-6 0V6a3 3 0 0 1 3-3zM5 11a7 7 0 0 0 14 0M12 18v3";

/// One tile's two icons (the off one is the same drawing but for Night light) and whether the on one is filled.
struct Icon {
    on: &'static str,
    off: &'static str,
    filled: bool,
}

const WIFI: &str = "M3 9.5a13 13 0 0 1 18 0M6 13a8.5 8.5 0 0 1 12 0M9 16.5a4 4 0 0 1 6 0M12 19.5h.01";
const BLUETOOTH: &str = "M7 7l10 10-5 4V3l5 4L7 17";
const AIRPLANE: &str = "M21 16v-2l-8-5V3.5a1.5 1.5 0 0 0-3 0V9l-8 5v2l8-2.5V19l-2 1.5V22l3.5-1 3.5 1v-1.5L13 19v-5.5z";
const ACCESS: &str = "M12 5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM5 8l7 1.5L19 8M12 9.5V15M9 21l3-6 3 6";
const SAVER: &str = "M13 2L5 13h6l-1 9 8-12h-6z";
const DARK: &str = "M12 3a9 9 0 1 0 9 9 7 7 0 0 1-9-9z";
const HOTSPOT: &str = "M12 13a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM8.5 16a5 5 0 0 1 0-8M15.5 8a5 5 0 0 1 0 8M5.5 18.5a9 9 0 0 1 0-13M18.5 5.5a9 9 0 0 1 0 13";
const MOON: &str = "M20.5 14.2A8.5 8.5 0 0 1 9.8 3.5a8.5 8.5 0 1 0 10.7 10.7zM16.5 3.2l.55 1.25 1.25.55-1.25.55-.55 1.25-.55-1.25L14.7 5l1.25-.55zM20 8.2l.4.9.9.4-.9.4-.4.9-.4-.9-.9-.4.9-.4z";
const PROJECT: &str = "M3 5h18v11H3zM8 20h8M12 16v4";

const ICONS: [Icon; 9] = [
    Icon { on: WIFI, off: WIFI, filled: false },
    Icon { on: BLUETOOTH, off: BLUETOOTH, filled: false },
    Icon { on: AIRPLANE, off: AIRPLANE, filled: false },
    Icon { on: ACCESS, off: ACCESS, filled: false },
    Icon { on: SAVER, off: SAVER, filled: false },
    Icon { on: DARK, off: DARK, filled: false },
    Icon { on: HOTSPOT, off: HOTSPOT, filled: false },
    Icon { on: MOON, off: SUN, filled: true },
    Icon { on: PROJECT, off: PROJECT, filled: false },
];

fn label(i: usize) -> &'static str {
    [
        "Wi\u{2011}Fi",
        t!("Bluetooth", "Bluetooth", ja: "Bluetooth", pt: "Bluetooth", zh: "蓝牙"),
        t!("Авиарежим", "Airplane mode", ja: "機内モード", pt: "Modo avião", zh: "飞行模式"),
        t!("Спец. возможности", "Accessibility", ja: "アクセシビリティ", pt: "Acessibilidade", zh: "辅助功能"),
        t!("Экономия энергии", "Energy saver", ja: "省エネ", pt: "Economia de energia", zh: "节能模式"),
        t!("Тёмный стиль", "Dark style", ja: "ダーク スタイル", pt: "Estilo escuro", zh: "深色样式"),
        t!("Точка доступа", "Mobile hotspot", ja: "モバイル ホットスポット", pt: "Hotspot móvel", zh: "移动热点"),
        t!("Ночной свет", "Night light", ja: "夜間モード", pt: "Luz noturna", zh: "夜间模式"),
        t!("Проецировать", "Project", ja: "表示", pt: "Projetar", zh: "投影"),
    ][i]
}

// ---------------------------------------------------------------------------------------------------------------------
// what the panel shows and asks for

/// A tile's second line and whether it is on.
pub struct Tile {
    pub status: String,
    pub on: bool,
    /// This machine has nothing for the tile to switch: it is not shown, and keeps its place in the order for the day it is.
    pub hidden: bool,
}

/// What plays now.
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

/// What a sound device is, for its icon.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Speakers,
    Headphones,
    Monitor,
    Microphone,
}

impl Kind {
    #[must_use]
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Speakers => SPEAKER_2,
            Self::Headphones => HEADPHONES,
            Self::Monitor => MONITOR,
            Self::Microphone => MICROPHONE,
        }
    }
}

/// A sound device of the machine.
#[derive(Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The line under the name: the adapter and how it is connected.
    pub sub: String,
    pub kind: Kind,
    /// Windows uses it now.
    pub current: bool,
}

/// The active playback and recording devices.
#[derive(Clone, Default, Debug)]
pub struct Audio {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
}

/// Everything the first page shows.
pub struct State {
    pub tiles: Vec<Tile>,
    /// Volume in percent and whether it is muted; `None` when there is no sound device.
    pub vol: Option<(i32, bool)>,
    /// Brightness in percent; `None` where the screen has no brightness to set (a desktop PC).
    pub bright: Option<i32>,
    pub media: Option<Media>,
    /// Charge in percent and whether the charger is plugged in; `None` without a battery.
    pub battery: Option<(i32, bool)>,
    pub audio: Rc<Audio>,
}

/// A network in the list.
pub struct Network {
    pub ssid: String,
    /// Signal, 0..100.
    pub quality: i32,
    pub secure: bool,
    /// Windows has a profile for it.
    pub saved: bool,
    pub connected: bool,
}

/// The link of the connected network.
pub struct Link {
    /// "Wi-Fi 6".
    pub phy: String,
    pub down: u32,
    pub up: u32,
    /// "WPA2-Personal".
    pub auth: String,
}

/// How a status line is tinted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Dim,
    Warn,
}

/// Everything the second page shows.
pub struct Wifi {
    /// The radio is on (or networks are visible).
    pub on: bool,
    pub nets: Vec<Network>,
    pub link: Option<Link>,
    /// A line under the title: a note about the last action, or the state of the connection.
    pub status: Option<(String, Tone)>,
    /// The network being joined now.
    pub joining: Option<String>,
    /// Windows says there is no way out through the connected network.
    pub offline: bool,
}

/// What a click on a network did.
pub enum Join {
    Started,
    /// A new secured network: the page asks for the password.
    NeedPassword,
    /// An enterprise network the panel cannot join: Windows' own page was opened.
    Settings,
}

/// The data and the actions behind the panel (the machine's, or a demo's for the renderer).
pub trait Host {
    /// Called every frame; reads what changes by itself (at most once a second).
    fn tick(&mut self, wifi_page: bool);
    fn state(&mut self) -> State;
    /// A click on tile `i`.
    fn tile(&mut self, i: usize, cx: &mut Cx);
    /// The tiles by place, as the user left them.
    fn order(&mut self) -> Order {
        qs_order::DEFAULT
    }
    /// The user put the tiles in a new order: remember it.
    fn reorder(&mut self, _order: &Order) {}
    fn volume(&mut self, percent: i32);
    fn mute(&mut self);
    /// Makes device `id` the one Windows plays through (`input` false) or records with.
    fn audio_set(&mut self, input: bool, id: &str);
    /// Brightness follows the knob; `done` once it is let go (the screen is set then).
    fn brightness(&mut self, percent: i32, done: bool);
    /// 0 previous, 1 play / pause, 2 next.
    fn media(&mut self, cmd: u8);
    /// A Windows settings page; the panel closes.
    fn settings(&mut self, uri: &'static str, cx: &mut Cx);
    /// Opens the per-application volume mixer in place of the quick settings.
    fn mixer(&mut self, _cx: &mut Cx) {}
    /// The Wi-Fi page is opened: look around.
    fn wifi_open(&mut self);
    /// The refresh button of the Wi-Fi page: look around again.
    fn wifi_scan(&mut self) {}
    fn wifi(&mut self) -> Wifi;
    fn wifi_power(&mut self, on: bool);
    fn wifi_pick(&mut self, ssid: &str) -> Join;
    fn wifi_join(&mut self, ssid: &str, password: &str);
    fn wifi_leave(&mut self);
    fn wifi_forget(&mut self, ssid: &str);
}

// ---------------------------------------------------------------------------------------------------------------------
// geometry

/// How far the panel's two states have got into each other: `grid` is the strip the tiles stand in (0 the 3x3 grid, 1 the row
/// of icons), `tiles` each tile on its own clock, `list` the sound card's list of devices (0 hidden, 1 shown). `at` is where
/// each tile stands in the grid, as a column and a row: whole numbers at rest, anything between while a tile glides to
/// another slot or is carried by the pointer.
#[derive(Clone, Copy)]
struct Sheet {
    grid: f32,
    tiles: [f32; 9],
    list: f32,
    at: [(f32, f32); 9],
}

/// Every tile in the slot the design gives it.
const HOME: [(f32, f32); 9] = [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (0.0, 1.0), (1.0, 1.0), (2.0, 1.0), (0.0, 2.0), (1.0, 2.0), (2.0, 2.0)];

impl Sheet {
    const CLOSED: Self = Self { grid: 0.0, tiles: [0.0; 9], list: 0.0, at: HOME };
    const OPEN: Self = Self { grid: 1.0, tiles: [1.0; 9], list: 1.0, at: HOME };
}

/// A tile's width, and how far it is from one tile of the grid to the next, across and down.
const TILE_W: f32 = (INNER - 2.0 * GAP) / 3.0;
const PITCH: (f32, f32) = (TILE_W + GAP, TILE_H + GAP);

/// The column and the row of slot `s`.
fn cell(s: usize) -> (f32, f32) {
    ((s % 3) as f32, (s / 3) as f32)
}

/// A tile that stands at column `col` and row `row` of the grid (not whole while it moves).
fn grid_rect((col, row): (f32, f32)) -> Rect {
    Rect::new(PAD + col * PITCH.0, PAD + row * PITCH.1, TILE_W, TILE_H)
}

/// The rectangles of the first page.
struct Geo {
    tiles: [Rect; 9],
    /// The corner radius and the top padding of each tile (they follow the sheet: 16 and 10 in the grid, 11 and 2 in the row).
    radius: [f32; 9],
    pad_top: [f32; 9],
    sound: Rect,
    /// The part of the list that shows (its box grows from nothing, `grid-template-rows: 0fr` to `1fr`).
    wrap: Rect,
    device: Rect,
    mute: Rect,
    vol: Rect,
    vol_num: Rect,
    bright_icon: Rect,
    bright: Rect,
    bright_num: Rect,
    media: Rect,
    buttons: [Rect; 3],
    foot: Rect,
    gear: Rect,
    height: f32,
}

/// `list_h` is the height of the list when it is all shown (`Lines::height`).
fn geo(sh: Sheet, has_bright: bool, device_w: f32, list_h: f32) -> Geo {
    let tiles = std::array::from_fn(|i| {
        // in the row a tile stands at its slot's number, which is what its column and row add up to
        let (grid, row) = (grid_rect(sh.at[i]), Rect::new(PAD + (sh.at[i].0 + 3.0 * sh.at[i].1) * 40.0, PAD, 36.0, 36.0));
        let t = sh.tiles[i];
        Rect::new(anim::lerp(grid.x, row.x, t), anim::lerp(grid.y, row.y, t), anim::lerp(grid.w, row.w, t), anim::lerp(grid.h, row.h, t))
    });
    let radius = std::array::from_fn(|i| anim::lerp(16.0, 11.0, sh.tiles[i]));
    let pad_top = std::array::from_fn(|i| anim::lerp(10.0, 2.0, sh.tiles[i]));
    // the strip is 274 high as a grid and 36 as a row; the card follows it, 8 below
    let y = PAD + anim::lerp(3.0 * TILE_H + 2.0 * GAP, 36.0, sh.grid) + GAP;
    // the card: padding 10 12 12 and 8 between; the list's box takes its height and cancels its 8 of margin while it is empty
    let shown = (list_h + GAP) * sh.list;
    let sound_y = y + 10.0 + shown;
    let h = 10.0 + shown + 26.0 + GAP + 32.0 + if has_bright { GAP + 32.0 } else { 0.0 } + 12.0;
    let sound = Rect::new(PAD, y, INNER, h);
    let (x0, x1) = (sound.x + 12.0, sound.x + sound.w - 12.0);
    let wrap = Rect::new(x0, y + 10.0, x1 - x0, list_h * sh.list);
    let device = Rect::new(x1 + 6.0 - device_w, sound_y - 1.0, device_w, 28.0);
    // a row is 32 high (the mute button); the 28 px track and the value are centred in it
    let row = |top: f32| {
        let track = Rect::new(x0 - 4.0 + 32.0 + 10.0, top + 2.0, (x1 - 40.0 - 10.0) - (x0 - 4.0 + 32.0 + 10.0), 28.0);
        (Rect::new(x0 - 4.0, top, 32.0, 32.0), track, Rect::new(x1 - 40.0, top, 40.0, 32.0))
    };
    let (mute, vol, vol_num) = row(sound_y + 26.0 + GAP);
    let (bright_icon, bright, bright_num) = row(sound_y + 26.0 + GAP + 32.0 + GAP);
    let media = Rect::new(PAD, y + h + GAP, INNER, 58.0);
    let buttons = std::array::from_fn(|i| Rect::new(media.x + media.w - 8.0 - 40.0 * (3 - i) as f32, media.cy() - 20.0, 40.0, 40.0));
    let foot = Rect::new(PAD, media.y + media.h + GAP, INNER, 40.0);
    let gear = Rect::new(foot.x + foot.w - 40.0, foot.y, 40.0, 40.0);
    Geo { tiles, radius, pad_top, sound, wrap, device, mute, vol, vol_num, bright_icon, bright, bright_num, media, buttons, foot, gear, height: foot.y + foot.h + PAD }
}

/// One line of the list in the sound card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    /// "Output" (true) or "Input".
    Title(bool),
    /// Device `n` of the outputs (true) or the inputs.
    Device(bool, usize),
    /// "Volume mixer".
    Mixer,
    /// "Sound settings".
    More,
}

impl Line {
    fn id(self) -> i32 {
        match self {
            Self::Title(_) => -1,
            Self::Device(out, n) => DEV + if out { 0 } else { IN_AT } + n as i32,
            Self::Mixer => MIXER,
            Self::More => SOUND_MORE,
        }
    }
}

/// The lines of the list from its top (`.audl`: 2 apart, a title 24, a device 40, the settings link 32 with 2 more above it,
/// 6 of padding and a hairline under it) and its height.
struct Lines {
    lines: Vec<(Line, f32, f32)>,
    /// The whole box, as `.audl` is.
    height: f32,
}

impl Lines {
    fn of(a: &Audio) -> Self {
        let (mut y, mut lines) = (0.0, Vec::new());
        let mut push = |l: Line, h: f32, y: &mut f32| {
            lines.push((l, *y, h));
            *y += h + 2.0;
        };
        for (out, list) in [(true, &a.outputs), (false, &a.inputs)] {
            if list.is_empty() {
                continue;
            }
            push(Line::Title(out), 24.0, &mut y);
            for n in 0..list.len() {
                push(Line::Device(out, n), 40.0, &mut y);
            }
        }
        y += 2.0;
        push(Line::Mixer, 32.0, &mut y);
        push(Line::More, 32.0, &mut y);
        Self { lines, height: y - 2.0 + 6.0 + 1.0 }
    }

    /// What the box of the list takes in the card: it starts 4 px above its wrapper (a margin of -4).
    fn shown(&self) -> f32 {
        self.height - 4.0
    }
}

/// The value (0..1) a pointer at `x` means on a 28 px track with a 24 px knob.
fn slider_value(track: Rect, x: f32) -> f32 {
    ((x - track.x - 14.0) / (track.w - 28.0)).clamp(0.0, 1.0)
}

/// The strip and the list changing places (`.qg`, `.audw`): when each part of it moves and how, as the mockup's CSS has it.
struct Slide {
    open: bool,
    grid: Transition,
    tiles: [Transition; 9],
    labels: [Transition; 9],
    list: Transition,
    fade: Transition,
    items: Transition,
    shift: Transition,
    /// The slot each tile stands in: they set off one after another by where they are, not by which they are.
    rank: [u32; 9],
}

impl Slide {
    fn new() -> Self {
        Self {
            open: false,
            grid: Transition::new(0.0),
            tiles: [Transition::new(0.0); 9],
            labels: [Transition::new(1.0); 9],
            list: Transition::new(0.0),
            fade: Transition::new(0.0),
            items: Transition::new(0.0),
            shift: Transition::new(0.0),
            rank: [0, 1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    /// Opens or closes the list; `snap` does it at once.
    fn set(&mut self, open: bool, now: u64, snap: bool) {
        self.open = open;
        let to = f32::from(open);
        let go = |t: &mut Transition, to: f32, dur: u32, delay: u32, ease: CubicBezier| {
            if snap {
                t.snap(to);
            } else {
                let (dur, delay) = anim::timing(style::anim(), dur, delay);
                t.set(to, now, dur, delay, ease);
            }
        };
        go(&mut self.grid, to, 500, 0, SHEET);
        for i in 0..9 {
            // `--dl`: the row's icons set off one after another from the left, the grid's tiles from the bottom right
            let dl = if open { 16 * self.rank[i] } else { 12 * (8 - self.rank[i]) };
            go(&mut self.tiles[i], to, 500, dl, SHEET);
            // the labels leave at once and come back last
            if open { go(&mut self.labels[i], 0.0, 120, 0, EASE) } else { go(&mut self.labels[i], 1.0, 280, dl + 200, EASE) }
        }
        if open {
            go(&mut self.list, 1.0, 500, 40, SHEET);
            go(&mut self.fade, 1.0, 300, 100, EASE);
        } else {
            go(&mut self.list, 0.0, 450, 0, SHEET);
            go(&mut self.fade, 0.0, 180, 0, EASE);
        }
        go(&mut self.items, to, 300, 0, EASE);
        go(&mut self.shift, to, 450, 0, SHEET);
    }

    fn sheet(&self, now: u64) -> Sheet {
        Sheet { grid: self.grid.value(now), tiles: std::array::from_fn(|i| self.tiles[i].value(now)), list: self.list.value(now), at: HOME }
    }

    fn running(&self, now: u64) -> bool {
        [&self.grid, &self.list, &self.fade, &self.items, &self.shift].iter().any(|t| t.running(now)) || self.tiles.iter().chain(&self.labels).any(|t| t.running(now))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Wifi,
}

thread_local! {
    static ON_WIFI: Cell<bool> = const { Cell::new(false) };
}

/// The panel in front shows its Wi-Fi page (a right click on the network icon asks).
#[must_use]
pub fn on_wifi_page() -> bool {
    ON_WIFI.get()
}

/// How long the refresh button of the Wi-Fi page spins after a press: a scan has reported its networks by then.
const SCAN_MS: u64 = 4000;

const MENU_W: f32 = 196.0;
const MENU_ROW: f32 = 34.0;

/// A tile the left button went down on and still holds.
#[derive(Clone, Copy, Debug)]
struct Held {
    tile: usize,
    /// Where the button went down and where the pointer is now.
    press: (f32, f32),
    at: (f32, f32),
    /// The slot it was picked up from and the one it would land in.
    from: usize,
    to: usize,
    /// The pointer has left the spot: the tile is off the grid and follows it.
    live: bool,
    /// The drag was called off (Esc, the pointer left the panel): the button is still down but means nothing any more.
    over: bool,
}

pub struct QuickPanel {
    host: Box<dyn Host>,
    side: Side,
    page: Page,
    /// The page that is sliding in: when it started (0 = not stamped yet) and from which side (+1 from the right).
    flip: Option<(u64, f32)>,
    bright: bool,
    st: State,
    wifi: Wifi,
    /// The network a password is typed for, and the password.
    pass: Option<(String, String)>,
    /// The network whose context menu is open.
    ctx: Option<String>,
    /// The refresh button was pressed: when the search began (0 = not stamped yet, the next frame does).
    scan: Option<u64>,
    device_w: f32,
    back_w: f32,
    bright_v: i32,
    size: (f32, f32),
    slide: Slide,
    /// The button of the Sound card was pressed: the list opens or closes at the next frame (which knows the time).
    toggle: bool,
    /// The time of the frame being drawn, for the geometry that moves.
    now: u64,
    /// The Wi-Fi page: how many of the other networks the wheel has scrolled past, and the most it can (set by `layout`).
    scroll: Cell<usize>,
    max_scroll: Cell<usize>,
    /// The tiles by place, as saved.
    order: Order,
    /// Which tiles this machine shows; when that changes the others close the gap.
    present: [bool; 9],
    /// The column and the row each tile is at or on its way to.
    pos: [(Transition, Transition); 9],
    held: Option<Held>,
    /// The tile that was moved last: it is drawn over the others while it glides into its slot.
    top: Option<usize>,
    /// The slot marked as the place the dragged tile will land in (it stays marked while the mark fades after the drop).
    ghost: usize,
}

impl QuickPanel {
    /// `wifi`: open on the Wi-Fi page.
    #[must_use]
    pub fn new(mut host: Box<dyn Host>, side: Side, wifi: bool) -> Self {
        let st = host.state();
        let order = host.order();
        if wifi {
            host.wifi_open();
        }
        let wf = host.wifi();
        ON_WIFI.set(wifi);
        let mut panel = Self {
            bright: st.bright.is_some(),
            bright_v: st.bright.unwrap_or(0),
            host,
            side,
            page: if wifi { Page::Wifi } else { Page::Main },
            flip: None,
            st,
            wifi: wf,
            pass: None,
            ctx: None,
            scan: None,
            device_w: 90.0,
            back_w: 70.0,
            size: (W, 0.0),
            slide: Slide::new(),
            toggle: false,
            now: 0,
            scroll: Cell::new(0),
            max_scroll: Cell::new(0),
            order,
            present: [true; 9],
            pos: [(Transition::new(0.0), Transition::new(0.0)); 9],
            held: None,
            top: None,
            ghost: 0,
        };
        panel.present = panel.shown();
        panel.arrange(true);
        panel.size.1 = panel.geo().height;
        panel
    }

    /// A drag already under way (the renderer shows it): tile `tile` picked up and carried `t` (0..1) of the way to slot `to`.
    #[must_use]
    pub fn dragging(mut self, tile: usize, to: usize, t: f32) -> Self {
        let Some(from) = qs_order::slot_of(&self.order, &self.present, tile) else { return self };
        let (a, b) = (grid_rect(cell(from)), grid_rect(cell(to.min(8))));
        if self.grab(tile as i32, a.cx(), a.cy()) {
            self.drag(tile as i32, anim::lerp(a.cx(), b.cx(), t), anim::lerp(a.cy(), b.cy(), t));
        }
        self
    }

    /// The password prompt for `ssid` already open (the renderer shows it).
    #[must_use]
    pub fn asking(mut self, ssid: &str) -> Self {
        self.pass = Some((ssid.to_string(), "hunter2".into()));
        self
    }

    /// The context menu of `ssid` already open.
    #[must_use]
    pub fn with_menu(mut self, ssid: &str) -> Self {
        self.ctx = Some(ssid.to_string());
        self
    }

    /// A search for networks already under way (the renderer shows it).
    #[must_use]
    pub fn searching(mut self) -> Self {
        self.scan = Some(0);
        self
    }

    /// The refresh button still spins: a press on it means nothing.
    fn scanning(&self) -> bool {
        self.scan.is_some_and(|t0| t0 == 0 || self.now.saturating_sub(t0) < SCAN_MS)
    }

    fn go(&mut self, to: Page) {
        let dir = if to == Page::Wifi { 1.0 } else { -1.0 };
        if to == Page::Wifi {
            self.host.wifi_open();
        }
        self.page = to;
        self.slide.set(false, self.now, true); // the Wi-Fi page has the panel at its first size
        self.flip = Some((0, dir));
        self.pass = None;
        self.ctx = None;
        self.scan = None;
        self.scroll.set(0);
        ON_WIFI.set(to == Page::Wifi);
    }

    /// The sheet as it is at the time of the frame being drawn (the Wi-Fi page keeps to the closed one).
    fn sheet(&self) -> Sheet {
        if self.page == Page::Wifi {
            return Sheet::CLOSED;
        }
        let mut sh = self.slide.sheet(self.now);
        sh.at = std::array::from_fn(|i| (self.pos[i].0.value(self.now), self.pos[i].1.value(self.now)));
        if let Some(h) = self.held.filter(|h| h.live) {
            sh.at[h.tile] = self.carried(&h);
        }
        sh
    }
}

impl Content for QuickPanel {
    fn id(&self) -> Id {
        Id::Qs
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
        (W, self.geo().height)
    }

    /// The box with the list shown and the strip in its row, the largest the first page takes: the glass under it is grabbed
    /// when the panel opens.
    fn max_size(&mut self, _g: &mut Gfx) -> Option<(f32, f32)> {
        let lines = self.lines();
        Some((W, geo(Sheet::OPEN, self.bright, self.device_w, lines.shown()).height.max(self.geo().height)))
    }

    /// The panel takes the height the strip and the list have got to: the list opens and closes here, at the time of the frame.
    fn resized(&mut self, g: &mut Gfx, now: u64) -> Option<(f32, f32)> {
        self.now = now;
        if std::mem::take(&mut self.toggle) && self.page == Page::Main {
            self.slide.set(!self.slide.open, now, false);
        }
        // the Sound card's button is as wide as the name of the output on it
        let name = self.current_output().map_or("\u{2014}", |d| d.name.as_str());
        let w = 8.0 + 14.0 + 7.0 + g.measure(name, Font::new(12.0, 500)).ceil() + 7.0 + 11.0 + 8.0;
        self.device_w = w.min(220.0);
        let new = (W, self.geo().height);
        (new != std::mem::replace(&mut self.size, new)).then_some(new)
    }

    fn pulse(&self) -> u32 {
        1000
    }

    fn animating(&self, now: u64) -> bool {
        self.pass.is_some() || self.flip.is_some() || self.scan.is_some() || self.wifi.joining.is_some() || self.toggle || self.slide.running(now) || self.pos.iter().any(|p| p.0.running(now) || p.1.running(now))
    }

    fn draw(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        self.now = f.now;
        self.host.tick(self.page == Page::Wifi);
        self.st = self.host.state();
        self.wifi = self.host.wifi();
        // the search for networks is stamped by its first frame and over after its time, or when the radio goes off
        self.scan = self.scan.map(|t0| if t0 == 0 { f.now } else { t0 }).filter(|_| self.wifi.on && self.scanning());
        // a tile came or went (a radio was plugged in): the others take their slots at once, there is nothing to glide from
        let present = self.shown();
        if present != std::mem::replace(&mut self.present, present) {
            self.cancel();
            self.arrange(true);
        }
        // a page that has just been chosen starts sliding now
        let (dur, _) = anim::timing(style::anim(), 300, 0);
        let (mut op, mut dx) = (1.0, 0.0);
        if let Some((t0, dir)) = self.flip {
            // the stamp of a flip that has just begun is the first frame's time
            let t0 = if t0 == 0 { f.now } else { t0 };
            if dur > 0 && f.now.saturating_sub(t0) < u64::from(dur) {
                self.flip = Some((t0, dir));
                op = SNAP.ease(f.now.saturating_sub(t0) as f32 / dur as f32);
                dx = anim::lerp(28.0 * dir, 0.0, op);
            } else {
                self.flip = None;
            }
        }
        c.faded(op, |c| {
            c.transformed(0.0, 0.0, 1.0, dx, 0.0, |c| match self.page {
                Page::Main => self.draw_main(c, f),
                Page::Wifi => self.draw_wifi(c, f),
            });
        });
    }

    fn hit(&self, x: f32, y: f32) -> Option<i32> {
        match self.page {
            Page::Main => {
                let g = self.geo();
                if let Some(i) = (0..9).find(|&i| self.present[i] && g.tiles[i].contains(x, y)) {
                    // the chevron of the Wi-Fi tile is only there while the tile is a tile
                    let more = Rect::new(g.tiles[0].x + g.tiles[0].w - 11.0 - 14.0 - 10.0, g.tiles[0].y + 10.0, 34.0, 32.0);
                    return Some(if i == 0 && self.sheet().tiles[0] < 0.5 && more.contains(x, y) { MORE } else { i as i32 });
                }
                // the devices (a line that is not yet, or no longer, in the box of the list is not there to be pointed at)
                if g.wrap.contains(x, y) {
                    let (ax, ay, aw) = (g.wrap.x - 6.0, g.wrap.y - 4.0, g.wrap.w + 12.0);
                    if let Some(&(l, ..)) = self.lines().lines.iter().find(|&&(l, ly, h)| l.id() >= 0 && Rect::new(ax, ay + ly, aw, h).contains(x, y)) {
                        return Some(l.id());
                    }
                }
                let slider = |r: Rect| Rect::new(r.x - 8.0, r.y - 6.0, r.w + 16.0, r.h + 12.0);
                let list = [
                    (g.device, DEVICE),
                    (g.mute, MUTE),
                    (slider(g.vol), VOL),
                    (g.buttons[0], MEDIA),
                    (g.buttons[1], MEDIA + 1),
                    (g.buttons[2], MEDIA + 2),
                    (g.gear, GEAR),
                ];
                if self.bright && slider(g.bright).contains(x, y) {
                    return Some(BRIGHT);
                }
                list.iter().find(|(r, _)| r.contains(x, y)).map(|&(_, id)| id)
            }
            Page::Wifi => {
                if let Some((mb, items)) = self.menu_rects() {
                    return Some(items.iter().position(|r| r.contains(x, y)).map_or(if mb.contains(x, y) { -1 } else { DISMISS }, |j| MENU + j as i32)).filter(|&id| id >= 0);
                }
                if self.back_rect().contains(x, y) {
                    return Some(BACK);
                }
                if self.wifi.on && Self::rescan_rect().contains(x, y) {
                    return Some(RESCAN);
                }
                if Rect::new(Self::switch_rect().x - 10.0, PAD + 36.0 + 4.0, 56.0, 34.0).contains(x, y) {
                    return Some(SWITCH);
                }
                if self.footer().contains(x, y) {
                    return Some(NETWORKS);
                }
                if self.pass.is_some() {
                    return None;
                }
                let (card, _, rows) = self.layout();
                if let Some((i, r)) = card.and_then(|r| self.wifi.nets.iter().position(|n| n.connected).map(|i| (i, r))).filter(|(_, r)| r.contains(x, y)) {
                    let pill = Rect::new(r.x + r.w - 12.0 - 100.0, r.cy() - 14.0, 100.0, 28.0);
                    return Some(if pill.contains(x, y) { DISCONNECT } else { NET + i as i32 });
                }
                rows.iter().find(|(_, r)| r.contains(x, y)).map(|(i, _)| NET + *i as i32)
            }
        }
    }

    fn click(&mut self, id: i32, b: Button, cx: &mut Cx) {
        if let Some(ssid) = self.ctx.take() {
            // a click while the context menu is open: an item acts, anywhere else only closes it
            if id >= MENU {
                match self.menu_items(&ssid).get((id - MENU) as usize).map(|m| m.1) {
                    Some(0) => self.pick(&ssid, cx),
                    Some(1) => self.host.wifi_leave(),
                    Some(2) => self.host.wifi_forget(&ssid),
                    Some(_) => self.host.settings("ms-settings:network-wifisettings", cx),
                    None => {}
                }
            }
            return;
        }
        if b == Button::Right {
            // the context menu of a network
            if (NET..NET + LISTED).contains(&id) {
                self.ctx = self.wifi.nets.get((id - NET) as usize).map(|n| n.ssid.clone());
            } else if id == DISCONNECT {
                self.ctx = self.wifi.nets.iter().find(|n| n.connected).map(|n| n.ssid.clone());
            }
            return;
        }
        if b != Button::Left {
            return;
        }
        match id {
            0..=8 => self.host.tile(id as usize, cx),
            MORE => self.go(Page::Wifi),
            MUTE => self.host.mute(),
            DEVICE => self.toggle = true,
            MIXER => self.host.mixer(cx),
            SOUND_MORE => self.host.settings("ms-settings:sound", cx),
            d if (DEV..DEV + 2 * IN_AT).contains(&d) => {
                let (input, n) = if d >= DEV + IN_AT { (true, (d - DEV - IN_AT) as usize) } else { (false, (d - DEV) as usize) };
                let audio = Rc::clone(&self.st.audio);
                if let Some(dev) = (if input { &audio.inputs } else { &audio.outputs }).get(n) {
                    self.host.audio_set(input, &dev.id);
                }
            }
            GEAR => self.host.settings("ms-settings:", cx),
            m if (MEDIA..MEDIA + 3).contains(&m) => {
                if self.st.media.is_some() {
                    self.host.media((m - MEDIA) as u8);
                }
            }
            BACK => self.go(Page::Main),
            SWITCH => self.host.wifi_power(!self.wifi.on),
            RESCAN => {
                if self.wifi.on && !self.scanning() {
                    self.host.wifi_scan();
                    self.scan = Some(0);
                }
            }
            NETWORKS => self.host.settings("ms-settings:network-wifi", cx),
            DISCONNECT => self.host.wifi_leave(),
            n if (NET..NET + LISTED).contains(&n) => {
                let Some(net) = self.wifi.nets.get((n - NET) as usize) else { return };
                if !net.connected {
                    let ssid = net.ssid.clone();
                    self.pick(&ssid, cx);
                }
            }
            _ => {}
        }
    }

    /// A tile is not clicked when the button goes down on it: it may be on its way to another slot.
    fn grab(&mut self, id: i32, x: f32, y: f32) -> bool {
        let Some(tile) = usize::try_from(id).ok().filter(|&i| i < 9 && self.page == Page::Main) else { return false };
        let Some(from) = qs_order::slot_of(&self.order, &self.present, tile) else { return false };
        self.held = Some(Held { tile, press: (x, y), at: (x, y), from, to: from, live: false, over: false });
        true
    }

    fn drag(&mut self, id: i32, x: f32, y: f32) {
        let g = self.geo();
        match id {
            0..=8 => self.carry(id as usize, x, y),
            VOL => self.host.volume((slider_value(g.vol, x) * 100.0).round() as i32),
            BRIGHT => {
                self.bright_v = ((slider_value(g.bright, x) * 100.0).round() as i32).max(1);
                self.host.brightness(self.bright_v, false);
            }
            _ => {}
        }
    }

    fn released(&mut self, id: i32, cx: &mut Cx) {
        if id == BRIGHT {
            self.host.brightness(self.bright_v, true);
        }
        self.drop_tile(cx);
    }

    /// Alt and an arrow move the focused tile one slot that way: what a drag does, for the keyboard.
    fn alt_arrow(&mut self, hover: Option<i32>, dir: Dir, _cx: &mut Cx) -> bool {
        let Some(tile) = hover.and_then(|id| usize::try_from(id).ok()).filter(|&i| i < 9 && self.page == Page::Main) else { return false };
        let Some(slot) = qs_order::slot_of(&self.order, &self.present, tile) else { return false };
        if self.held.is_some_and(|h| h.live) {
            return true; // the pointer has a tile: one hand at a time
        }
        let n = self.count();
        // in the row of icons there is no up and down
        let grid = !self.slide.open;
        let to = match dir {
            Dir::Left => slot.checked_sub(1),
            Dir::Right => Some(slot + 1).filter(|&s| s < n),
            Dir::Up if grid => slot.checked_sub(3),
            Dir::Down if grid => Some(slot + 3).filter(|&s| s < n),
            _ => None,
        };
        if let Some(to) = to {
            self.reorder(tile, to);
        }
        true
    }

    fn wheel(&mut self, _x: f32, _y: f32, up: bool) {
        if self.page == Page::Wifi {
            let at = self.scroll.get().min(self.max_scroll.get());
            let to = if up { at.saturating_sub(1) } else { (at + 1).min(self.max_scroll.get()) };
            if to != at {
                self.scroll.set(to);
                self.ctx = None;
            }
            return;
        }
        if self.page == Page::Main
            && let Some((v, _)) = self.st.vol
        {
            self.host.volume((v + if up { 2 } else { -2 }).clamp(0, 100));
        }
    }

    fn key(&mut self, vk: u32, _cx: &mut Cx) -> bool {
        const BACKSPACE: u32 = 0x08;
        const RETURN: u32 = 0x0D;
        const ESCAPE: u32 = 0x1B;
        if self.ctx.is_some() && vk == ESCAPE {
            self.ctx = None;
            return true;
        }
        // Esc with a tile in the hand puts it back; the panel stays
        if vk == ESCAPE && self.held.is_some_and(|h| h.live) {
            self.cancel();
            return true;
        }
        if self.pass.is_none() {
            return false;
        }
        match vk {
            ESCAPE => self.pass = None,
            RETURN => {
                if let Some((ssid, text)) = self.pass.take().filter(|(_, t)| !t.is_empty()) {
                    self.host.wifi_join(&ssid, &text);
                }
            }
            BACKSPACE => {
                if let Some((_, text)) = self.pass.as_mut() {
                    text.pop();
                }
            }
            _ => {}
        }
        true // the password field takes every key: Space and the arrows are not commands now
    }

    fn text(&mut self, c: char, _cx: &mut Cx) {
        // Backspace, Enter and Esc come through `key`; the editing characters of the shared text hook mean nothing to a password
        if !c.is_control()
            && let Some((_, text)) = self.pass.as_mut()
        {
            text.push(c);
        }
    }

    /// The tiles in their row have no labels: the tooltip says which is which (`title` in the mockup).
    fn tip(&self, id: i32) -> Option<(String, Rect)> {
        if id == RESCAN && self.page == Page::Wifi {
            return Some((t!("Искать сети заново", "Search for networks again", ja: "ネットワークを再検索", pt: "Procurar redes novamente", zh: "重新搜索网络").to_string(), Self::rescan_rect()));
        }
        let i = usize::try_from(id).ok().filter(|&i| i < 9 && self.page == Page::Main && self.sheet().tiles[i] > 0.9)?;
        Some((label(i).to_string(), self.geo().tiles[i]))
    }

    fn nav(&self, from: Option<i32>, dir: Dir) -> Option<i32> {
        let order: Vec<i32> = match self.page {
            Page::Main => {
                let devices = self.lines().lines.into_iter().map(|(l, ..)| l.id()).filter(|&id| id >= 0 && self.slide.open);
                // the tiles in the order they stand in, so the arrows go where the eye goes
                qs_order::visible(&self.order, &self.present).into_iter().map(|i| i as i32).chain([MORE, DEVICE]).chain(devices).chain([MIXER, MUTE, VOL]).chain(self.bright.then_some(BRIGHT)).chain([MEDIA, MEDIA + 1, MEDIA + 2, GEAR]).collect()
            }
            Page::Wifi => {
                let (card, _, rows) = self.layout();
                let mut v = vec![BACK];
                v.extend(self.wifi.on.then_some(RESCAN));
                v.push(SWITCH);
                if let (Some(_), Some(i)) = (card, self.wifi.nets.iter().position(|n| n.connected)) {
                    v.push(NET + i as i32);
                }
                v.extend(rows.iter().map(|(i, _)| NET + *i as i32));
                v.push(NETWORKS);
                v
            }
        };
        let at = from.and_then(|f| order.iter().position(|&o| o == f));
        let n = order.len();
        let i = match (at, dir) {
            (_, Dir::First) | (None, Dir::Down | Dir::Right) => 0,
            (_, Dir::Last) | (None, Dir::Up | Dir::Left) => n - 1,
            (Some(i), Dir::Up | Dir::Left) => i.saturating_sub(1),
            (Some(i), Dir::Down | Dir::Right) => (i + 1).min(n - 1),
        };
        order.get(i).copied()
    }
}

#[cfg(test)]
mod tests;
