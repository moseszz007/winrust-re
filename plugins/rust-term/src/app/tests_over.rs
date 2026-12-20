//! The command palette and the shell picker without a window: they open, take every key, narrow, run what is picked and close.
use winrust_common::{t, tf};
use winrust_ui::core::App;
use winrust_ui::frame::{Button, Cx};

use super::actions::Action;
use super::draw::ID_COMMANDS;
use super::input::*;
use super::over::{ID_OVER_BACK, Over};
use super::paint_palette::ID_PAL_ROW;
use super::picker::ID_PICK_ROW;
use super::tests::{REPO, T, toasts};

fn ready() -> T {
    let mut w = T::blocks();
    w.prompt(REPO);
    w
}

/// The labels the palette shows now, in its order.
fn labels(w: &T) -> Vec<String> {
    let (all, shown) = w.t.palette_rows();
    shown.iter().map(|&(i, _)| all[i].label.clone()).collect()
}

#[test]
fn ctrl_shift_p_opens_the_palette_with_the_designs_commands_first() {
    let mut w = ready();
    assert!(w.key('P' as u32, true, true));
    assert!(matches!(w.t.over, Some(Over::Palette(_))));
    assert_eq!(
        &labels(&w)[..9],
        [
            t!("Новая вкладка", "New tab", ja: "新しいタブ", pt: "Nova aba", zh: "新建标签页"),
            t!("Разделить панель вправо", "Split pane right", ja: "ペインを右に分割", pt: "Dividir painel à direita", zh: "向右拆分窗格"),
            t!("Найти в выводе", "Find in output", ja: "出力を検索", pt: "Localizar na saída", zh: "在输出中查找"),
            t!("Очистить экран", "Clear the screen", ja: "画面をクリア", pt: "Limpar a tela", zh: "清除屏幕"),
            t!("Поиск по истории", "Search history", ja: "履歴を検索", pt: "Pesquisar histórico", zh: "搜索历史记录"),
            t!("Увеличить текст", "Bigger text", ja: "文字を大きく", pt: "Aumentar texto", zh: "放大文字"),
            t!("Уменьшить текст", "Smaller text", ja: "文字を小さく", pt: "Diminuir texto", zh: "缩小文字"),
            t!("Закрыть панель", "Close pane", ja: "ペインを閉じる", pt: "Fechar painel", zh: "关闭窗格"),
            t!("Новая вкладка: PowerShell 7", "New tab: PowerShell 7", ja: "新しいタブ: PowerShell 7", pt: "Nova aba: PowerShell 7", zh: "新建标签页：PowerShell 7"),
        ]
    );
    assert!(w.key('P' as u32, true, true), "the same keys close it");
    assert!(w.t.over.is_none());
}

#[test]
fn what_is_typed_narrows_the_list_and_enter_runs_the_first_row() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    w.t.type_text(t!("разделить", "split", ja: "分割", pt: "dividir", zh: "拆分"), &mut Cx::default());
    assert_eq!(labels(&w), [t!("Разделить панель вправо", "Split pane right", ja: "ペインを右に分割", pt: "Dividir painel à direita", zh: "向右拆分窗格")]);
    assert!(w.t.tabs[0].composer.is_empty(), "the composer does not get what is typed");
    assert!(w.key(VK_RETURN, false, false));
    assert!(w.t.over.is_none());
    assert_eq!(w.t.tabs[0].panes.len(), 2);
}

#[test]
fn the_arrows_wrap_round_and_escape_closes_without_running_anything() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    let n = labels(&w).len();
    assert!(w.key(VK_UP, false, false));
    let Some(Over::Palette(p)) = &w.t.over else { panic!() };
    assert_eq!(p.sel, n - 1, "up from the first row is the last");
    assert!(w.key(VK_ESCAPE, false, false));
    assert!(w.t.over.is_none() && w.t.tabs.len() == 1);
    assert!(w.written(0).is_empty(), "no key reached the shell");
}

#[test]
fn find_from_the_palette_gives_the_find_bar_the_keys() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    w.t.type_text(t!("найти", "find", ja: "検索", pt: "localizar", zh: "查找"), &mut Cx::default());
    w.key(VK_RETURN, false, false);
    assert!(w.t.over.is_none() && w.t.finding());
}

