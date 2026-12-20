//! topbar: a frame of a bar: the view and the live state gathered from the program, drawn and put on screen, and a repaint
//! only when something shown changed (split out of main.rs; shares its items through `super::*`).
use super::*;

/// Repaints only when something shown changed; `tick`: every 10th tick anyway as a safety net.
pub(crate) unsafe fn repaint_if_changed(hwnd: HWND, tick: bool) {
    let (last, quiet) = SIG.get();
    let s = view_sig();
    if s != last || (tick && quiet >= 10) {
        SIG.set((s, 0));
        let _ = hwnd;
        bars::invalidate_all();
    } else if tick {
        SIG.set((s, quiet + 1));
    }
}

/// The mode changed (the Dark style tile, or Windows itself): the bar and whatever is open are painted again in it.
pub(crate) unsafe fn theme_changed() {
    bars::invalidate_all();
    ui::panel::refresh();
    ui::notice_pop::changed(None);
    island::tick();
}

/// Hash of everything the bar paints from polled state.
unsafe fn view_sig() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    BTNS.with_borrow(|b| b.iter().for_each(|b| (b.pin, b.icon as usize, b.wins.iter().map(|&w| (w as usize, IsIconic(w))).collect::<Vec<_>>()).hash(&mut h)));
    // what each bar shows of them: a window moving to the other monitor moves its button
    bars::all().iter().for_each(|b| b.btns.borrow().iter().for_each(|x| (x.idx, x.wins.iter().map(|&w| w as usize).collect::<Vec<_>>()).hash(&mut h)));
    (GetForegroundWindow() as usize, BAT.get(), VOL.get(), WIFI.get(), INET.get(), WIRED.get(), EXPLORER_UP.load(Relaxed), clock_texts(), lang_name()).hash(&mut h);
    notify::with(|s| (s.badge(), s.dnd())).hash(&mut h);
    badges::sig(&mut h);
    {
        use i18n::style::{ATTENTION_DOT, DISCORD_COUNT, FIT_CONTENT, NET_WIDGET};
        (i18n::style::mark() as u8, ATTENTION_DOT.get(), DISCORD_COUNT.get(), NET_WIDGET.get(), FIT_CONTENT.get()).hash(&mut h);
    }
    TAPPS.with_borrow(|t| t.iter().for_each(|x| (x.hwnd as usize, x.uid, x.icon as usize, x.hidden, &x.tip).hash(&mut h)));
    // the widgets and the other monitors' tray: their switches, and the programs chosen for that tray
    {
        use i18n::style::{CPU_WIDGET, LOAD_GRAPH, RAM_WIDGET, TRAY_OTHER_MONITORS};
        let tray2 = TRAY_OTHER_MONITORS.get();
        (CPU_WIDGET.get(), RAM_WIDGET.get(), LOAD_GRAPH.get(), tray2, tray2.then(picks)).hash(&mut h);
    }
    h.finish()
}

/// `clock-offset.txt` (%ProgramData%\WinRust, no screen): hours from UTC to show instead of the system's time zone, -12..14
/// ("8", "UTC+8"); anything else is the system's time. `clock-24h.txt`: "1" HH:mm, "0" the locale's; absent: 24-hour with an
/// offset. Both are read at most once a second, so that they can be edited while the bar runs.
pub(crate) fn clock_offset_of(s: &str) -> Option<i32> {
    let s = s.trim();
    let s = s.strip_prefix("UTC").or_else(|| s.strip_prefix("GMT")).unwrap_or(s).trim();
    let n: i32 = s.strip_prefix('+').unwrap_or(s).parse().ok()?;
    (-12..=14).contains(&n).then_some(n)
}

fn clock_prefs() -> (Option<i32>, bool) {
    thread_local!(static AT: std::cell::Cell<(u64, (Option<i32>, bool))> = const { std::cell::Cell::new((u64::MAX, (None, false))) });
    let sec = ui::anim::now_ms() / 1000;
    AT.with(|c| {
        let (at, v) = c.get();
        if at == sec {
            return v;
        }
        let read = |name: &str| winrust_common::data_file(name).and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let off = clock_offset_of(&read("clock-offset.txt"));
        let h24 = match read("clock-24h.txt").trim().to_ascii_lowercase().as_str() {
            "" => off.is_some(),
            "0" | "false" | "no" | "off" => false,
            _ => true,
        };
        c.set((sec, (off, h24)));
        (off, h24)
    })
}

