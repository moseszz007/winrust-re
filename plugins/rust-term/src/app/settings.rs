//! The terminal's settings, in the sections of the design's preview panel (Theme, Session, Typing, Overlays, Text size, Window), kept in a
//! plain text file of `key=value` lines (`%APPDATA%\WinRust\rs-term.txt`, through the backend) and applied the moment they change. The
//! keys that already changed some of them (the text size, the default shell) change the setting itself.
use winrust_common::{style, t};
use winrust_ui::frame::Cx;

use super::model::{DEFAULT_PX, MAX_PX, MIN_PX, Terminal};
use super::over::Over;
use super::pane::Pane;

/// Light or dark: the suite's choice (the bar's Appearance, or Windows'), or one of its own for this window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Dark,
    Light,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::System, Theme::Dark, Theme::Light];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }

    /// What its chip and its palette entry say.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Theme::System => t!("Системная", "System", ja: "システム", pt: "Sistema", zh: "系统"),
            Theme::Dark => t!("Тёмная", "Dark", ja: "ダーク", pt: "Escuro", zh: "深色"),
            Theme::Light => t!("Светлая", "Light", ja: "ライト", pt: "Claro", zh: "浅色"),
        }
    }
}

/// The switches of the settings, by the name the file and the chips know them by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// The grey rest of a command from the history after the caret.
    Ghost,
    /// "Did you mean" under a mistyped command.
    DidYouMean,
    /// The caret blinks for a while after a key.
    Blink,
    /// The small hint at the right of the composer ("Tab completes · ↑ history").
    Hints,
    /// The palette darkens the window behind it.
    Dim,
    /// Find tells capitals from small letters.
    FindCase,
    /// A new tab opens where the current one is (or else in the home folder).
    Here,
    /// A shell that exits without an error closes its pane.
    ExitCloses,
    /// Closing the window while commands run asks first.
    ConfirmClose,
}

impl Flag {
    pub const ALL: [Flag; 9] = [Flag::Ghost, Flag::DidYouMean, Flag::Blink, Flag::Hints, Flag::Dim, Flag::FindCase, Flag::Here, Flag::ExitCloses, Flag::ConfirmClose];

    /// Its key in the file.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Flag::Ghost => "history-suggestions",
            Flag::DidYouMean => "did-you-mean",
            Flag::Blink => "caret-blinks",
            Flag::Hints => "input-hints",
            Flag::Dim => "dim-behind-palette",
            Flag::FindCase => "find-match-case",
            Flag::Here => "new-tabs-here",
            Flag::ExitCloses => "exit-closes-pane",
            Flag::ConfirmClose => "confirm-close",
        }
    }

    /// What its chip says.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Flag::Ghost => t!("Подсказки из истории", "Suggestions from history", ja: "履歴からの候補", pt: "Sugestões do histórico", zh: "历史记录建议"),
            Flag::DidYouMean => t!("Возможно, вы имели в виду", "Did you mean", ja: "もしかして", pt: "Você quis dizer", zh: "您的意思是"),
            Flag::Blink => t!("Мигающий курсор", "Blinking caret", ja: "点滅するカーソル", pt: "Cursor piscante", zh: "光标闪烁"),
            Flag::Hints => t!("Подсказки в строке ввода", "Hints in the input line", ja: "入力行のヒント", pt: "Dicas na linha de entrada", zh: "输入行提示"),
            Flag::Dim => t!("Затемнять фон под палитрой", "Dim behind the palette", ja: "パレットの背後を暗くする", pt: "Escurecer atrás da paleta", zh: "调暗命令面板背景"),
            Flag::FindCase => t!("Учитывать регистр при поиске", "Match case in Find", ja: "検索で大文字と小文字を区別", pt: "Diferenciar maiúsculas ao localizar", zh: "查找时区分大小写"),
            Flag::Here => t!("Новые вкладки открываются здесь", "New tabs open here", ja: "新しいタブを現在の場所で開く", pt: "Novas abas abrem aqui", zh: "新标签页在此处打开"),
            Flag::ExitCloses => t!("Выход закрывает панель", "Exit closes the pane", ja: "終了時にペインを閉じる", pt: "Sair fecha o painel", zh: "退出时关闭窗格"),
            Flag::ConfirmClose => t!("Спрашивать перед закрытием выполняющихся команд", "Ask before closing running commands", ja: "実行中のコマンドを閉じる前に確認する", pt: "Perguntar antes de fechar comandos em execução", zh: "关闭正在运行的命令前询问"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub theme: Theme,
    /// The text size, px.
    pub px: f32,
    /// The shell new tabs open with, by its short name (`pwsh`, `cmd`, a distribution); `None` is the first one found.
    pub shell: Option<String>,
    pub ghost: bool,
    pub did_you_mean: bool,
    pub blink: bool,
    pub hints: bool,
    pub dim: bool,
    pub find_case: bool,
    pub here: bool,
    pub exit_closes: bool,
    pub confirm_close: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { theme: Theme::System, px: DEFAULT_PX, shell: None, ghost: true, did_you_mean: true, blink: true, hints: true, dim: true, find_case: false, here: true, exit_closes: true, confirm_close: true }
    }
}

/// The sizes the Text size section offers (the design's 12, 13 and 15 among them).
pub const SIZES: [f32; 6] = [12.0, 13.0, 14.0, 15.0, 16.0, 18.0];

