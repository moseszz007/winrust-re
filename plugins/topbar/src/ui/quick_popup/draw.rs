//! Drawing the first page: the tiles, the sound card with its list of devices, the player and the footer, and the small
//! pieces both pages draw with (a slider, the battery, the signal).
use super::*;

/// A slider of the mockup: a 28 px track, the fill (at least a full circle) and a 24 px knob that grows under the pointer.
fn slider(c: &mut Canvas<'_>, f: &mut Frame<'_>, id: i32, track: Rect, v: f32, fill: Rgba) {
    let v = f.tween(id, 1, v, 120, EASE_OUT);
    let (hot, held) = (f.hover(id, 250, SPRING), f32::from(f.press == Some(id)));
    let grow = f.tween(id, 2, 1.0 + 0.08 * hot - 0.14 * held, 250, SPRING);
    c.fill(track, 14.0, Rgba::white(0.1));
    c.fill(Rect::new(track.x, track.y, 28.0 + (track.w - 28.0) * v, track.h), 14.0, fill);
    let knob = Rect::new(track.x + 2.0 + (track.w - 28.0) * v, track.y + 2.0, 24.0, 24.0);
    c.transformed(knob.cx(), knob.cy(), grow, 0.0, 0.0, |c| {
        c.shadow(knob, 12.0, 1.0, 3.0, Rgba::css(0, 0, 0, 0.35));
        c.circle(knob.cx(), knob.cy(), 12.0, Rgba::pure_white(1.0));
        c.ring(knob, 12.0, 0.5, Rgba::css(0, 0, 0, 0.2));
    });
}

/// The battery of the footer: `r` is the 24x13 box of its drawing (a 26x14 grid), the charge fills the inside.
fn battery(c: &mut Canvas<'_>, r: Rect, pct: i32, ink: Rgba) {
    let k = r.w / 26.0;
    c.ring(Rect::new(r.x, r.y, 22.5 * k, 13.5 * k), 4.25 * k, 1.5 * k, ink);
    let charge = (17.0 * pct.clamp(0, 100) as f32 / 100.0).max(1.5);
    c.fill(Rect::new(r.x + 3.0 * k, r.y + 3.0 * k, charge * k, 8.0 * k), 1.8 * k, ink);
    c.line(r.x + 24.0 * k, r.y + 5.0 * k, r.x + 24.0 * k, r.y + 9.0 * k, 1.8 * k, ink);
}

/// The Wi-Fi glyph of a network: as many arcs as its signal lights, the rest dim; while it is being joined they sweep up.
pub(super) fn signal(c: &mut Canvas<'_>, at: (f32, f32), q: i32, ink: Rgba, offline: bool, now: u64, busy: bool) {
    let lit = if busy { (now / 230 % 4) as i32 } else if q >= 67 { 3 } else if q >= 34 { 2 } else { 1 };
    let dim = ink.fade(0.3);
    for (i, d) in [icons::WIFI_ARC_1, icons::WIFI_ARC_2, icons::WIFI_ARC_3].into_iter().enumerate() {
        c.icon(d, at, 20.0, 2.0, if (i as i32) < lit { ink } else { dim }, 0.0);
    }
    c.icon(icons::WIFI_DOT, at, 20.0, 2.4, if lit > 0 { ink } else { dim }, 0.0);
    if offline {
        c.icon(icons::WIFI_WARN, at, 20.0, 2.0, AMBER, 0.0);
    }
}

impl QuickPanel {
    pub(super) fn lines(&self) -> Lines {
        Lines::of(&self.st.audio)
    }

    pub(super) fn geo(&self) -> Geo {
        geo(self.sheet(), self.bright, self.device_w, self.lines().shown())
    }

    /// The output Windows plays through now: the name on the Sound card's button.
    pub(super) fn current_output(&self) -> Option<&Device> {
        let a = &self.st.audio;
        a.outputs.iter().find(|d| d.current).or(a.outputs.first())
    }

