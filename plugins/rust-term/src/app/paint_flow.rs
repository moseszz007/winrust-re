//! Painting the block view: the scrolled list of blocks (`layout` says where each goes) or, with none, the welcome with its starter chips.
//! A block is the design's `.blk`: the command in bold with the mark before it, the time and what became of it at the right, the buttons
//! that appear under the pointer, the output in the colours the program wrote it in, a button for long output and, for a mistyped
//! command, what it probably was meant to be.
use winrust_common::{t, tf};
use winrust_ui::frame::{Frame, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::look::{T1, T2, T3, T4, accent};
use winrust_ui::widgets::scroll::scroll;

use super::backend::{Kind, Profile};
use super::compose::menu;
use super::draw::{ID_BLOCK, ID_FLOW, ID_START, spinner};
use super::flow::{Row, State};
use super::layout::{self, BLOCK_TOP, BLOCK_X, CMD_MIN, HEAD_H, MARK_COL, MORE_H, Metrics, PAD_SIDE, SUG_H};
use super::look::{self, AMBER, RED, RED_BAR, YEL};
use super::model::{OutArea, Terminal};
use super::paint_find::PAD_FIND;
use super::select::Pos;
use super::paint_text::{cells_of, mono_line};
use crate::vt::grid::Cell;

const FOLDER: &str = "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
const BRANCH: &str = "M6 3v12M18 9a3 3 0 1 0 0-.01M6 21a3 3 0 1 0 0-.01M18 9c0 6-12 3-12 9";
const X_MARK: &str = "M7 7l10 10M17 7L7 17";
const PAUSE: &str = "M7 5v14M17 5v14";
const WARN: &str = "M12 4L2.8 20h18.4zM12 10v4M12 17h.01";

/// The output lines of a block in view, copied from the terminal: `None` for a line out of view.
type Shot = Vec<Option<Vec<Cell>>>;

/// The output lines of a block in view (`None` for a line out of view), the mouse's selection, the columns of the terminal.
struct Text<'a> {
    lines: &'a [Option<Vec<Cell>>],
    span: Option<(Pos, Pos)>,
    cols: usize,
}

/// The room the command leaves at the right of its first line for the time, the pill and the buttons.
const CMD_RESERVE: f32 = 190.0;

const fn ink(a: f32) -> Rgba {
    Rgba::white(a)
}

/// The mark before a command: the design's `❯`, the shell's own for a Linux or a classic one.
#[must_use]
pub fn mark(p: &Profile) -> &'static str {
    match p.kind {
        Kind::Wsl => "$",
        Kind::Cmd => ">",
        _ => "\u{276f}",
    }
}

/// What a block's pill says, and how it looks: the words, the icon, the plate and the ink.
fn pill_of(r: &Row) -> Option<(String, &'static str, Rgba, Rgba)> {
    match r.state {
        State::Failed(code) => Some((tf!("Код выхода {}", "Exit {}", ja: "終了コード {}", pt: "Saída {}", zh: "退出码 {}", code), X_MARK, Rgba::css(229, 72, 77, 0.14), RED)),
        State::Stopped => Some((t!("Остановлено", "Stopped", ja: "停止", pt: "Interrompido", zh: "已停止").to_owned(), PAUSE, ink(0.08), T2)),
        State::Ok if r.warns > 0 => Some((tf!("Предупреждения: {}", "Warnings: {}", ja: "警告: {}", pt: "Avisos: {}", zh: "警告：{}", r.warns), WARN, Rgba::css(242, 204, 107, 0.13), YEL)),
        _ => None,
    }
}

/// The colour of the time at the block's right.
fn tail_ink(r: &Row) -> Rgba {
    match r.state {
        State::Failed(_) | State::Stopped => RED,
        State::Ok if r.warns > 0 => AMBER,
        _ => T4,
    }
}