impl Settings {
    #[must_use]
    pub fn flag(&self, f: Flag) -> bool {
        match f {
            Flag::Ghost => self.ghost,
            Flag::DidYouMean => self.did_you_mean,
            Flag::Blink => self.blink,
            Flag::Hints => self.hints,
            Flag::Dim => self.dim,
            Flag::FindCase => self.find_case,
            Flag::Here => self.here,
            Flag::ExitCloses => self.exit_closes,
            Flag::ConfirmClose => self.confirm_close,
        }
    }

    pub fn set_flag(&mut self, f: Flag, on: bool) {
        let v = match f {
            Flag::Ghost => &mut self.ghost,
            Flag::DidYouMean => &mut self.did_you_mean,
            Flag::Blink => &mut self.blink,
            Flag::Hints => &mut self.hints,
            Flag::Dim => &mut self.dim,
            Flag::FindCase => &mut self.find_case,
            Flag::Here => &mut self.here,
            Flag::ExitCloses => &mut self.exit_closes,
            Flag::ConfirmClose => &mut self.confirm_close,
        };
        *v = on;
    }

    /// The file: one `key=value` to a line.
    #[must_use]
    pub fn render(&self) -> String {
        let mut s = format!("theme={}\ntext-size={}\nshell={}\n", self.theme.name(), self.px, self.shell.as_deref().unwrap_or(""));
        for f in Flag::ALL {
            s += &format!("{}={}\n", f.key(), if self.flag(f) { "on" } else { "off" });
        }
        s
    }

    /// The file as it was written (or edited by hand): what is not understood keeps its default.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "theme" => s.theme = Theme::ALL.into_iter().find(|t| t.name().eq_ignore_ascii_case(v)).unwrap_or_default(),
                "text-size" => s.px = v.parse::<f32>().ok().filter(|p| p.is_finite()).map_or(DEFAULT_PX, |p| p.clamp(MIN_PX, MAX_PX).round()),
                "shell" => s.shell = (!v.is_empty()).then(|| v.to_owned()),
                _ => {
                    if let Some(f) = Flag::ALL.into_iter().find(|f| f.key() == k) {
                        s.set_flag(f, matches!(v, "on" | "1" | "true" | "yes"));
                    }
                }
            }
        }
        s
    }
}

impl Terminal {
    /// The settings from the file: applied before the first frame.
    pub fn load_settings(&mut self) {
        let s = Settings::parse(&self.be.settings());
        self.apply(s);
    }

    /// The settings take effect: the text size, the default shell, what the panes show; the theme at the next frame.
    pub fn apply(&mut self, s: Settings) {
        let was_system = self.settings.theme == Theme::System;
        self.settings = s;
        self.px = self.settings.px;
        if let Some(i) = self.settings.shell.as_deref().and_then(|w| self.profiles.iter().position(|p| p.short.eq_ignore_ascii_case(w))) {
            self.default = i;
        }
        let prefs = (self.settings.ghost, self.settings.did_you_mean);
        for pane in self.tabs.iter_mut().flat_map(|t| t.panes.iter_mut()) {
            prefs_of(pane, prefs);
        }
        if self.settings.theme == Theme::System && !was_system {
            // back to the suite's choice
            style::follow_system();
        }
    }

    /// A pane takes the settings that are its own (a new one, or all of them when they change).
    pub(super) fn pane_prefs(&self, pane: &mut Pane) {
        prefs_of(pane, (self.settings.ghost, self.settings.did_you_mean));
    }

    /// A theme of the window's own wins over the suite's (which the window takes again when Windows or the bar switch): it is set
    /// before each frame, which costs an atomic store.
    pub fn apply_theme(&self) {
        match self.settings.theme {
            Theme::System => {}
            Theme::Dark => {
                style::set_light(false);
            }
            Theme::Light => {
                style::set_light(true);
            }
        }
    }

    /// A setting changed: it is applied and written down.
    pub fn change(&mut self, f: impl FnOnce(&mut Settings), cx: &mut Cx) {
        let mut s = self.settings.clone();
        f(&mut s);
        if s == self.settings {
            return;
        }
        self.apply(s);
        self.be.save_settings(&self.settings.render());
        cx.invalidate();
    }

    /// Ctrl+, or the palette's "Settings": the panel opens, or closes when it is open.
    pub fn toggle_settings(&mut self, cx: &mut Cx) {
        self.over = match self.over.take() {
            Some(Over::Settings(_)) => None,
            _ => Some(Over::Settings(super::paint_settings::Panel::default())),
        };
        cx.invalidate();
    }
}

fn prefs_of(pane: &mut Pane, (ghost, did_you_mean): (bool, bool)) {
    pane.composer.suggest = ghost;
    pane.did_you_mean = did_you_mean;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_read_back() {
        let mut s = Settings { theme: Theme::Light, px: 15.0, shell: Some("cmd".into()), ..Settings::default() };
        s.set_flag(Flag::Blink, false);
        s.set_flag(Flag::FindCase, true);
        assert_eq!(Settings::parse(&s.render()), s);
    }

    #[test]
    fn a_file_edited_by_hand_keeps_the_defaults_of_what_it_gets_wrong() {
        let s = Settings::parse("theme=purple\ntext-size=300\nnonsense\ncaret-blinks=off\nshell=\n  dim-behind-palette = off  \n");
        assert_eq!((s.theme, s.px, s.shell.as_deref(), s.blink, s.dim, s.ghost), (Theme::System, MAX_PX, None, false, false, true));
        assert_eq!(Settings::parse(""), Settings::default());
        assert_eq!(Settings::parse("text-size=NaN").px, DEFAULT_PX);
    }
}