/// The time the bar and the island show: the system's, or UTC moved by `clock-offset.txt`.
pub(crate) unsafe fn display_now() -> SYSTEMTIME {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::SystemInformation::GetSystemTime;
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
    let mut t: SYSTEMTIME = zeroed();
    let Some(h) = clock_prefs().0 else {
        GetLocalTime(&mut t);
        return t;
    };
    GetSystemTime(&mut t);
    let (mut ft, mut out): (FILETIME, SYSTEMTIME) = (zeroed(), zeroed());
    if SystemTimeToFileTime(&t, &mut ft) == 0 {
        return t;
    }
    let ticks = ((u64::from(ft.dwHighDateTime) << 32 | u64::from(ft.dwLowDateTime)) as i64 + i64::from(h) * 3600 * 10_000_000) as u64;
    (ft.dwLowDateTime, ft.dwHighDateTime) = (ticks as u32, (ticks >> 32) as u32);
    if FileTimeToSystemTime(&ft, &mut out) == 0 { t } else { out }
}

pub(crate) unsafe fn clock_texts() -> (String, String) {
    let t = display_now();
    let (mut a, mut b) = ([0u16; 40], [0u16; 40]);
    let hhmm = wide("HH:mm");
    let fmt = if clock_prefs().1 { hhmm.as_ptr() } else { null() };
    let n = GetTimeFormatW(0x0400, 2, &t, fmt, a.as_mut_ptr(), 40).max(1) as usize - 1; // LOCALE_USER_DEFAULT, TIME_NOSECONDS
    let m = GetDateFormatW(0x0400, 1, &t, null(), b.as_mut_ptr(), 40).max(1) as usize - 1; // DATE_SHORTDATE
    (String::from_utf16_lossy(&a[..n]), String::from_utf16_lossy(&b[..m]))
}

/// What `bar` shows now, gathered from the program's state.
unsafe fn build_view(bar: &bars::BarCx) -> barui::View {
    let s = bar.scale.get();
    let fg = GetForegroundWindow();
    let apps = {
        let shown = bar.btns.borrow();
        BTNS.with_borrow(|btns| {
            shown
                .iter()
                .filter_map(|bb| btns.get(bb.idx).map(|b| (b, &bb.wins)))
                .map(|(b, wins)| {
                    let ic = match b.pin {
                        Some(p) => PINS.with_borrow(|pins| pins.get(p).map_or(null_mut(), |p| p.icon)),
                        None => b.icon,
                    };
                    let ic = if ic.is_null() { wins.first().map_or(ic, |&w| icon_of(w)) } else { ic }; // a pin whose icon failed to load (#91)
                    let active = wins.contains(&fg);
                    let flash = !active && FLASH.with_borrow(|f| wins.iter().any(|w| f.contains(w))); // lit until it is activated
                    barui::AppView { icon: wicon(ic), wins: wins.len(), active, flash, color: icon_color(ic), mark: badges::color(wins).map(ui::gfx::Rgba::hex), overlay: wicon(badges::overlay(wins)), count: badges::discord(wins) }
                })
                .collect()
        })
    };
    let full = bar.full();
    // a lighter bar shows the icons chosen for the other monitors, when the settings say so
    let tray2 = !full && i18n::style::TRAY_OTHER_MONITORS.get();
    let (tray, blink) = if full || tray2 {
        let idx = if full { bar_idx() } else { tray2_idx() };
        let tick = windows_sys::Win32::System::SystemInformation::GetTickCount();
        TAPPS.with_borrow(|t| (idx.iter().map(|&i| wicon(t[i].icon)).collect(), idx.iter().map(|&i| tray2 && blinks(t[i].changed, tick)).collect()))
    } else {
        (Vec::new(), Vec::new())
    };
    let (time, date) = clock_texts();
    let (bat, ac) = BAT.get();
    let (vol, muted) = VOL.get();
    let mon = bar.mon.get();
    barui::View {
        style: style(),
        side: i18n::style::side(),
        size: i18n::style::bar_size(),
        align_left: i18n::style::align_left(),
        fit: i18n::style::FIT_CONTENT.get(),
        start_left: i18n::style::start_left(),
        buttons: i18n::style::BAR_BUTTONS.map(|f| f.get()),
        icon: i18n::style::app_icon(),
        screen: (mon.w() as f32 / s, mon.h() as f32 / s),
        full,
        op: i18n::style::bar_opacity() as f32 / 100.0,
        apps,
        tray,
        battery: (bat >= 0).then_some((bat, ac)),
        effects: desks_slide::may_animate(),
        vol: (if vol < 0 { 50 } else { vol }, muted),
        net: match net() {
            Link::Wifi(q) => barui::Net::Wifi(q),
            Link::NoInternet(q) => barui::Net::NoInternet(q),
            Link::Cable => barui::Net::Cable,
            Link::Offline => barui::Net::Offline,
        },
        lang: lang_name(),
        time,
        date,
        unread: notify::with(|s| s.badge()).unwrap_or(0),
        dnd: notify::with(|s| s.dnd()),
        rec: if full { snip::rec_time() } else { None },
        alarm: if full { alarms_live::pill() } else { None },
        desk_on: desk_on_for(bar),
        // the load capsule is the main bar's alone
        mon: if bar.main { load::segs(i18n::style::CPU_WIDGET.get(), i18n::style::RAM_WIDGET.get(), i18n::style::NET_WIDGET.get()) } else { Vec::new() },
        mon_graph: i18n::style::LOAD_GRAPH.get(),
        tray2,
        chevron: full && !over_idx().is_empty(),
        blink,
        // the weather chip and the wireless devices' charge are the main bar's own, like the load capsule
        weather: if full { crate::weather::value().map(|(temp, code)| barui::WeatherView { temp, code, night: crate::weather::night() }) } else { None },
        wireless: if full { crate::wireless::devices().into_iter().take(3).collect() } else { Vec::new() },
    }
}