#[test]
fn a_shell_made_the_default_opens_new_tabs_and_is_not_offered_again() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    assert!(!labels(&w).contains(&tf!("Сделать оболочкой по умолчанию: {}", "Make default: {}", ja: "既定に設定: {}", pt: "Tornar padrão: {}", zh: "设为默认：{}", "PowerShell 7")), "it is the default already");
    w.t.type_text(t!("по умолчанию: command", "default: command", ja: "既定: command", pt: "padrão: command", zh: "默认: command"), &mut Cx::default());
    let mut cx = Cx::default();
    w.t.press(VK_RETURN, false, false, false, &mut cx);
    assert_eq!(toasts(&cx), [tf!("{} открывается в новых вкладках", "{} opens in new tabs", ja: "{} が新しいタブで開きます", pt: "{} abre em novas abas", zh: "{} 将在新标签页中打开", "Command Prompt")]);
    w.t.run(Action::NewTab(None), &mut Cx::default());
    assert_eq!(w.t.tabs[1].profile.short, "cmd");
}

#[test]
fn a_click_on_a_row_runs_it_and_a_click_outside_closes() {
    let mut w = ready();
    let mut cx = Cx::default();
    w.t.click(ID_COMMANDS, Button::Left, 0.0, 0.0, &mut cx);
    assert!(matches!(w.t.over, Some(Over::Palette(_))), "the caption's Commands opens it");
    w.t.down(ID_OVER_BACK, Button::Left, 5.0, 300.0, &mut cx);
    assert!(w.t.over.is_none());
    w.t.run(Action::Palette, &mut cx);
    w.t.down(ID_PAL_ROW + 1, Button::Left, 600.0, 200.0, &mut cx);
    assert!(w.t.over.is_none() && w.t.tabs[0].panes.len() == 2, "the second row splits the pane");
}

#[test]
fn the_list_offers_what_the_window_can_do_now() {
    let mut w = ready();
    w.t.run(Action::Palette, &mut Cx::default());
    let l = labels(&w);
    let next_pane = t!("Следующая панель", "Next pane", ja: "次のペイン", pt: "Próximo painel", zh: "下一个窗格");
    let start_again = t!("Запустить оболочку снова", "Start the shell again", ja: "シェルを再起動", pt: "Iniciar o shell novamente", zh: "重新启动 shell");
    let next_tab = t!("Следующая вкладка", "Next tab", ja: "次のタブ", pt: "Próxima aba", zh: "下一个标签页");
    assert!(!l.iter().any(|s| s == next_pane || s == start_again || s == next_tab));
    w.t.over = None;
    w.t.run(Action::Split, &mut Cx::default());
    w.t.open_tab(None, None, &mut Cx::default());
    w.t.go_tab(0, &mut Cx::default());
    w.t.run(Action::Palette, &mut Cx::default());
    let l = labels(&w);
    assert!(l.iter().any(|s| s == next_pane) && l.iter().any(|s| s == next_tab));
}

#[test]
fn the_picker_opens_a_tab_with_the_shell_picked_and_its_last_row_splits() {
    let mut w = ready();
    let mut cx = Cx::default();
    w.t.open_picker(&mut cx);
    assert!(matches!(w.t.over, Some(Over::Picker(_))));
    // down twice from nothing selected: the second shell
    w.key(VK_DOWN, false, false);
    w.key(VK_DOWN, false, false);
    w.key(VK_RETURN, false, false);
    assert!(w.t.over.is_none());
    assert_eq!((w.t.tabs.len(), w.t.tabs[1].profile.short.as_str()), (2, "powershell"));
    w.t.go_tab(0, &mut cx);
    w.t.open_picker(&mut cx);
    let split_row = w.t.profiles.len();
    w.t.down(ID_PICK_ROW + split_row as i32, Button::Left, 300.0, 280.0, &mut cx);
    assert_eq!(w.t.tabs[0].panes.len(), 2);
    w.t.open_picker(&mut cx);
    w.key(VK_ESCAPE, false, false);
    assert!(w.t.over.is_none());
}