/// The bar along the block's left edge.
fn bar_of(r: &Row) -> Option<Rgba> {
    match r.state {
        State::Running => Some(accent()),
        State::Failed(_) => Some(RED_BAR),
        State::Ok if r.warns > 0 => Some(Rgba::css(242, 204, 107, 0.7)),
        _ => None,
    }
}

impl Terminal {
    /// The blocks of the current pane in `area` (the pane's top down to the composer).
    pub fn paint_flow(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, area: Rect) {
        let (cell, px, home, cols) = (self.geo.bcell, self.px, self.home.clone(), usize::from(self.geo.cols));
        let find_k = self.find_shown(f);
        let a = self.active;
        let Some(tab) = self.tabs.get_mut(a) else { return };
        let pane = tab.pane_mut();
        let bw = area.w - 2.0 * PAD_SIDE;
        let cmd_cols = (((bw - 2.0 * BLOCK_X - MARK_COL - CMD_RESERVE) / cell.0).floor().max(8.0)) as usize;
        let rows = pane.rows(&home);
        let (mut items, mut total) = layout::layout(&rows, &Metrics { lh: cell.1, cmd_cols });
        // the find bar stands over the top of the pane: the blocks begin lower while it is open
        let pad = PAD_FIND * find_k;
        if pad > 0.0 {
            for it in &mut items {
                it.top += pad;
                if let Some(h) = it.head.as_mut() {
                    *h += pad;
                }
            }
            total += pad;
        }
        let mut sc = std::mem::take(&mut pane.flow.scroll);
        sc.set_extent(total, area.h);
        if let Some((key, line)) = pane.flow.reveal_line.take() {
            // the find bar's current match, in the middle of the view as the design's `scrollIntoView({block: 'center'})`
            if let Some(it) = items.iter().find(|it| rows[it.row].key == key) {
                let k = (line.saturating_sub(rows[it.row].first) as usize).min(it.shown.saturating_sub(1));
                let y = it.out_top() + k as f32 * cell.1;
                sc.scroll_to(y - (area.h - cell.1) / 2.0, f.now);
            }
        } else if let Some(key) = pane.flow.reveal.take() {
            if let Some(it) = items.iter().find(|it| rows[it.row].key == key) {
                let top = it.head.unwrap_or(it.top);
                sc.ensure_visible(top, it.top + it.h - top, f.now);
            }
        } else if pane.flow.follow {
            sc.scroll_to(f32::MAX / 4.0, f.now);
            sc.settle();
        }
        let sel = pane.flow.sel;
        let profile = pane.profile.clone();
        let welcome = rows.is_empty().then(|| pane.cwd.clone().or_else(|| pane.folder.as_ref().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default());
        let starters = if welcome.is_some() { pane.starters.clone() } else { Vec::new() };
        let ready = pane.ready();
        let view_y = sc.offset(f.now);
        let visible: Vec<usize> = (0..items.len()).filter(|&i| items[i].head.unwrap_or(items[i].top) + 40.0 >= view_y - 40.0 && items[i].top <= view_y + area.h + 40.0).collect();
        // the lines in view, copied under the lock for as short as it takes, and the shape of the cursor a program may show in its block
        let (shape, span, shots): (u8, Option<(Pos, Pos)>, Vec<Shot>) = {
            let term = pane.term.lock().unwrap_or_else(|e| e.into_inner());
            let shots = visible
                .iter()
                .map(|&i| {
                    let (it, r) = (&items[i], &rows[items[i].row]);
                    (0..it.shown)
                        .map(|k| {
                            let y = it.out_top() + k as f32 * cell.1;
                            let cut = |l: &[Cell]| l[..l.len().min(cols)].to_vec();
                            (y + cell.1 >= view_y && y <= view_y + area.h).then(|| match &r.own {
                                Some(own) => own.get(k).map(|l| cut(l)).unwrap_or_default(),
                                None => term.line(r.first + k as u64).map(cut).unwrap_or_default(),
                            })
                        })
                        .collect()
                })
                .collect();
            (term.cursor_shape(), pane.sel.filter(|s| !s.is_empty()).map(|s| s.span(&term)), shots)
        };
        self.geo.keys = visible.iter().map(|&i| rows[items[i].row].key).collect();

        if let Some(cwd) = welcome {
            f.item(ID_FLOW + self.ids, area);
            self.paint_welcome(c, f, Rect::new(area.x, area.y + pad, area.w, area.h - pad), &profile, &cwd, ready, &starters);
            sc.set_extent(0.0, area.h);
            self.tabs[a].flow.scroll = sc;
            return;
        }
        let me = &*self;
        let mut outs = vec![None; visible.len()];
        scroll(c, f, ID_FLOW + self.ids, area, &mut sc, total, |c, f, view| {
            for (vi, &i) in visible.iter().enumerate() {
                let (it, r) = (&items[i], &rows[items[i].row]);
                let id0 = ID_BLOCK + 8 * vi as Id + me.ids;
                let rect = Rect::new(area.x + PAD_SIDE, view.at(it.top), bw, it.h);
                let text = Text { lines: &shots[vi], span, cols };
                outs[vi] = me.paint_block(c, f, view.r, rect, it, r, id0, sel == Some(r.key), &text, &profile, (cell, px, shape), view.at(it.head.unwrap_or(0.0)));
            }
        });
        self.geo.outs = outs;
        self.tabs[a].flow.scroll = sc;
    }

    /// The folder line over a block.
    fn paint_head(c: &mut Canvas<'_>, r: &Row, x: f32, y: f32, w: f32) {
        let Some((cwd, branch)) = &r.header else { return };
        let mono = c.mono_cell(11.5, 1.0);
        let cy = y + HEAD_H / 2.0;
        c.icon(FOLDER, (x + 6.0, cy), 12.0, 2.0, T3, 0.0);
        let mut at = x + 20.0;
        let n = mono_line(c, cwd, at, cy - mono.1 / 2.0, mono, 11.5, false, T2);
        at += n as f32 * mono.0;
        if let Some(b) = branch {
            at += 12.0;
            c.icon(BRANCH, (at + 6.0, cy), 12.0, 2.0, T3, 0.0);
            at += 20.0;
            at += mono_line(c, b, at, cy - mono.1 / 2.0, mono, 11.5, false, T3) as f32 * mono.0;
        }
        let line = at + 14.0;
        c.fill(Rect::new(line, cy, (x + w - line).max(0.0), 1.0), 0.0, ink(0.06));
    }

    /// One block. `rect` is the block's, `head_y` where its folder line is (when it has one). Returns where its output was drawn, when
    /// its lines are the terminal's (so that the mouse can select them).
    #[allow(clippy::too_many_arguments)] // the frame, where, what, which items, and how it is drawn
    fn paint_block(&self, c: &mut Canvas<'_>, f: &mut Frame<'_>, clip: Rect, rect: Rect, it: &layout::Item, r: &Row, id0: Id, selected: bool, text: &Text<'_>, profile: &Profile, font: ((f32, f32), f32, u8), head_y: f32) -> Option<OutArea> {
        let (cell, px, shape) = font;
        let lines = text.lines;
        if it.head.is_some() {
            Self::paint_head(c, r, rect.x + BLOCK_X, head_y, rect.w - 2.0 * BLOCK_X);
        }
        if rect.y + rect.h < clip.y || rect.y > clip.y + clip.h {
            return None;
        }
        let hot = f.item(id0, rect);
        let cy = rect.y + BLOCK_TOP + CMD_MIN / 2.0;
        let right = rect.x + rect.w - BLOCK_X;

        // what is at the right end: the time and the pill, or that it runs
        let tail_font = Font::new(12.0, 400).tabular();
        let tail = r.tail();
        let tw = c.measure(&tail, tail_font).ceil();
        let running = r.state == State::Running;
        let kbd_cell = c.mono_cell(11.0, 1.0);
        let kbd_w = kbd_cell.0 * 6.0 + 12.0;
        let pill = pill_of(r);
        let pill_w = pill.as_ref().map(|(t, ..)| c.measure(t, Font::new(12.0, 500)).ceil() + 7.0 + 11.0 + 5.0 + 7.0);
        let running_label = t!("Выполняется", "Running", ja: "実行中", pt: "Em execução", zh: "正在运行");
        let left = if running { right - kbd_w - 8.0 - c.measure(running_label, Font::new(12.0, 400)).ceil() - 8.0 - 13.0 } else { right - tw - pill_w.map_or(0.0, |w| w + 8.0) };
        // the buttons stand left of that, shown while the block is under the pointer or selected
        let acts_x = left - 10.0 - 3.0 * 26.0 - 2.0 * 2.0;
        let seen = hot.hover.max(f32::from(selected));
        let mut hover = hot.hover;
        let mut act_hot = [0.0f32; 3];
        let menu = menu();
        if seen > 0.01 {
            for k in 0..3 {
                let br = Rect::new(acts_x + k as f32 * 28.0, rect.y + BLOCK_TOP, 26.0, 24.0);
                let h = f.item(id0 + 1 + k as Id, br);
                f.hand();
                f.tip(menu[k].0);
                act_hot[k] = h.hover;
                hover = hover.max(h.hover);
            }
        }
        let shown_acts = hover.max(f32::from(selected));

        // the plate, the hairline, the bar
        if selected {
            c.fill(rect, 10.0, accent().alpha(0.07));
            c.ring(rect, 10.0, 1.0, accent().alpha(0.35));
        } else {
            c.fill(rect, 10.0, ink(0.025 * hover));
            if it.sep {
                c.fill(Rect::new(rect.x + BLOCK_X, rect.y - 2.0, rect.w - 2.0 * BLOCK_X, 1.0), 0.0, ink(0.055 * (1.0 - hover)));
            }
        }
        if let Some(bar) = bar_of(r) {
            c.fill(Rect::new(rect.x + 2.0, rect.y + 12.0, 2.0, (rect.h - 24.0).max(2.0)), 1.0, bar);
        }

        // the mark and the command
        let failed = matches!(r.state, State::Failed(_));
        let text_x = rect.x + BLOCK_X + MARK_COL;
        let first_y = rect.y + BLOCK_TOP + if it.cmd.len() == 1 { (CMD_MIN - cell.1) / 2.0 } else { 0.0 };
        mono_line(c, mark(profile), rect.x + BLOCK_X, first_y, cell, px, true, if failed { RED } else { accent() });
        for (k, line) in it.cmd.iter().enumerate() {
            mono_line(c, line, text_x, first_y + k as f32 * cell.1, cell, px, true, T1);
        }

        // the buttons
        if seen > 0.01 {
            for k in 0..3 {
                let br = Rect::new(acts_x + k as f32 * 28.0, rect.y + BLOCK_TOP, 26.0, 24.0);
                c.fill(br, 6.0, ink(0.08 * act_hot[k]));
                c.icon(menu[k].1, (br.cx(), br.cy()), 13.0, 2.0, T3.mix(T1, act_hot[k]).fade(shown_acts), 0.0);
            }
        }

        // the right end
        if running {
            let kr = Rect::new(right - kbd_w, cy - 9.0, kbd_w, 18.0);
            c.ring(kr, 5.0, 1.0, ink(0.14));
            mono_line(c, "Ctrl+C", kr.x + 6.0, kr.cy() - kbd_cell.1 / 2.0, kbd_cell, 11.0, false, T3);
            let lw = c.measure(running_label, Font::new(12.0, 400)).ceil();
            c.text(running_label, Rect::new(kr.x - 8.0 - lw, cy - 10.0, lw, 20.0), Font::new(12.0, 400), T2, Align::Start);
            spinner(c, f, (kr.x - 8.0 - lw - 8.0 - 6.5, cy), 6.5, 2.2);
        } else {
            c.text(&tail, Rect::new(right - tw, cy - 10.0, tw, 20.0), tail_font, tail_ink(r), Align::Start);
            if let (Some((text, icon, plate, inkc)), Some(pw)) = (pill, pill_w) {
                let pr = Rect::new(right - tw - 8.0 - pw, cy - 10.0, pw, 20.0);
                c.fill(pr, 6.0, plate);
                c.icon(icon, (pr.x + 7.0 + 5.5, pr.cy()), 11.0, 2.6, inkc, 0.0);
                c.text(&text, Rect::new(pr.x + 7.0 + 11.0 + 5.0, pr.y, pr.w, pr.h), Font::new(12.0, 500), inkc, Align::Start);
            }
        }

        // the output, with the part the mouse selected
        let base = rect.y + (it.out_top() - it.top);
        let own = r.own.is_some();
        let sel_fill = accent().alpha(look::SELECTION_ALPHA);
        for (k, l) in lines.iter().enumerate() {
            if let Some(cells) = l {
                let y = base + k as f32 * cell.1;
                let line = if own { k as u64 } else { r.first + k as u64 };
                super::grid::paint_backgrounds(c, cells, text_x, y, cell);
                if !own {
                    super::grid::paint_selection(c, text.span, line, text.cols, (text_x, y), cell, sel_fill);
                }
                self.paint_found(c, r.key, line, cells, text_x, y, cell, false);
                self.paint_row(c, cells, text_x, y, cell);
                self.paint_found(c, r.key, line, cells, text_x, y, cell, true);
            }
        }
        if let Some((line, col)) = r.cursor
            && line >= r.first
            && ((line - r.first) as usize) < it.shown
        {
            let k = (line - r.first) as usize;
            let blank = Cell { ch: ' ', width: 1, pen: Default::default() };
            let under = lines.get(k).and_then(Option::as_ref).and_then(|l| l.get(col)).copied().unwrap_or(blank);
            let cr = Rect::new(text_x + col as f32 * cell.0, base + k as f32 * cell.1, cell.0 * f32::from(under.width.max(1)), cell.1);
            self.paint_cursor(c, f, cr, shape, &under, cell);
        }
        let area = (!own && it.shown > 0).then(|| OutArea { r: Rect::new(text_x, base, text.cols as f32 * cell.0, it.shown as f32 * cell.1), first: r.first, lines: it.shown });
        if running {
            f.due(f.now + 120);
        }

        // "Show N more lines"
        if it.button {
            let label = if it.hidden > 0 {
                tf!("Показать ещё {} строк", "Show {} more lines", ja: "残り {} 行を表示", pt: "Mostrar mais {} linhas", zh: "显示其余 {} 行", it.hidden)
            } else {
                t!("Свернуть", "Show less", ja: "折りたたむ", pt: "Mostrar menos", zh: "收起").to_owned()
            };
            let font = Font::new(12.0, 400);
            let w = c.measure(&label, font).ceil() + 16.0;
            let br = Rect::new(text_x, rect.y + (it.button_top(cell.1) - it.top), w, MORE_H);
            let h = f.item(id0 + 4, br);
            f.hand();
            c.fill(br, 6.0, ink(0.05 + 0.04 * h.hover));
            c.text(&label, Rect::new(br.x + 8.0, br.y, w, br.h), font, T2.mix(T1, h.hover), Align::Start);
        }

        // "Did you mean"
        if let Some(sug) = r.sug.as_deref().filter(|_| it.sug) {
            let y = rect.y + (it.sug_top(cell.1) - it.top);
            let font = Font::new(12.0, 400);
            let did_you_mean = t!("Возможно, вы имели в виду", "Did you mean", ja: "もしかして", pt: "Você quis dizer", zh: "您的意思是");
            let lw = c.measure(did_you_mean, font).ceil();
            c.text(did_you_mean, Rect::new(text_x, y, lw, SUG_H), font, T3, Align::Start);
            let m = c.mono_cell(12.5, 1.0);
            let kw = c.mono_cell(10.5, 1.0).0 * 3.0 + 10.0;
            let w = 10.0 + cells_of(sug) as f32 * m.0 + 8.0 + kw + 6.0;
            let chip = Rect::new(text_x + lw + 8.0, y, w, SUG_H);
            let h = f.item(id0 + 5, chip);
            f.hand();
            c.fill(chip, 7.0, accent().alpha(0.14 + 0.08 * h.hover));
            mono_line(c, sug, chip.x + 10.0, chip.cy() - m.1 / 2.0, m, 12.5, false, T1);
            let kr = Rect::new(chip.x + chip.w - 6.0 - kw, chip.cy() - 8.0, kw, 16.0);
            c.fill(kr, 4.0, ink(0.08));
            let k = c.mono_cell(10.5, 1.0);
            mono_line(c, "Tab", kr.x + 5.0, kr.cy() - k.1 / 2.0, k, 10.5, false, T3);
        }
        area
    }

    /// The welcome of a pane with no blocks: the shell, where it is, and the commands to start with (`starters`, which follow the
    /// folder). The design's lines are 20 tall: the name and the folder beside the plate, a gap of 10, the line over the chips, 10, the
    /// chips.
    #[allow(clippy::too_many_arguments)] // the frame, where, the shell and its folder, whether it waits, what it offers
    fn paint_welcome(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, area: Rect, p: &Profile, cwd: &str, ready: bool, starters: &[String]) {
        let x = area.x + PAD_SIDE + 12.0;
        let y = area.y + layout::PAD_TOP + 10.0;
        let plate = Rect::new(x, y + 6.0, 28.0, 28.0);
        c.fill(plate, 7.0, look::plain(look::chip(p.kind).bg));
        let g = c.mono_cell(11.0, 1.0);
        let gw = g.0 * p.glyph().chars().count() as f32;
        c.mono_text(p.glyph(), plate.cx() - gw / 2.0, plate.cy() - g.1 / 2.0, g, 11.0, true, false, Rgba::pure_white(1.0));
        c.text(&p.name, Rect::new(x + 38.0, y, 400.0, 20.0), Font::new(13.5, 600), T1, Align::Start);
        c.text(cwd, Rect::new(x + 38.0, y + 20.0, area.w - 100.0, 20.0), Font::new(12.0, 400), T3, Align::Start);
        let ty = y + 40.0 + 10.0;
        c.text(t!("Начните с одной из этих команд или введите свою", "Start with one of these, or type your own", ja: "次のいずれかを実行するか、独自のコマンドを入力してください", pt: "Comece com um destes ou digite o seu", zh: "从以下命令开始，或输入您自己的命令"), Rect::new(x, ty, 500.0, 20.0), Font::new(12.0, 400), T3, Align::Start);
        let mut cx = x;
        let chip_cell = c.mono_cell(12.0, 1.0);
        for (i, s) in starters.iter().enumerate().take(4) {
            let w = 20.0 + cells_of(s) as f32 * chip_cell.0;
            let r = Rect::new(cx, ty + 20.0 + 10.0, w, 28.0);
            let h = f.item(ID_START + i as Id + self.ids, r);
            f.hand();
            c.fill(r, 8.0, ink(if ready { 0.06 + 0.04 * h.hover } else { 0.04 }));
            mono_line(c, s, r.x + 10.0, r.cy() - chip_cell.1 / 2.0, chip_cell, 12.0, false, if ready { T1 } else { T3 });
            cx += w + 6.0;
        }

    }
}
