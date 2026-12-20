//! The command palette (the design's `.pal`: Ctrl+Shift+P or the caption's "Commands"): everything the window can do in one list that
//! narrows as a command's name is typed, each with the keys that do the same. The arrows and Enter, or the pointer, run one; Esc closes
//! it. The list is made from the window as it is (its shells, whether the tab is divided, whether the shell ended), so it never offers
//! what cannot be done.
use std::sync::Arc;

use winrust_common::{t, tf};
use winrust_ui::frame::{Cx, Mods};
use winrust_ui::widgets::field_model::{Ev, TextField};

use super::actions::Action;
use super::input::{VK_DOWN, VK_ESCAPE, VK_NEXT, VK_PRIOR, VK_RETURN, VK_UP};
use super::model::{BeClip, Terminal};
use super::over::Over;
use super::settings::Theme;

/// How many rows the list shows at once (the design's `max-height: 340px` of rows 36 tall).
pub const ROWS: usize = 9;

const PLUS: &str = "M12 5v14M5 12h14";
const SPLIT: &str = "M4 5h16v14H4zM12 5v14";
const GLASS: &str = "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4";
const BIN: &str = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13";
const CLOCK: &str = "M12 7v5l3 2M4 12a8 8 0 1 0 2.3-5.7M4 4v4h4";
const BIGGER: &str = "M4 20l6-16 6 16M6.5 14h7M19 8v6M16 11h6";
const SMALLER: &str = "M4 20l6-16 6 16M6.5 14h7M16 11h6";
const LETTER: &str = "M4 20l6-16 6 16M6.5 14h7";
const CLOSE: &str = "M6 6l12 12M18 6L6 18";
const SHELL: &str = "M5 7l5 5-5 5M12 17h7";
const STAR: &str = "M12 3l2.6 5.6 6.1.7-4.5 4.2 1.2 6L12 16.8 6.6 19.5l1.2-6L3.3 9.3l6.1-.7z";
const COPY: &str = "M9 9h11v11H9zM5 15V4h11";
const PASTE: &str = "M8 4h8v3H8zM6 6H5v15h14V6h-1";
const RIGHT: &str = "M5 12h14M13 6l6 6-6 6";
const LEFT: &str = "M19 12H5M11 6l-6 6 6 6";
const AGAIN: &str = "M20 12a8 8 0 1 1-2.5-5.8M20 4v5h-5";
const GEAR: &str = "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z";
const SUN: &str = "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10zM12 1v2M12 21v2M4.2 4.2l1.4 1.4M18.4 18.4l1.4 1.4M1 12h2M21 12h2M4.2 19.8l1.4-1.4M18.4 5.6l1.4-1.4";
const MOON: &str = "M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z";

/// A command of the palette: what it says, its keys, its icon, what it does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    pub kbd: String,
    pub icon: &'static str,
    pub action: Action,
}

impl Entry {
    fn new(label: impl Into<String>, icon: &'static str, action: Action) -> Self {
        Self { label: label.into(), kbd: action.hint(), icon, action }
    }
}

#[derive(Default)]
pub struct Palette {
    pub tf: TextField,
    /// The selected row, an index into what the text leaves.
    pub sel: usize,
    /// The first row shown: the list scrolls to keep the selected one in view.
    pub top: usize,
    /// The row the pointer was over at the last frame: moving onto a row selects it (the design's `onMouseEnter`), a pointer that
    /// rests does not take the selection back from the keys.
    pub hovered: Option<usize>,
}

/// The entries `query` leaves (any case, anywhere in the name), in the list's order: their index and the character the text starts
/// at in the name.
#[must_use]
pub fn matches(all: &[Entry], query: &str) -> Vec<(usize, Option<usize>)> {
    let q = query.trim().to_lowercase();
    all.iter()
        .enumerate()
        .filter_map(|(i, e)| {
            if q.is_empty() {
                return Some((i, None));
            }
            let low = e.label.to_lowercase();
            low.find(&q).map(|b| (i, Some(low[..b].chars().count())))
        })
        .collect()
}

impl Palette {
    #[must_use]
    pub fn query(&self) -> &str {
        &self.tf.text
    }

    /// The selection `d` rows on in a list of `n` (it wraps round, as the design's does), kept in view.
    pub fn step(&mut self, d: i64, n: usize) {
        if n == 0 {
            self.sel = 0;
            return;
        }
        self.sel = (self.sel as i64 + d).rem_euclid(n as i64) as usize;
        self.keep(n);
    }

    /// The first row shown is moved as little as it takes for the selected one to be in view.
    pub fn keep(&mut self, n: usize) {
        self.sel = self.sel.min(n.saturating_sub(1));
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + ROWS {
            self.top = self.sel + 1 - ROWS;
        }
        self.top = self.top.min(n.saturating_sub(ROWS));
    }
}

