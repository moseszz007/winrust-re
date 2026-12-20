//! Painting the composer: the card at the bottom of a pane (the shell's chip, the folder, the branch with its changed files, the hint,
//! the input line with its caret and the grey suggestion) and the popup of completions or history over it. The design's `.inwrap`.
use winrust_common::{t, tf};
use winrust_ui::frame::{Cursor, Frame, Id};
use winrust_ui::gfx::{Align, Canvas, Font, Rect, Rgba};
use winrust_ui::widgets::look::{T1, T2, T3, T4, accent};

use super::backend::Kind as Shell;
use super::composer::{Kind, PopKind, Popup};
use super::draw::{COMPOSER_H, ID_INPUT, ID_POP, POP_EDGE, plate};
use super::flow::short_path;
use super::look::{self, AMBER, BLU};
use super::model::Terminal;
use super::paint_flow::mark;
use super::paint_text::{cells_of, mono_line};

const BRANCH: &str = "M6 3v12M18 9a3 3 0 1 0 0-.01M6 21a3 3 0 1 0 0-.01M18 9c0 6-12 3-12 9";
const ICON_DIR: &str = "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
const ICON_FILE: &str = "M6 3h8l4 4v14H6zM14 3v4h4";
const ICON_CMD: &str = "M5 7l5 5-5 5M12 17h7";
const ICON_HIST: &str = "M12 7v5l3 2M4 12a8 8 0 1 0 2.3-5.7M4 4v4h4";

const fn ink(a: f32) -> Rgba {
    Rgba::white(a)
}

/// What the card shows of its pane, taken before anything is drawn.
struct Card {
    profile: super::backend::Profile,
    cwd: String,
    branch: Option<String>,
    dirty: Option<u32>,
    text: String,
    caret: usize,
    selection: std::ops::Range<usize>,
    ghost: Option<String>,
    pop: Option<Popup>,
    ready: bool,
    waiting: Option<String>,
    starting: bool,
    blocks: usize,
    /// A block is selected (Enter runs it again).
    selected: bool,
    /// The tab is divided: the card is narrower and says less (the design's two panes: no shell name, no hint).
    split: bool,
    /// This is the pane that has the keys.
    keys: bool,
    /// The find bar or an overlay has them for now (the card is not lit and shows no caret).
    elsewhere: bool,
    /// The running command has the keys (what is typed goes to it).
    takeover: bool,
    /// The shell ended, with this code.
    ended: Option<u32>,
}