    pub(super) fn draw_main(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>) {
        let accent = Rgba::colorref(pal().accent);
        let g = self.geo();
        let sheet = self.sheet();

        // A drag has to be seen at once: everything but the carried tile steps back (half as bright), and the slot the tile
        // would land in is marked, so the eye has the tile and its place and nothing else.
        let carried = self.held.filter(|h| h.live).map(|h| h.tile);
        let dim = f.tween(DRAG_FX, 1, f32::from(carried.is_some()), 120, EASE);
        let rest = 1.0 - 0.5 * dim;
        if dim > 0.01 {
            let slot = grid_rect(cell(self.ghost));
            c.fill(slot, 16.0, accent.alpha(0.12 * dim));
            c.ring(slot, 16.0, 1.5, accent.alpha(0.7 * dim));
        }
        // the tile that was moved last is drawn last: it passes over the others, carried and on its way into the slot
        let last = self.top.filter(|&i| i < 9);
        for i in (0..9).filter(|&i| Some(i) != last).chain(last) {
            let r = &g.tiles[i];
            let Some(tile) = self.st.tiles.get(i).filter(|t| !t.hidden) else { continue };
            let id = i as i32;
            let lift = f.tween(id, 8, f32::from(carried == Some(i)), 200, SPRING);
            let on = f32::from(tile.on);
            let t = sheet.tiles[i];
            let compact = self.slide.open && self.page == Page::Main;
            let (fg_t, chip_t, op_t) = (f.tween(id, 1, on, 300, EASE), f.tween(id, 2, on, 350, EASE), f.tween(id, 3, on, 350, EASE));
            let (reveal, turn) = (f.tween(id, 4, on, 350, SPRING), f.tween(id, 5, on, 300, SPRING));
            let icon_t = f.tween(id, 6, on, 300, EASE);
            let hot = f.hover(id, 250, EASE);
            // a tile gives under the finger until it is picked up; then it is lifted instead
            let press = f.tween(id, 7, f32::from(f.press == Some(id) && carried != Some(i)), 250, SPRING);
            let fg = INK.mix(ON_ACCENT, fg_t);
            let radius = g.radius[i];
            c.faded(anim::lerp(rest, 1.0, lift), |c| c.transformed(r.cx(), r.cy(), (1.0 - 0.05 * press) * (1.0 + 0.06 * lift), 0.0, 0.0, |c| {
                if lift > 0.01 {
                    // lifted: a shadow under it, and a body of the panel's own colour so the tiles it passes over do not
                    // show through its glass
                    c.shadow(*r, radius, 10.0, 28.0, Rgba::css(0, 0, 0, 0.5 * lift));
                    c.fill(*r, radius, Rgba::pair(0x23_2733, 0xee_f0f5).alpha(0.94 * lift));
                }
                c.fill(*r, radius, Rgba::white(0.07 + 0.025 * hot));
                // `.fill`: a circle of the accent that grows from the chip, `clip-path` .35s spring, opacity .4 to 1; in the row
                // it is `circle(30px at 18px 18px)`, enough to fill the whole 36 px square
                let origin = (r.x + anim::lerp(27.0, 18.0, t), r.y + anim::lerp(26.0, 18.0, t));
                c.fill_disc_in(*r, radius, origin, anim::lerp(140.0, 30.0, t) * reveal, brighter(accent.accent_fill(), 1.0 + 0.12 * hot).alpha(0.4 + 0.6 * op_t));
                // the chip: in the grid at the left, in the row the icon alone in the middle (its plate goes at once)
                let chip = (if compact { r.cx() } else { r.x + 11.0 + 16.0 }, r.y + g.pad_top[i] + 16.0);
                if !compact {
                    let on_chip = if style::light() { Rgba::pure_white(0.2) } else { Rgba::css(11, 18, 32, 0.14) }; // the chip of a tile that is on
                    c.circle(chip.0, chip.1, 16.0, Rgba::white(0.09).mix(on_chip, chip_t));
                }
                // two icons on the chip: the off one turns away and shrinks, the on one turns in
                let ic = &ICONS[i];
                c.faded(1.0 - icon_t, |c| c.icon(ic.off, chip, 17.0 * (1.0 - 0.7 * turn), 2.0, fg, 90.0 * turn));
                c.faded(icon_t, |c| {
                    let size = 17.0 * (0.3 + 0.7 * turn);
                    if ic.filled {
                        c.glyph(ic.on, chip, size, fg);
                    }
                    c.icon(ic.on, chip, size, if ic.filled { 1.2 } else { 2.0 }, fg, -90.0 * (1.0 - turn));
                });
                // the label and the chevron come back last and leave first
                let shown = self.slide.labels[i].value(self.now);
                if shown > 0.01 {
                    c.faded(shown, |c| {
                        c.transformed(0.0, 0.0, 1.0, 0.0, 6.0 * (1.0 - shown), |c| {
                            if i == 0 {
                                let h = f.hover(MORE, 160, EASE);
                                let at = (r.x + r.w - 11.0 - 7.0, chip.1);
                                c.circle(at.0, at.1, 12.0, Rgba::css(11, 18, 32, 0.12).mix(Rgba::white(0.12), 1.0 - fg_t).fade(h));
                                c.icon(CHEVRON_RIGHT, at, 14.0, 2.4, fg, 0.0);
                            }
                            let text_w = (INNER - 2.0 * GAP) / 3.0 - 22.0;
                            let (lf, sf) = (Font::new(13.0, 600), Font::new(12.0, 400));
                            let name = fit(c, label(i), lf, text_w);
                            c.text(&name, Rect::new(r.x + 11.0, r.y + r.h - 10.0 - 31.0, text_w, 15.6), lf, fg, Align::Start);
                            let status = fit(c, &tile.status, sf, text_w);
                            c.text(&status, Rect::new(r.x + 11.0, r.y + r.h - 10.0 - 14.4, text_w, 14.4), sf, fg.fade(0.82), Align::Start);
                        });
                    });
                }
            }));
        }
        c.faded(rest, |c| self.draw_cards(c, f, &g, accent));
    }

