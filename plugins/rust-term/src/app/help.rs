//! The terminal's own `help` (the welcome says "Type help to see what works here"): what to try and the keys of the block view. It is
//! a block the terminal writes itself, not the shell's `help` (which is PowerShell's manual and its pager); its lines are made by the
//! terminal's own parser from text with colours, so they are cells as any output is.
use winrust_common::t;

use crate::vt::grid::Cell;
use crate::vt::term::Term;

/// The commands to try, each with what it does.
fn try_rows() -> [(&'static str, &'static str); 6] {
    [
        ("ls", t!("список этой папки", "list this folder", ja: "このフォルダーの一覧", pt: "listar esta pasta", zh: "列出此文件夹")),
        ("cd <folder>", t!("перейти в папку (Tab дополняет)", "go to a folder (Tab completes it)", ja: "フォルダーへ移動 (Tab で補完)", pt: "ir para uma pasta (Tab completa)", zh: "转到文件夹（Tab 补全）")),
        ("cat <file>", t!("показать файл", "show a file", ja: "ファイルを表示", pt: "mostrar um arquivo", zh: "显示文件")),
        ("git status", t!("что изменилось в репозитории", "what changed in the repository", ja: "リポジトリの変更内容", pt: "o que mudou no repositório", zh: "仓库中的更改")),
        ("ping <host>", t!("проверить сеть (Ctrl+C останавливает)", "check the network (Ctrl+C stops it)", ja: "ネットワークを確認 (Ctrl+C で停止)", pt: "verificar a rede (Ctrl+C interrompe)", zh: "检查网络（Ctrl+C 停止）")),
        ("clear", t!("очистить блоки", "clear the blocks", ja: "ブロックをクリア", pt: "limpar os blocos", zh: "清除块")),
    ]
}

/// The keys of the block view, each with what it does.
fn key_rows() -> [(&'static str, &'static str); 9] {
    [
        ("Tab", t!("дополнить команду или путь", "complete a command or a path", ja: "コマンドやパスを補完", pt: "completar um comando ou caminho", zh: "补全命令或路径")),
        ("\u{2191} \u{2193}", t!("команды, которые вы запускали раньше", "the commands you ran before", ja: "以前に実行したコマンド", pt: "os comandos executados anteriormente", zh: "您之前运行过的命令")),
        ("\u{2192}", t!("принять серую подсказку", "take the grey suggestion", ja: "グレーの候補を採用", pt: "aceitar a sugestão cinza", zh: "接受灰色建议")),
        ("Ctrl+R", t!("поиск по выполненным командам", "search what you ran", ja: "実行したコマンドを検索", pt: "pesquisar o que você executou", zh: "搜索已运行过的命令")),
        ("Ctrl+\u{2191} \u{2193}", t!("выбрать блок; Enter запускает его снова", "select a block; Enter runs it again", ja: "ブロックを選択; Enter で再実行", pt: "selecionar um bloco; Enter executa novamente", zh: "选择块；Enter 再次运行")),
        ("Ctrl+Shift+P", t!("всё, что умеет окно", "everything the window can do", ja: "ウィンドウでできるすべてのこと", pt: "tudo o que a janela pode fazer", zh: "窗口可执行的所有操作")),
        ("Ctrl+F", t!("найти в выводе", "find in the output", ja: "出力内を検索", pt: "localizar na saída", zh: "在输出中查找")),
        ("Ctrl+L", t!("очистить блоки", "clear the blocks", ja: "ブロックをクリア", pt: "limpar os blocos", zh: "清除块")),
        ("Ctrl+C", t!("остановить выполняющееся", "stop what runs", ja: "実行中のものを停止", pt: "interromper o que está em execução", zh: "停止正在运行的内容")),
    ]
}

/// Whether a line typed in the composer is one the terminal answers itself rather than the shell: `help`, and `clear` / `cls`, which
/// clear the blocks (the shell's own clearing would only clear a screen that is not shown).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Own {
    Help,
    Clear,
}

#[must_use]
pub fn own(cmd: &str) -> Option<Own> {
    match cmd.trim().to_ascii_lowercase().as_str() {
        "help" | "?" => Some(Own::Help),
        "clear" | "cls" => Some(Own::Clear),
        _ => None,
    }
}

/// The text of the help with its colours: a grey heading, the commands in cyan, what they do in grey.
fn text() -> String {
    let mut s = String::new();
    let (try_rows, key_rows) = (try_rows(), key_rows());
    for (title, rows) in [
        (t!("Попробуйте:", "Try these:", ja: "お試しください:", pt: "Experimente:", zh: "试试这些："), &try_rows[..]),
        (t!("Клавиши:", "Keys:", ja: "キー:", pt: "Teclas:", zh: "快捷键："), &key_rows[..]),
    ] {
        s += &format!("\x1b[90m{title}\x1b[0m\r\n");
        for (k, v) in rows {
            let pad = 16usize.saturating_sub(unicode_width::UnicodeWidthStr::width(*k));
            s += &format!("  \x1b[1;36m{k}\x1b[0m{}\x1b[90m{v}\x1b[0m\r\n", " ".repeat(pad));
        }
    }
    s
}

/// The lines of the help as cells, `cols` wide.
#[must_use]
pub fn lines(cols: usize) -> Vec<Vec<Cell>> {
    let n = try_rows().len() + key_rows().len() + 2;
    let mut t = Term::new(cols.max(40), n + 1);
    t.feed(text().as_bytes());
    (t.first_line()..t.first_line() + n as u64).filter_map(|l| t.line(l).map(<[Cell]>::to_vec)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_text(cells: &[Cell]) -> String {
        cells.iter().filter(|c| c.width > 0).map(|c| c.ch).collect::<String>().trim_end().to_owned()
    }

    #[test]
    fn help_and_clear_are_the_terminal_s_own_and_nothing_else_is() {
        assert_eq!(own("help"), Some(Own::Help));
        assert_eq!(own(" HELP "), Some(Own::Help));
        assert_eq!(own("cls"), Some(Own::Clear));
        assert_eq!(own("clear"), Some(Own::Clear));
        assert_eq!(own("help cd"), None, "the shell's help about a command is the shell's");
        assert_eq!(own("Get-Help"), None);
    }

    #[test]
    fn the_help_is_lines_of_coloured_cells() {
        let l = lines(100);
        assert_eq!(line_text(&l[0]), t!("Попробуйте:", "Try these:", ja: "お試しください:", pt: "Experimente:", zh: "试试这些："));
        assert!(line_text(&l[1]).starts_with("  ls") && line_text(&l[1]).ends_with(t!("список этой папки", "list this folder", ja: "このフォルダーの一覧", pt: "listar esta pasta", zh: "列出此文件夹")));
        assert_eq!(l[1][2].pen.fg, crate::vt::grid::Color::Indexed(6), "a command is cyan");
        assert!(l.iter().any(|x| line_text(x).contains("Ctrl+R")));
    }
}