/// The palette's commands as the window is now: the design's list first (the tab's commands, the text size, a new tab with each shell,
/// each shell as the default), then the rest of what the window does.
#[must_use]
pub fn entries(t: &Terminal) -> Vec<Entry> {
    let mut out = vec![
        Entry::new(t!("Новая вкладка", "New tab", ja: "新しいタブ", pt: "Nova aba", zh: "新建标签页"), PLUS, Action::NewTab(None)),
        Entry::new(t!("Разделить панель вправо", "Split pane right", ja: "ペインを右に分割", pt: "Dividir painel à direita", zh: "向右拆分窗格"), SPLIT, Action::Split),
        Entry::new(t!("Найти в выводе", "Find in output", ja: "出力を検索", pt: "Localizar na saída", zh: "在输出中查找"), GLASS, Action::Find),
        Entry::new(t!("Очистить экран", "Clear the screen", ja: "画面をクリア", pt: "Limpar a tela", zh: "清除屏幕"), BIN, Action::ClearScreen),
        Entry::new(t!("Поиск по истории", "Search history", ja: "履歴を検索", pt: "Pesquisar histórico", zh: "搜索历史记录"), CLOCK, Action::SearchHistory),
        Entry::new(t!("Увеличить текст", "Bigger text", ja: "文字を大きく", pt: "Aumentar texto", zh: "放大文字"), BIGGER, Action::Zoom(1)),
        Entry::new(t!("Уменьшить текст", "Smaller text", ja: "文字を小さく", pt: "Diminuir texto", zh: "缩小文字"), SMALLER, Action::Zoom(-1)),
        Entry::new(t!("Закрыть панель", "Close pane", ja: "ペインを閉じる", pt: "Fechar painel", zh: "关闭窗格"), CLOSE, Action::ClosePane),
    ];
    out.extend(t.profiles.iter().enumerate().map(|(i, p)| Entry::new(tf!("Новая вкладка: {}", "New tab: {}", ja: "新しいタブ: {}", pt: "Nova aba: {}", zh: "新建标签页：{}", p.name), SHELL, Action::NewTab(Some(i)))));
    out.extend(t.profiles.iter().enumerate().filter(|(i, _)| *i != t.default).map(|(i, p)| Entry::new(tf!("Сделать оболочкой по умолчанию: {}", "Make default: {}", ja: "既定に設定: {}", pt: "Tornar padrão: {}", zh: "设为默认：{}", p.name), STAR, Action::MakeDefault(i))));
    out.push(Entry::new(t!("Настройки", "Settings", ja: "設定", pt: "Configurações", zh: "设置"), GEAR, Action::Settings));
    out.extend(Theme::ALL.into_iter().filter(|th| *th != t.settings.theme).map(|th| Entry::new(tf!("Тема: {}", "Theme: {}", ja: "テーマ: {}", pt: "Tema: {}", zh: "主题：{}", th.label()), if th == Theme::Light { SUN } else { MOON }, Action::Theme(th))));
    out.push(Entry::new(t!("Сбросить размер текста", "Reset text size", ja: "文字サイズをリセット", pt: "Redefinir tamanho do texto", zh: "重置文字大小"), LETTER, Action::Zoom(0)));
    out.push(Entry::new(t!("Копировать", "Copy", ja: "コピー", pt: "Copiar", zh: "复制"), COPY, Action::Copy));
    out.push(Entry::new(t!("Вставить", "Paste", ja: "貼り付け", pt: "Colar", zh: "粘贴"), PASTE, Action::Paste));
    if t.tabs.get(t.active).is_some_and(super::tab::Tab::split) {
        out.push(Entry::new(t!("Следующая панель", "Next pane", ja: "次のペイン", pt: "Próximo painel", zh: "下一个窗格"), RIGHT, Action::Pane(1)));
        out.push(Entry::new(t!("Предыдущая панель", "Previous pane", ja: "前のペイン", pt: "Painel anterior", zh: "上一个窗格"), LEFT, Action::Pane(-1)));
    }
    if t.tabs.len() > 1 {
        out.push(Entry::new(t!("Следующая вкладка", "Next tab", ja: "次のタブ", pt: "Próxima aba", zh: "下一个标签页"), RIGHT, Action::NextTab));
        out.push(Entry::new(t!("Предыдущая вкладка", "Previous tab", ja: "前のタブ", pt: "Aba anterior", zh: "上一个标签页"), LEFT, Action::PrevTab));
    }
    out.push(Entry::new(t!("Закрыть вкладку", "Close tab", ja: "タブを閉じる", pt: "Fechar aba", zh: "关闭标签页"), CLOSE, Action::CloseTab));
    if t.tab().is_some_and(|p| p.exit.is_some()) {
        out.push(Entry::new(t!("Запустить оболочку снова", "Start the shell again", ja: "シェルを再起動", pt: "Iniciar o shell novamente", zh: "重新启动 shell"), AGAIN, Action::Restart));
    }
    out
}

