//! What the window does in the block view: the keys and the text go to the composer, Enter sends the line to the shell, Tab completes,
//! a block's buttons copy and run again, the wheel and the page keys scroll the blocks. While a command runs the composer waits, and a
//! key that is not Ctrl+C is the program's (the pane then shows the live grid, see `Pane::live`).
use std::sync::Arc;

use winrust_common::{t, tf};
use winrust_ui::frame::{Cx, Mods};
use winrust_ui::gfx::Rect;
use winrust_ui::widgets::overlay::MenuItem;
use winrust_ui::widgets::scroll;

use super::backend::Kind;
use super::complete::{self, Place};
use super::composer::{Item, Out, PopKind};
use super::flow::{Local, Row};
use super::help::{self, Own};
use super::input::{self, key_bytes};
use super::model::{BeClip, OnDisk, TAG_BLOCK, Terminal, clean};

/// The block menu's rows, in the order of `Terminal::block_command`.
pub(super) fn menu() -> [(&'static str, &'static str); 3] {
    [
        (t!("Копировать команду", "Copy command", ja: "コマンドをコピー", pt: "Copiar comando", zh: "复制命令"), "M9 9h11v11H9zM5 15V4h11"),
        (t!("Копировать вывод", "Copy output", ja: "出力をコピー", pt: "Copiar saída", zh: "复制输出"), "M8 4h8v3H8zM6 6H5v15h14V6h-1M9 12h6M9 16h4"),
        (t!("Запустить снова", "Run again", ja: "再実行", pt: "Executar novamente", zh: "再次运行"), "M20 12a8 8 0 1 1-2.5-5.8M20 4v5h-5"),
    ]
}

impl Terminal {
    /// The current pane shows the live grid and takes the keys for the program (or there is no pane).
    #[must_use]
    pub fn live_now(&self) -> bool {
        self.tab().is_none_or(|t| t.live(self.be.now_ms()))
    }

    /// The blocks of the current pane as they are shown.
    #[must_use]
    pub fn rows_now(&self) -> Vec<Row> {
        self.tab().map(|t| t.rows(&self.home)).unwrap_or_default()
    }