/// The pointer and the open panels, as `bar` shows them: a button is lit on the bar the open panel came from only.
unsafe fn build_live(bar: &bars::BarCx) -> barui::Live {
    // the centre is the calendar's: open, it has seen what arrived (and the pop-ups are gone); closed, it has been seen
    let cal = ui::panel::is_open(ui::panel::Id::Cal);
    if notify::with(|s| s.centre_open()) != cal {
        notify::with(|s| if cal { s.open_centre() } else { s.close_centre() });
        ui::notice_pop::changed(None);
    }
    let now = now_ms();
    let (pk, pt) = bar.press.get();
    let lit = bars::lit(bar);
    let open = |id| lit && ui::panel::is_open(id);
    barui::Live {
        now,
        hot: bar.hot.get(),
        press: if now.saturating_sub(pt) < 220 { pk } else { NONE },
        gear: open(ui::panel::Id::Bar),
        start: open(ui::panel::Id::Start),
        search: open(ui::panel::Id::Search),
        qs: open(ui::panel::Id::Qs),
        cal: lit && cal,
        alarm: open(ui::panel::Id::Alarms),
        lang: open(ui::panel::Id::Lang),
        tray: open(ui::panel::Id::Tray),
        task: open(ui::panel::Id::Task),
        jump: if open(ui::panel::Id::Jump) { JL_KEY.get() } else { None },
        hidden: (bar.fs.get() && !bar.fs_peek.get().out()) || (i18n::style::autohide() && bar.desk_hide.get()),
        drag: carried_button(bar),
    }
}

/// Draws one frame of a bar (and of its shadow) and puts it on screen; asks for the next one while anything moves.
/// Everything that wants the bar redrawn invalidates it, WM_PAINT lands here.
pub(crate) unsafe fn redraw(hwnd: HWND) {
    let Some(bar) = bars::of(hwnd) else { return };
    let live = build_live(&bar); // first: it tells the notifications whether their centre is open, and the badge follows
    let view = build_view(&bar);
    let Some(p) = bar.ui.borrow_mut().as_mut().map(|b| b.frame(&view, &live)) else { return };
    let shadow = bar.shadow;
    // what pulses by itself (a segment under high load, a blinking tray icon) is drawn ten times a second, not at every refresh,
    // and not at all while the bar is slid away. The bars of a charging battery are slower still: the timer is aimed at their
    // next step (and again from the frame it brings), so the bar is drawn once a step and never between
    let pulse = if p.gone {
        0
    } else if p.pulse {
        100
    } else if p.steps {
        (barui::CHARGE_STEP_MS - live.now % barui::CHARGE_STEP_MS) as u32 + 5
    } else {
        0
    };
    if bar.pulse.replace(pulse) != pulse {
        if pulse > 0 { SetTimer(hwnd, PULSE_TIMER, pulse, None); } else { KillTimer(hwnd, PULSE_TIMER); }
    }
    if p.gone {
        ShowWindow(hwnd, SW_HIDE); // not just moved away: a hidden bar cannot cover a game
        ShowWindow(shadow, SW_HIDE);
        pacing::set(hwnd as isize, false);
        return;
    }
    if let Some(b) = bar.ui.borrow().as_ref() {
        b.present(whwnd(hwnd), whwnd(shadow));
    }
    if IsWindowVisible(hwnd) == 0 {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    // the shadow of the floating styles stands right under the bar; the flat style has none
    // (backdrop-filter: blur(30px) saturate(1.4) of the mockup would be a third, "glass" window here, behind the bar)
    if p.shadow.is_some() {
        if IsWindowVisible(shadow) == 0 {
            ShowWindow(shadow, SW_SHOWNOACTIVATE);
        }
        SetWindowPos(shadow, hwnd, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    } else {
        ShowWindow(shadow, SW_HIDE);
    }
    pacing::set(hwnd as isize, p.busy || live.press != NONE);
}

/// The timer of a bar on which something pulses by itself (see `redraw`).
pub(crate) const PULSE_TIMER: usize = 14;

#[test]
fn the_clock_offset_is_whole_hours_from_utc_within_the_worlds_zones() {
    assert_eq!(["8", " UTC+8 ", "GMT-5", "+14", "-12"].map(clock_offset_of), [Some(8), Some(8), Some(-5), Some(14), Some(-12)]);
    assert_eq!(["", "15", "-13", "5.5", "Beijing"].map(clock_offset_of), [None; 5]);
}