impl Terminal {
    /// The composer of the focused pane, at the bottom of its `area`; `split`: the tab is divided.
    pub fn paint_composer(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, area: Rect, split: bool) {
        let be_now = self.be.now_ms();
        let Some(tab) = self.tabs.get(self.active) else { return };
        let blocks = tab.rows(&self.home).len();
        let cwd = tab.cwd.clone().or_else(|| tab.folder.as_ref().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default();
        let wsl = tab.profile.kind == Shell::Wsl;
        let tf = &tab.composer.tf;
        let k = Card {
            profile: tab.profile.clone(),
            cwd: if wsl { cwd } else { short_path(&cwd, &self.home) },
            branch: tab.branch.clone(),
            dirty: tab.dirty_count(),
            text: tf.text.clone(),
            caret: tf.caret,
            selection: tf.selection(),
            ghost: tab.composer.ghost().map(str::to_owned),
            pop: tab.composer.pop.clone(),
            ready: tab.ready(),
            waiting: tab.running(),
            starting: tab.starting(be_now),
            blocks,
            selected: tab.flow.sel.is_some(),
            split,
            keys: self.ids == 0,
            elsewhere: self.finding() || self.over.is_some(),
            takeover: tab.takeover,
            ended: tab.exit,
        };
        if k.starting {
            let left = super::pane::INTEGRATION_WAIT_MS.saturating_sub(be_now.saturating_sub(tab.started_ms));
            f.due(f.now + left);
        }
        self.paint_card(c, f, area, &k);
    }

    fn paint_card(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, area: Rect, k: &Card) {
        let card = Rect::new(area.x + 10.0, area.y + area.h - COMPOSER_H + 8.0, area.w - 20.0, COMPOSER_H - 8.0 - 10.0);
        // the design's `.inwrap:focus-within`, and the ring of the pane that has the keys when there are two
        let focused = f.active() && k.ready && k.keys && !k.elsewhere;
        c.fill(card, 12.0, ink(if focused { 0.05 } else { 0.035 }));
        c.ring(card, 12.0, 1.0, if focused { accent().alpha(0.55) } else if k.split && k.keys { accent().alpha(0.45) } else { ink(0.06) });

        // the top row: the shell's chip, the folder, the branch, the hint
        let chip = look::chip(k.profile.kind);
        let row1 = Rect::new(card.x + 12.0, card.y + 9.0, card.w - 24.0, 20.0);
        let glyph_cell = c.mono_cell(11.0, 1.0);
        let gw = glyph_cell.0 * k.profile.glyph().chars().count() as f32;
        let name_font = Font::new(11.0, 500);
        let nw = c.measure(&k.profile.name, name_font).ceil();
        let wide = card.w > 560.0 && !k.split;
        let chip_w = 7.0 + gw + if wide { 6.0 + nw } else { 0.0 } + 7.0;
        let chip_r = Rect::new(row1.x, row1.y, chip_w, 20.0);
        c.fill(chip_r, 6.0, chip.soft);
        let ink_chip = chip.fg.mix(T1, 0.45);
        c.mono_text(k.profile.glyph(), chip_r.x + 7.0, chip_r.cy() - glyph_cell.1 / 2.0, glyph_cell, 11.0, true, false, ink_chip);
        if wide {
            c.text(&k.profile.name, Rect::new(chip_r.x + 7.0 + gw + 6.0, chip_r.y, nw + 2.0, 20.0), name_font, ink_chip, Align::Start);
        }
        f.item(-9998 + self.ids, chip_r);
        f.tip(k.profile.name.clone());

        let mono = c.mono_cell(11.5, 1.0);
        let mut x = chip_r.x + chip_r.w + 8.0;
        let right = row1.x + row1.w;
        let typing_to = k.waiting.as_deref().filter(|_| k.takeover).map(|cmd| tf!("Ввод передаётся в {}", "Typing goes to {}", ja: "入力先: {}", pt: "Digitação vai para {}", zh: "输入发送至 {}", cmd.split_whitespace().next().unwrap_or(cmd)));
        let hint = if k.split || !self.settings.hints {
            ""
        } else if k.ended.is_some() {
            t!("Ctrl+Shift+W закрывает вкладку", "Ctrl+Shift+W closes the tab", ja: "Ctrl+Shift+W でタブを閉じる", pt: "Ctrl+Shift+W fecha a aba", zh: "Ctrl+Shift+W 关闭标签页")
        } else if let Some(t) = typing_to.as_deref() {
            t
        } else if k.waiting.is_some() || k.pop.is_some() {
            ""
        } else if k.selected && k.text.is_empty() {
            t!("Enter запускает снова \u{b7} Esc снимает выделение", "Enter runs it again \u{b7} Esc lets go", ja: "Enter で再実行 \u{b7} Esc で選択解除", pt: "Enter executa novamente \u{b7} Esc solta", zh: "Enter 再次运行 \u{b7} Esc 取消选择")
        } else if k.ghost.is_some() {
            t!("\u{2192} принимает подсказку", "\u{2192} accepts the suggestion", ja: "\u{2192} で候補を採用", pt: "\u{2192} aceita a sugestão", zh: "\u{2192} 接受建议")
        } else if !k.text.is_empty() {
            t!("Enter запускает", "Enter runs", ja: "Enter で実行", pt: "Enter executa", zh: "Enter 运行")
        } else if k.blocks > 0 {
            t!("Tab дополняет \u{b7} \u{2191} история \u{b7} Ctrl+R поиск", "Tab completes \u{b7} \u{2191} history \u{b7} Ctrl+R search", ja: "Tab で補完 \u{b7} \u{2191} 履歴 \u{b7} Ctrl+R 検索", pt: "Tab completa \u{b7} \u{2191} histórico \u{b7} Ctrl+R pesquisar", zh: "Tab 补全 \u{b7} \u{2191} 历史记录 \u{b7} Ctrl+R 搜索")
        } else {
            t!("Введите help, чтобы увидеть, что здесь работает", "Type help to see what works here", ja: "help と入力すると、ここで使えるコマンドが表示されます", pt: "Digite help para ver o que funciona aqui", zh: "输入 help 查看此处可用的功能")
        };
        let hint_font = Font::new(11.5, 400);
        let hw = if hint.is_empty() { 0.0 } else { c.measure(hint, hint_font).ceil() };
        let branch_w = k.branch.as_ref().map_or(0.0, |b| 17.0 + mono.0 * cells_of(b) as f32 + k.dirty.map_or(0.0, |n| 8.0 + mono.0 * (1 + n.to_string().len()) as f32));
        let room = (right - hw - 16.0 - x - branch_w - 8.0).max(0.0);
        let max_cells = (room / mono.0).floor() as usize;
        let shown = super::draw::tail(&k.cwd, max_cells.max(4));
        x += mono_line(c, &shown, x, row1.cy() - mono.1 / 2.0, mono, 11.5, false, T2) as f32 * mono.0 + 8.0;
        if let Some(b) = &k.branch
            && x + branch_w <= right
        {
            c.icon(BRANCH, (x + 6.0, row1.cy()), 12.0, 2.0, T3, 0.0);
            x += 17.0;
            x += mono_line(c, b, x, row1.cy() - mono.1 / 2.0, mono, 11.5, false, T3) as f32 * mono.0;
            if let Some(n) = k.dirty {
                x += 8.0;
                mono_line(c, &format!("\u{25cf}{n}"), x, row1.cy() - mono.1 / 2.0, mono, 11.5, false, AMBER);
            }
        }
        if hw > 0.0 && x + 16.0 <= right - hw {
            c.text(hint, Rect::new(right - hw, row1.y, hw, 20.0), hint_font, T4, Align::Start);
        }

        // the input row
        let cell = self.geo.bcell;
        let px = self.px;
        let row2 = Rect::new(card.x + 12.0, row1.y + 20.0 + 6.0, card.w - 24.0, 22.0);
        let mark_col = if k.ready || k.waiting.is_some() { accent() } else { T4 };
        mono_line(c, mark(&k.profile), row2.x, row2.cy() - cell.1 / 2.0, cell, px, true, mark_col);
        let tx = row2.x + cell.0 + 10.0;
        let input = Rect::new(tx, row2.y, (row2.x + row2.w - tx).max(cell.0), row2.h);
        self.geo.input = input;
        f.item(ID_INPUT + self.ids, input);
        f.cursor(Cursor::IBeam);
        let y = row2.cy() - cell.1 / 2.0;
        let vis = (input.w / cell.0).floor().max(1.0) as usize;
        let caret_col = cells_of(&k.text[..k.caret.min(k.text.len())]);
        let off = (caret_col + 1).saturating_sub(vis);
        self.geo.input_off = off;
        let x0 = input.x - off as f32 * cell.0;
        c.clipped(input, |c| {
            if k.text.is_empty() {
                let ph = if let Some(code) = k.ended {
                    let how = if code == 0 { String::new() } else { tf!(" с кодом {}", " with exit {}", ja: " (終了コード {})", pt: " com saída {}", zh: "，退出码 {}", code) };
                    tf!("{} завершена{} \u{b7} Enter запускает снова", "{} ended{} \u{b7} Enter starts it again", ja: "{} は終了しました{} \u{b7} Enter で再起動", pt: "{} encerrado{} \u{b7} Enter inicia novamente", zh: "{} 已结束{} \u{b7} Enter 重新启动", k.profile.name, how)
                } else if let Some(cmd) = &k.waiting {
                    tf!("Ожидание завершения {}", "Waiting for {} to finish", ja: "{} の終了を待機中", pt: "Aguardando {} terminar", zh: "正在等待 {} 完成", cmd)
                } else if k.starting {
                    tf!("Запуск {}\u{2026}", "Starting {}\u{2026}", ja: "{} を起動中\u{2026}", pt: "Iniciando {}\u{2026}", zh: "正在启动 {}\u{2026}", k.profile.name)
                } else {
                    t!("Введите команду", "Type a command", ja: "コマンドを入力", pt: "Digite um comando", zh: "输入命令").to_owned()
                };
                mono_line(c, &ph, input.x, y, cell, px, false, T4);
            } else {
                if k.ready && !k.selection.is_empty() {
                    let (a, b) = (cells_of(&k.text[..k.selection.start]), cells_of(&k.text[..k.selection.end]));
                    c.fill(Rect::new(x0 + a as f32 * cell.0, y, (b - a) as f32 * cell.0, cell.1), 0.0, accent().alpha(0.45));
                }
                let n = mono_line(c, &k.text, x0, y, cell, px, false, T1);
                if let Some(g) = &k.ghost {
                    mono_line(c, g, x0 + n as f32 * cell.0, y, cell, px, false, T4);
                }
            }
        });
        if k.ready && k.keys && !k.elsewhere {
            let caret = Rect::new(x0 + caret_col as f32 * cell.0, y, 1.5, cell.1);
            f.mo.hits.caret = Some(caret);
            if f.active() {
                // it blinks for a while after the last key, then stays on: a window left alone draws no frames at all
                let idle = f.now.saturating_sub(self.active_at);
                const HALF: u64 = 530;
                const FOR: u64 = 10_000;
                let on = if self.settings.blink && idle < FOR {
                    f.due(f.now + HALF - idle % HALF);
                    (idle / HALF).is_multiple_of(2)
                } else {
                    true
                };
                if on {
                    c.fill(caret, 0.0, accent());
                }
            }
        }

        if let Some(p) = k.pop.as_ref().filter(|_| k.keys) {
            self.paint_popup(c, f, area, card, p, &k.text);
        } else {
            self.geo.pop.clear();
        }
    }

    /// The popup over the card: a title and what it takes, then the rows.
    fn paint_popup(&mut self, c: &mut Canvas<'_>, f: &mut Frame<'_>, area: Rect, card: Rect, p: &Popup, typed: &str) {
        let items = p.shown();
        let n = items.len() as f32;
        let w = 420.0f32.min(area.w - 20.0);
        let h = 6.0 + 22.0 + n * 30.0 + (n - 1.0).max(0.0) + 6.0;
        let r = Rect::new(area.x + 10.0, card.y - 6.0 - h, w, h);
        plate(c, r, 12.0, &POP_EDGE);
        f.item(ID_POP - 1, r);
        let (title, hint) = match p.kind {
            PopKind::History => (t!("История", "History", ja: "履歴", pt: "Histórico", zh: "历史记录"), t!("\u{2191}\u{2193} \u{b7} Enter — запустить", "\u{2191}\u{2193} \u{b7} Enter to run", ja: "\u{2191}\u{2193} \u{b7} Enter で実行", pt: "\u{2191}\u{2193} \u{b7} Enter para executar", zh: "\u{2191}\u{2193} \u{b7} Enter 运行")),
            PopKind::Completions => (t!("Дополнения", "Completions", ja: "補完候補", pt: "Conclusões", zh: "补全"), "Tab \u{b7} \u{2191}\u{2193} \u{b7} Enter"),
        };
        c.text(title, Rect::new(r.x + 14.0, r.y + 8.0, 200.0, 14.0), Font::new(11.5, 400), T3, Align::Start);
        let mono11 = c.mono_cell(11.0, 1.0);
        let hn = cells_of(hint);
        mono_line(c, hint, r.x + r.w - 14.0 - hn as f32 * mono11.0, r.y + 8.0 + (14.0 - mono11.1) / 2.0, mono11, 11.0, false, T4);
        let m = c.mono_cell(12.5, 1.0);
        self.geo.pop.clear();
        for (i, it) in items.iter().enumerate() {
            let row = Rect::new(r.x + 6.0, r.y + 6.0 + 22.0 + i as f32 * 31.0, r.w - 12.0, 30.0);
            let hot = f.item(ID_POP + i as Id, row);
            f.hand();
            self.geo.pop.push(row);
            let on = i == p.sel;
            c.fill(row, 7.0, if on { accent().alpha(0.18) } else { ink(0.06 * hot.hover) });
            let (icon, tone) = match it.kind {
                Kind::Dir => (ICON_DIR, BLU),
                Kind::File => (ICON_FILE, T3),
                Kind::Command => (ICON_CMD, T3),
                Kind::History => (ICON_HIST, T3),
            };
            c.icon(icon, (row.x + 8.0 + 7.0, row.cy()), 14.0, 2.0, tone, 0.0);
            let tx = row.x + 8.0 + 14.0 + 10.0;
            let meta_font = Font::new(11.5, 400);
            let meta = it.kind.meta();
            let mw = if meta.is_empty() { 0.0 } else { c.measure(meta, meta_font).ceil() };
            let avail = ((row.x + row.w - 8.0 - mw - 10.0 - tx) / m.0).floor().max(1.0) as usize;
            let y = row.cy() - m.1 / 2.0;
            // the label, with what was typed in the accent's colour
            let chars: Vec<char> = it.label.chars().collect();
            let (a, b) = (it.hit.min(chars.len()), (it.hit + it.len).min(chars.len()));
            let part = |s: usize, e: usize| chars[s..e.min(chars.len())].iter().collect::<String>();
            let mut col = 0usize;
            for (text, color) in [(part(0, a), T1), (part(a, b), accent()), (part(b, chars.len()), T1)] {
                if text.is_empty() || col >= avail {
                    continue;
                }
                let take: String = text.chars().take(avail - col).collect();
                col += mono_line(c, &take, tx + col as f32 * m.0, y, m, 12.5, false, color);
            }
            if mw > 0.0 {
                c.text(meta, Rect::new(row.x + row.w - 8.0 - mw, row.y, mw, row.h), meta_font, T3, Align::Start);
            }
        }
        let _ = typed;
    }
}