impl Terminal {
    /// Ctrl+Shift+P, "Commands": the palette opens with the keys, or closes when it is open.
    pub fn toggle_palette(&mut self, cx: &mut Cx) {
        self.over = match self.over.take() {
            Some(Over::Palette(_)) => None,
            _ => Some(Over::Palette(Palette::default())),
        };
        cx.invalidate();
    }

    /// The palette, when it is the open overlay.
    pub fn palette_mut(&mut self) -> Option<&mut Palette> {
        match self.over.as_mut() {
            Some(Over::Palette(p)) => Some(p),
            _ => None,
        }
    }

    /// The entries the palette's text leaves now, and the palette's selection in them.
    #[must_use]
    pub fn palette_rows(&self) -> (Vec<Entry>, Vec<(usize, Option<usize>)>) {
        let all = entries(self);
        let shown = match self.over.as_ref() {
            Some(Over::Palette(p)) => matches(&all, p.query()),
            _ => Vec::new(),
        };
        (all, shown)
    }

    /// A key for the palette: the arrows and the page keys move the selection, Enter runs it, Esc closes, the rest edits the text.
    pub fn palette_key(&mut self, vk: u32, ctrl: bool, shift: bool, alt: bool, cx: &mut Cx) {
        let n = self.palette_rows().1.len();
        let plain = !ctrl && !alt && !shift;
        let be = Arc::clone(&self.be);
        let now = winrust_ui::anim::now_ms();
        let Some(p) = self.palette_mut() else { return };
        match vk {
            VK_ESCAPE if plain => self.over = None,
            VK_DOWN if plain => p.step(1, n),
            VK_UP if plain => p.step(-1, n),
            VK_NEXT if plain => p.step(ROWS as i64 - 1, n),
            VK_PRIOR if plain => p.step(-(ROWS as i64 - 1), n),
            VK_RETURN if !ctrl && !alt => {
                let sel = p.sel;
                self.palette_run(sel, cx);
            }
            _ => {
                if p.tf.key(vk, Mods { ctrl, shift }, alt, now, &mut BeClip(&*be)) == Ev::Edited {
                    // another text: the list narrows and its first row is selected, as in the design
                    p.sel = 0;
                    p.top = 0;
                }
            }
        }
        cx.invalidate();
    }

    /// Text typed into the palette.
    pub fn palette_text(&mut self, s: &str, cx: &mut Cx) {
        let now = winrust_ui::anim::now_ms();
        if let Some(p) = self.palette_mut() {
            p.tf.typed(s, now);
            p.sel = 0;
            p.top = 0;
        }
        cx.invalidate();
    }

    /// Row `row` of what the text leaves is run: the palette closes first, so that what the command opens (the find bar, a new tab)
    /// has the keys.
    pub fn palette_run(&mut self, row: usize, cx: &mut Cx) {
        let (all, shown) = self.palette_rows();
        let Some(&(i, _)) = shown.get(row) else { return };
        self.over = None;
        self.run(all[i].action, cx);
        cx.invalidate();
    }

    /// The shell at `i` opens with new tabs from now on.
    pub fn make_default(&mut self, i: usize, cx: &mut Cx) {
        let Some(p) = self.profiles.get(i).cloned() else { return };
        self.default = i;
        self.change(|s| s.shell = Some(p.short.clone()), cx);
        cx.toast(tf!("{} открывается в новых вкладках", "{} opens in new tabs", ja: "{} が新しいタブで開きます", pt: "{} abre em novas abas", zh: "{} 将在新标签页中打开", p.name), None);
        cx.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<Entry> {
        ["New tab", "Split pane right", "Find in output", "New tab: Command Prompt"].iter().map(|l| Entry::new(*l, PLUS, Action::Find)).collect()
    }

    #[test]
    fn the_text_narrows_the_list_wherever_it_is_in_a_name() {
        assert_eq!(matches(&all(), "").len(), 4);
        assert_eq!(matches(&all(), "TAB"), [(0, Some(4)), (3, Some(4))]);
        assert_eq!(matches(&all(), "pane"), [(1, Some(6))]);
        assert!(matches(&all(), "zz").is_empty());
    }

    #[test]
    fn the_selection_wraps_round_and_the_list_follows_it() {
        let mut p = Palette::default();
        p.step(-1, 20);
        assert_eq!((p.sel, p.top), (19, 11), "up from the first is the last, in view");
        p.step(1, 20);
        assert_eq!((p.sel, p.top), (0, 0));
        p.step(10, 20);
        assert_eq!((p.sel, p.top), (10, 2));
    }
}