    /// What stands under the tiles: the sound card, the player and the footer.
    fn draw_cards(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, g: &Geo, accent: Rgba) {
        // the sound card
        c.fill(g.sound, 16.0, Rgba::white(0.07));
        let list = self.lines();
        self.draw_list(c, f, g, &list, accent);
        let title_y = g.device.cy() - 13.0;
        c.text(t!("Звук", "Sound", ja: "サウンド", pt: "Som", zh: "声音"), Rect::new(g.sound.x + 12.0, title_y, 120.0, 26.0), Font::new(13.0, 600), INK, Align::Start);
        // the button: the icon of the output in use, its name, a chevron that turns over when the list is shown
        let open_t = f.tween(DEVICE, 1, f32::from(self.slide.open), 250, EASE);
        let hot = f.hover(DEVICE, 250, EASE);
        c.fill(g.device, 8.0, Rgba::white((0.1 * hot).max(0.1 * open_t)));
        let (icon, name) = self.current_output().map_or((Kind::Speakers.icon(), "\u{2014}"), |d| (d.kind.icon(), d.name.as_str()));
        let font = Font::new(12.0, 500);
        let name = fit(c, name, font, g.device.w - 8.0 - 14.0 - 7.0 - 7.0 - 11.0 - 8.0);
        c.icon(icon, (g.device.x + 8.0 + 7.0, g.device.cy()), 14.0, 2.0, accent.accent_text(), 0.0);
        c.text(&name, Rect::new(g.device.x + 8.0 + 14.0 + 7.0, g.device.y, g.device.w, g.device.h), font, INK, Align::Start);
        let turn = f.tween(DEVICE, 3, f32::from(self.slide.open), 250, SPRING);
        c.icon(CHEVRON_DOWN, (g.device.x + g.device.w - 8.0 - 5.5, g.device.cy()), 11.0, 2.6, DIM, 180.0 * (1.0 - turn));

        let (vol, muted) = self.st.vol.unwrap_or((0, false));
        let mute_t = f.tween(MUTE, 1, f32::from(muted), 300, EASE);
        let shown = if muted { 0 } else { vol };
        let hot = f.hover(MUTE, 300, EASE);
        c.fill(g.mute, 8.0, Rgba::white(0.08 * hot));
        let icon = if shown == 0 { SPEAKER_0 } else if shown < 40 { SPEAKER_1 } else { SPEAKER_2 };
        c.icon(icon, (g.mute.cx(), g.mute.cy()), 19.0, 2.0, INK.mix(MUTED, mute_t), 0.0);
        let fill = accent.accent_fill().mix(Rgba::white(0.18), mute_t);
        slider(c, f, VOL, g.vol, shown as f32 / 100.0, fill);
        let num = if muted { t!("Выкл.", "Muted", ja: "ミュート", pt: "Mudo", zh: "静音").to_string() } else { format!("{vol}%") };
        c.text(&num, g.vol_num, Font::new(13.0, 600).tabular(), DIM.mix(MUTED, mute_t), Align::End);
        if let Some(b) = self.st.bright {
            c.icon(SUN, (g.bright_icon.cx(), g.bright_icon.cy()), 19.0, 2.0, INK, 0.0);
            slider(c, f, BRIGHT, g.bright, b as f32 / 100.0, accent);
            c.text(&format!("{b}%"), g.bright_num, Font::new(13.0, 600).tabular(), DIM, Align::End);
        }

        // the player
        c.fill(g.media, 16.0, Rgba::white(0.07));
        let text_w = g.buttons[0].x - g.media.x - 16.0 - 8.0;
        match &self.st.media {
            Some(m) => {
                let title = if m.title.is_empty() { t!("Без названия", "Untitled", ja: "タイトルなし", pt: "Sem título", zh: "无标题") } else { m.title.as_str() };
                let (tf, af) = (Font::new(13.0, 600), Font::new(12.0, 400));
                let title = fit(c, title, tf, text_w);
                let artist = fit(c, &m.artist, af, text_w);
                let two = !m.artist.is_empty();
                let top = g.media.cy() - if two { 16.0 } else { 8.0 };
                c.text(&title, Rect::new(g.media.x + 16.0, top, text_w, 16.0), tf, INK, Align::Start);
                if two {
                    c.text(&artist, Rect::new(g.media.x + 16.0, top + 17.0, text_w, 15.0), af, DIM, Align::Start);
                }
            }
            None => c.text(t!("Ничего не воспроизводится", "Nothing playing", ja: "再生中のメディアはありません", pt: "Nada em reprodução", zh: "没有正在播放的内容"), Rect::new(g.media.x + 16.0, g.media.y, text_w, g.media.h), Font::new(13.0, 600), DIM, Align::Start),
        }
        let playing = self.st.media.as_ref().is_some_and(|m| m.playing);
        for (j, (r, d)) in g.buttons.iter().zip([PREVIOUS, if playing { PAUSE } else { PLAY }, NEXT]).enumerate() {
            let live = self.st.media.is_some();
            let hot = if live { f.hover(MEDIA + j as i32, 250, EASE) } else { 0.0 };
            c.fill(Rect::new(r.x, r.y, r.w, r.h), 20.0, Rgba::white(0.1 * hot));
            let ink = if live { INK } else { DIM };
            c.glyph(d, (r.cx(), r.cy()), 17.0, ink);
            c.icon(d, (r.cx(), r.cy()), 17.0, 2.0, ink, 0.0);
        }

        // the footer: the battery, the gear
        if let Some((pct, ac)) = self.st.battery {
            let ink = if ac { GREEN } else if pct <= 15 { RED } else { DIM };
            battery(c, Rect::new(g.foot.x + 6.0, g.foot.cy() - 6.5, 24.0, 13.0), pct, ink);
            c.text(&format!("{pct}%"), Rect::new(g.foot.x + 6.0 + 24.0 + 8.0, g.foot.y, 60.0, g.foot.h), Font::new(13.0, 400), ink, Align::Start);
        }
        let hot = f.hover(GEAR, 250, EASE);
        c.circle(g.gear.cx(), g.gear.cy(), 20.0, Rgba::white(0.07 + 0.03 * hot));
        c.icon(icons::GEAR, (g.gear.cx(), g.gear.cy()), 17.0, 2.0, INK, 0.0);
    }