    /// The text of the output of block `key`.
    fn output_of(&self, key: u64) -> Option<String> {
        let t = self.tab()?;
        let row = t.rows(&self.home).into_iter().find(|r| r.key == key)?;
        let term = t.term.lock().unwrap_or_else(|e| e.into_inner());
        Some(row.text(&term))
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the composer

    /// Typed text (or an IME's): written in the composer when the shell waits for a command, else the program's.
    pub fn compose_text(&mut self, s: &str, cx: &mut Cx) {
        let ui = winrust_ui::anim::now_ms();
        let Some(tab) = self.tab_mut() else { return };
        if tab.ready() {
            tab.composer.typed(s, ui);
            tab.flow.follow = true;
            tab.flow.sel = None;
            tab.sel = None;
            self.composer_changed();
        } else if tab.running().is_some() {
            // a program that runs is answered
            tab.takeover = true;
            tab.typed();
            tab.write(s.as_bytes());
        } else {
            return;
        }
        self.active_at = ui;
        cx.invalidate();
    }

    /// A key down in the block view; true when it was used.
    pub fn compose_key(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool, cx: &mut Cx) -> bool {
        let ui = winrust_ui::anim::now_ms();
        self.active_at = ui;
        let Some(tab) = self.tab() else { return false };
        let (ready, running) = (tab.ready(), tab.running().is_some());
        let plain = !ctrl && !shift && !alt;
        // selected text of the output: Ctrl+C copies it (rather than stopping what runs), Escape lets go of it
        if self.picked() {
            if ctrl && !shift && !alt && vk == 0x43 {
                return self.copy_picked(cx);
            }
            if plain && vk == input::VK_ESCAPE {
                if let Some(t) = self.tab_mut() {
                    t.sel = None;
                }
                cx.invalidate();
                return true;
            }
        }
        // Ctrl+F is the find bar's while the composer has the keys (a program that has them reads it as its own key)
        if ctrl && !shift && !alt && vk == 0x46 && !tab.takeover {
            self.open_find(cx);
            return true;
        }
        // the keys of the view, whatever the shell is doing
        if plain && (vk == input::VK_PRIOR || vk == input::VK_NEXT) {
            self.flow_page(if vk == input::VK_PRIOR { -1 } else { 1 }, cx);
            return true;
        }
        if !ready {
            if !running {
                // a shell that ended starts again with Enter; one that is starting has nothing to write to yet
                if plain && vk == input::VK_RETURN && tab.exit.is_some() {
                    self.restart(cx);
                    return true;
                }
                return !matches!(vk, 0x10..=0x12);
            }
            if ctrl && !shift && !alt && vk == 0x43 {
                if let Some(t) = self.tab_mut() {
                    t.flow.interrupted(&t.blocks);
                    t.write(&[3]);
                }
                cx.invalidate();
                return true;
            }
            if ctrl && !alt && (vk == input::VK_UP || vk == input::VK_DOWN) {
                self.select_block(if vk == input::VK_UP { -1 } else { 1 }, cx);
                return true;
            }
            // anything else is for the program that runs: from now on it has the keys
            let app = self.app_cursor();
            let Some(bytes) = key_bytes(vk, ctrl, shift, alt, app) else { return false };
            if let Some(t) = self.tab_mut() {
                t.takeover = true;
                t.typed();
                t.write(&bytes);
            }
            cx.invalidate();
            return true;
        }
        let be = Arc::clone(&self.be);
        let Some(tab) = self.tab_mut() else { return false };
        let out = tab.composer.key(vk, Mods { ctrl, shift }, alt, ui, &mut BeClip(&*be));
        match out {
            Out::Ignored => return false,
            Out::Used => {}
            Out::Edited => {
                if let Some(t) = self.tab_mut() {
                    t.flow.follow = true;
                    t.flow.sel = None;
                }
                self.composer_changed();
            }
            Out::Submit(line) => self.submit(&line, cx),
            Out::Interrupt => {
                if let Some(t) = self.tab_mut() {
                    t.composer.clear();
                }
            }
            Out::ClearScreen => self.clear_screen(cx),
            Out::Block(d) => self.select_block(d, cx),
            Out::Search => {
                if let Some(t) = self.tab_mut() {
                    t.composer.search();
                }
            }
            Out::Tab => self.tab_complete(cx),
            Out::Esc => {
                // Esc lets go of the selected block first, then closes the find bar
                if self.tab().is_some_and(|t| t.flow.sel.is_some()) {
                    if let Some(t) = self.tab_mut() {
                        t.flow.sel = None;
                    }
                } else {
                    self.find = None;
                }
            }
        }
        cx.invalidate();
        true
    }

    /// The text of the composer changed: the popup that is open follows it.
    fn composer_changed(&mut self) {
        let completing = self.tab().and_then(|t| t.composer.pop.as_ref()).is_some_and(|p| p.kind == PopKind::Completions);
        let items = if completing { self.completions() } else { Vec::new() };
        let Some(t) = self.tab_mut() else { return };
        if completing {
            if items.len() > 1 { t.composer.show(items) } else { t.composer.pop = None }
        } else {
            t.composer.follow();
        }
    }

    /// The completions of the line in the composer.
    fn completions(&self) -> Vec<Item> {
        let Some(t) = self.tab() else { return Vec::new() };
        let cwd = t.cwd.clone().or_else(|| t.folder.as_ref().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default();
        let place = Place { cwd: &cwd, home: &self.home, wsl: t.profile.kind == Kind::Wsl };
        complete::complete(t.composer.text(), &self.be.commands(), &OnDisk(&*self.be), &place)
    }

    /// The suggestion of the last block, when it has one ("Did you mean cargo test").
    fn last_suggestion(&self) -> Option<String> {
        let t = self.tab().filter(|t| t.did_you_mean)?;
        let b = t.blocks.list().iter().rev().find(|b| b.output.is_some() && b.prompt >= t.flow.hidden_before)?;
        t.flow.meta.get(&b.prompt)?.sug.clone()
    }

    /// Tab: the suggestion for a mistyped command when the line is empty, else the completions.
    fn tab_complete(&mut self, cx: &mut Cx) {
        if self.tab().is_some_and(|t| t.composer.is_empty()) {
            match self.last_suggestion() {
                Some(s) => {
                    if let Some(t) = self.tab_mut() {
                        t.composer.set(&s);
                    }
                }
                None => cx.toast(t!("Нечего дополнять", "Nothing to complete", ja: "補完するものがありません", pt: "Nada para completar", zh: "没有可补全的内容"), None),
            }
            return;
        }
        let items = self.completions();
        let Some(t) = self.tab_mut() else { return };
        match items.len() {
            0 => cx.toast(t!("Нечего дополнять", "Nothing to complete", ja: "補完するものがありません", pt: "Nada para completar", zh: "没有可补全的内容"), None),
            1 => t.composer.set(&items[0].value),
            _ => {
                // what all the rows begin with is filled in at once, as a shell does, and the popup lists the rest
                let prefix = complete::common_prefix(&items);
                if prefix.len() > t.composer.text().len() {
                    t.composer.set(&prefix);
                }
                t.composer.show(items);
            }
        }
    }

    /// Sends a line to the shell. A line of nothing sends nothing; with a block selected, Enter on an empty line runs that block again.
    pub fn submit(&mut self, line: &str, cx: &mut Cx) {
        let cmd = clean(line);
        let be = Arc::clone(&self.be);
        let Some(tab) = self.tab_mut() else { return };
        if !tab.ready() {
            return;
        }
        if cmd.is_empty() {
            if let Some(key) = tab.flow.sel {
                self.run_again(key, cx);
            }
            return;
        }
        tab.composer.remember(&cmd);
        tab.composer.clear();
        if let Some(own) = help::own(&cmd) {
            // the terminal answers these itself: nothing goes to the shell
            tab.flow.sel = None;
            be.remember(&cmd);
            match own {
                Own::Help => {
                    let anchor = tab.blocks.last().map_or(0, |b| b.prompt);
                    let lines = Arc::new(help::lines(usize::from(tab.size.0)));
                    let (cwd, branch) = (tab.cwd.clone().unwrap_or_default(), tab.branch.clone());
                    tab.flow.local.push(Local { anchor, command: cmd, lines, cwd, branch, at: be.local_time() });
                    tab.flow.follow = true;
                }
                Own::Clear => self.clear_screen(cx),
            }
            cx.invalidate();
            return;
        }
        tab.flow.sent(&cmd);
        tab.flow.sel = None;
        tab.typed();
        tab.write(format!("{cmd}\r").as_bytes());
        be.remember(&cmd);
        cx.invalidate();
    }

    /// Ctrl+C or the copy shortcut in the block view: the text selected in the output, else the composer's selection, else the selected
    /// block's output.
    pub fn copy_composed(&mut self, cx: &mut Cx) -> bool {
        if self.copy_picked(cx) {
            return true;
        }
        let Some(t) = self.tab() else { return false };
        let sel = t.composer.tf.selected_text().to_owned();
        if !sel.is_empty() {
            self.be.set_clipboard(&sel);
            cx.toast(t!("Скопировано", "Copied", ja: "コピーしました", pt: "Copiado", zh: "已复制"), None);
            return true;
        }
        match t.flow.sel {
            Some(key) => {
                self.block_command(key, 1, cx);
                true
            }
            None => false,
        }
    }

    /// The clipboard goes into the composer (on one line), or to the program that runs (as a bracketed paste when it asked for one).
    pub fn paste_composed(&mut self, cx: &mut Cx) {
        let Some(text) = self.be.clipboard().filter(|t| !t.is_empty()) else { return };
        let Some(t) = self.tab_mut() else { return };
        if t.ready() {
            t.composer.pasted(&text);
            self.composer_changed();
        } else if t.running().is_some() {
            let bracketed = t.term.lock().unwrap_or_else(|e| e.into_inner()).bracketed_paste();
            t.takeover = true;
            t.typed();
            t.write(&crate::keys::paste(&text, bracketed));
        }
        cx.invalidate();
    }

    /// The byte of the composer's text that the cell under `x` is the start of (or the end of the text).
    fn byte_at(&self, x: f32) -> usize {
        let Some(t) = self.tab() else { return 0 };
        let col = ((x - self.geo.input.x) / self.geo.bcell.0.max(1.0) + 0.5).floor().max(0.0) as usize + self.geo.input_off;
        let (mut at, text) = (0usize, t.composer.text());
        for (i, ch) in text.char_indices() {
            let w = unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0);
            if at + w > col {
                return i;
            }
            at += w;
        }
        text.len()
    }

    /// The pointer went down on the input line: the caret goes there (Shift extends the selection).
    pub fn input_down(&mut self, x: f32, shift: bool) {
        let at = self.byte_at(x);
        if let Some(t) = self.tab_mut() {
            t.composer.tf.place(at, shift);
        }
    }

    /// The pointer moved with the button held that went down on the input line: the selection follows it.
    pub fn input_drag(&mut self, x: f32) {
        let at = self.byte_at(x);
        if let Some(t) = self.tab_mut() {
            t.composer.tf.place(at, true);
        }
    }

    /// A row of the popup was clicked: a completion fills the line, a history entry runs.
    pub fn pick_row(&mut self, i: usize, cx: &mut Cx) {
        let Some(t) = self.tab_mut() else { return };
        let Some(p) = t.composer.pop.take() else { return };
        let Some(it) = p.shown().get(i).cloned() else { return };
        match p.kind {
            PopKind::History => self.submit(&it.value, cx),
            PopKind::Completions => t.composer.set(&it.value),
        }
        cx.invalidate();
    }

    /// A starter chip of the welcome state: the command runs.
    pub fn starter(&mut self, text: &str, cx: &mut Cx) {
        self.submit(text, cx);
    }

    // -----------------------------------------------------------------------------------------------------------------
    // the blocks

    /// Ctrl+L: the blocks are cleared away (the shell and its history are not touched).
    pub fn clear_screen(&mut self, cx: &mut Cx) {
        if let Some(t) = self.tab_mut() {
            t.flow.clear(&t.blocks);
            t.flow.follow = true;
        }
        cx.invalidate();
    }

    /// Ctrl+Up / Ctrl+Down: another block is selected, and brought into view.
    pub fn select_block(&mut self, d: i8, cx: &mut Cx) {
        let rows = self.rows_now();
        if let Some(t) = self.tab_mut() {
            t.flow.reveal = t.flow.select_step(&rows, d);
            t.flow.follow = false;
        }
        cx.invalidate();
    }

    /// A click on a block: it is selected, or let go of when it was.
    pub fn click_block(&mut self, key: u64, cx: &mut Cx) {
        if let Some(t) = self.tab_mut() {
            t.flow.sel = if t.flow.sel == Some(key) { None } else { Some(key) };
        }
        cx.invalidate();
    }

    /// One of the block's buttons: 0 copies the command, 1 the output, 2 runs it again.
    pub fn block_command(&mut self, key: u64, which: usize, cx: &mut Cx) {
        match which {
            0 => {
                let cmd = self.command_of(key);
                if let Some(c) = cmd {
                    self.be.set_clipboard(&c);
                    cx.toast(t!("Команда скопирована", "Command copied", ja: "コマンドをコピーしました", pt: "Comando copiado", zh: "命令已复制"), None);
                }
            }
            1 => {
                if let Some(text) = self.output_of(key) {
                    let n = text.lines().count();
                    self.be.set_clipboard(&text);
                    cx.toast(tf!("Вывод скопирован \u{b7} {} строк", "Output copied \u{b7} {} lines", ja: "出力をコピーしました \u{b7} {} 行", pt: "Saída copiada \u{b7} {} linhas", zh: "输出已复制 \u{b7} {} 行", n), None);
                }
            }
            _ => self.run_again(key, cx),
        }
    }

    /// The command of block `key`, as it is shown.
    fn command_of(&self, key: u64) -> Option<String> {
        self.rows_now().into_iter().find(|r| r.key == key).map(|r| r.command)
    }

    /// Sends block `key`'s command again, when the shell waits for one.
    pub fn run_again(&mut self, key: u64, cx: &mut Cx) {
        let Some(cmd) = self.command_of(key) else { return };
        if self.tab().is_some_and(|t| t.ready()) {
            self.submit(&cmd, cx);
        } else {
            cx.toast(t!("Дождитесь завершения выполняющейся команды", "Wait for the running command to finish", ja: "実行中のコマンドが終了するまでお待ちください", pt: "Aguarde o comando em execução terminar", zh: "请等待正在运行的命令完成"), None);
        }
    }

    /// "Show N more lines" / "Show less".
    pub fn toggle_block(&mut self, key: u64, cx: &mut Cx) {
        if let Some(m) = self.tab_mut().and_then(|t| t.flow.row_meta_mut(key)) {
            m.open = !m.open;
        }
        cx.invalidate();
    }

    /// The menu of a block (a right click on it).
    pub fn block_menu(&mut self, key: u64, at: Rect, cx: &mut Cx) {
        let rows = self.rows_now();
        let Some(row) = rows.iter().find(|r| r.key == key) else { return };
        let (_, hidden) = row.shown();
        // the block the menu is about is the selected one while it is open, as a row of a list is
        if let Some(t) = self.tab_mut() {
            t.flow.sel = Some(key);
        }
        let mut items: Vec<MenuItem> = menu().into_iter().map(|(label, icon)| MenuItem::new(label).icon(icon)).collect();
        if row.collapsible() {
            items.push(MenuItem::sep());
            let label = if hidden > 0 {
                tf!("Показать ещё {} строк", "Show {} more lines", ja: "残り {} 行を表示", pt: "Mostrar mais {} linhas", zh: "显示其余 {} 行", hidden)
            } else {
                t!("Свернуть", "Show less", ja: "折りたたむ", pt: "Mostrar menos", zh: "收起").to_owned()
            };
            items.push(MenuItem::new(label).icon("M6 9l6 6 6-6"));
        }
        self.menu_key = Some(key);
        cx.menu(TAG_BLOCK, items, at);
    }

    /// A row of the block menu was chosen.
    pub fn block_menu_choice(&mut self, choice: usize, cx: &mut Cx) {
        let Some(key) = self.menu_key.take() else { return };
        if choice < 3 {
            self.block_command(key, choice, cx);
        } else {
            self.toggle_block(key, cx);
        }
    }

    // -----------------------------------------------------------------------------------------------------------------
    // scrolling

    /// Whether a scroll area has been brought to its end (the view then follows what comes).
    pub(super) fn at_end(s: &winrust_ui::widgets::scroll_model::Scroll) -> bool {
        s.target() >= s.content() - s.view() - 2.0
    }

    /// The wheel over the block view scrolls the blocks, the running one's output included; only a program that has the keys and asked
    /// for mouse reports (Shift not held) gets it, as wheel buttons at the cell of its screen under the pointer, when the pointer is on
    /// its output.
    pub fn flow_wheel(&mut self, x: f32, y: f32, dy: f32, shift: bool, cx: &mut Cx) {
        if self.program_mouse(shift)
            && let Some((row, col)) = self.program_cell(x, y)
        {
            let sgr = self.tab().is_some_and(|t| t.term.lock().unwrap_or_else(|e| e.into_inner()).sgr_mouse());
            let button = if dy > 0.0 { 64 } else { 65 };
            if let (Some(bytes), Some(t)) = (input::mouse_report(button, true, false, input::Held { alt: cx.alt, ..input::Held::default() }, row, col, sgr), self.tab()) {
                for _ in 0..dy.abs().ceil().max(1.0) as u32 {
                    t.write(&bytes);
                }
            }
            return;
        }
        let (lh, now) = (self.geo.bcell.1, winrust_ui::anim::now_ms());
        if let Some(t) = self.tab_mut()
            && scroll::wheel(&mut t.flow.scroll, Some((x, y)), dy, lh, now)
        {
            t.flow.follow = Self::at_end(&t.flow.scroll);
        }
        cx.invalidate();
    }

    /// The row and the column of the running program's screen under a point of the block view, when the point is on the output of
    /// that program's block as the last frame drew it and the program has the keys. A line of it that went to the history is on no
    /// row of the screen any more: `None`.
    fn program_cell(&self, x: f32, y: f32) -> Option<(usize, usize)> {
        let t = self.tab().filter(|t| t.takeover)?;
        let key = t.blocks.last().filter(|b| b.running())?.prompt;
        let i = self.geo.keys.iter().position(|k| *k == key)?;
        let area = self.geo.outs.get(i).copied().flatten()?;
        let (cw, ch) = (self.geo.bcell.0.max(1.0), self.geo.bcell.1.max(1.0));
        if x < area.r.x || x >= area.r.x + area.r.w || y < area.r.y || y >= area.r.y + area.lines as f32 * ch {
            return None;
        }
        let line = area.first + ((y - area.r.y) / ch) as u64;
        let term = t.term.lock().unwrap_or_else(|e| e.into_inner());
        let (cols, rows) = (term.grid().cols(), term.grid().rows());
        let row = line.checked_sub(term.end_line().saturating_sub(rows as u64))? as usize;
        Some((row.min(rows - 1), (((x - area.r.x) / cw) as usize).min(cols - 1)))
    }

    pub fn flow_page(&mut self, d: i8, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if let Some(t) = self.tab_mut() {
            if d < 0 { t.flow.scroll.page_up(now) } else { t.flow.scroll.page_down(now) }
            t.flow.follow = Self::at_end(&t.flow.scroll);
        }
        cx.invalidate();
    }

    pub fn flow_edge(&mut self, top: bool, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if let Some(t) = self.tab_mut() {
            t.flow.scroll.scroll_to(if top { 0.0 } else { f32::MAX / 4.0 }, now);
            t.flow.follow = !top;
        }
        cx.invalidate();
    }
}