    /// The list of devices in the sound card (`.audw`): its box opens like a drawer, the lines fade in and sink into place.
    fn draw_list(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, g: &Geo, list: &Lines, accent: Rgba) {
        let fade = self.slide.fade.value(self.now);
        if g.wrap.h < 0.5 || fade < 0.01 {
            return;
        }
        let (items, shift) = (self.slide.items.value(self.now), self.slide.shift.value(self.now));
        // `.audl`: 6 px wider on each side and 4 px higher than its box, which clips it
        let (ax, ay, aw) = (g.wrap.x - 6.0, g.wrap.y - 4.0, g.wrap.w + 12.0);
        let (out, inp) = (&self.st.audio.outputs, &self.st.audio.inputs);
        c.faded(fade, |c| {
            c.clipped(g.wrap, |c| {
                for &(line, y, h) in &list.lines {
                    let r = Rect::new(ax, ay + y, aw, h);
                    if let Line::Title(is_out) = line {
                        let word = if is_out { t!("Вывод", "Output", ja: "出力", pt: "Saída", zh: "输出") } else { t!("Ввод", "Input", ja: "入力", pt: "Entrada", zh: "输入") };
                        c.text(word, Rect::new(r.x + 8.0, r.y + 6.0, r.w - 16.0, 14.0), Font::new(11.5, 500), DIM2, Align::Start);
                        continue;
                    }
                    let id = line.id();
                    c.faded(items, |c| {
                        c.transformed(0.0, 0.0, 1.0, 0.0, -6.0 * (1.0 - shift), |c| {
                            let hot = f.hover(id, 140, EASE);
                            match line {
                                Line::Device(is_out, n) => {
                                    let Some(d) = (if is_out { out } else { inp }).get(n) else { return };
                                    c.fill(r, 10.0, Rgba::white(0.07 * hot));
                                    let on = f.tween(id, 1, f32::from(d.current), 250, EASE);
                                    let plate = Rect::new(r.x + 6.0, r.y + 6.0, 28.0, 28.0);
                                    c.fill(plate, 8.0, Rgba::white(0.08).mix(accent.accent_fill(), on));
                                    c.icon(d.kind.icon(), (plate.cx(), plate.cy()), 15.0, 2.0, DIM.mix(ON_ACCENT, on), 0.0);
                                    let w = r.w - 6.0 - 28.0 - 10.0 - 10.0 - 14.0 - 6.0;
                                    let (nf, sf) = (Font::new(13.0, 500), Font::new(11.5, 400));
                                    c.text_fit(&d.name, Rect::new(r.x + 44.0, r.y + 4.0, w, 16.0), nf, INK, Align::Start);
                                    c.text_fit(&d.sub, Rect::new(r.x + 44.0, r.y + 21.0, w, 14.0), sf, DIM2, Align::Start);
                                    if d.current {
                                        c.icon(CHECK, (r.x + r.w - 6.0 - 7.0, r.cy()), 14.0, 2.8, accent, 0.0);
                                    }
                                }
                                Line::Mixer => {
                                    c.fill(r, 8.0, Rgba::white(0.07 * hot));
                                    c.icon(SPEAKER_1, (r.x + 8.0 + 7.0, r.cy()), 15.0, 2.0, DIM, 0.0);
                                    c.text(t!("Микшер громкости", "Volume mixer", ja: "音量ミキサー", pt: "Mixer de volume", zh: "音量合成器"), Rect::new(r.x + 28.0, r.y, r.w - 44.0, r.h), Font::new(12.0, 400), DIM, Align::Start);
                                    c.icon(CHEVRON_RIGHT, (r.x + r.w - 8.0 - 6.0, r.cy()), 12.0, 2.4, DIM, 0.0);
                                }
                                _ => {
                                    c.fill(r, 8.0, Rgba::white(0.07 * hot));
                                    c.text(t!("Параметры звука", "Sound settings", ja: "サウンド設定", pt: "Configurações de som", zh: "声音设置"), Rect::new(r.x + 8.0, r.y, r.w - 30.0, r.h), Font::new(12.0, 400), DIM, Align::Start);
                                    c.icon(CHEVRON_RIGHT, (r.x + r.w - 8.0 - 6.0, r.cy()), 12.0, 2.4, DIM, 0.0);
                                }
                            }
                        });
                    });
                }
                c.fill(Rect::new(ax, ay + list.height - 1.0, aw, 1.0), 0.0, Rgba::white(0.07));
            });
        });
    }
}

/// `s` as it fits in `w` DIPs, with an ellipsis if it does not.
pub(super) fn fit<'a>(c: &mut Canvas<'_>, s: &'a str, font: Font, w: f32) -> Cow<'a, str> {
    if c.measure(s, font) <= w {
        return Cow::Borrowed(s);
    }
    let mut t = s.to_string();
    while t.pop().is_some() {
        let cand = format!("{}…", t.trim_end());
        if c.measure(&cand, font) <= w {
            return Cow::Owned(cand);
        }
    }
    Cow::Borrowed("")
}

/// CSS `filter: brightness(k)`.
fn brighter(c: Rgba, k: f32) -> Rgba {
    let c = c.themed();
    Rgba::new((c.r * k).min(1.0), (c.g * k).min(1.0), (c.b * k).min(1.0), c.a)
}
