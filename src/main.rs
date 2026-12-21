// WinRust installer (plugin-launcher.exe): a window in the Obsidian design and a command line that install / remove the plugins.
// The plugin exes are embedded (payload.txt, build.rs); `update` takes payload\ next to this exe over them. Needs admin (see app.manifest).
//   main.rs     the plugin table (PLUGINS) and what the window's `Backend` does with it
//   install/    what each plugin changes in the system and how it is undone
//   cli.rs      the command line;  ui/  the window (a winrust-ui app: drawn with Direct2D, tested with no window)
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
#[macro_use]
extern crate winrust_common;
use winrust_common as i18n;
mod cli;
mod install;
mod selection;
mod task;
mod ui;
mod update;
use {cli::*, install::*, selection::*, update::*};
use std::{
    env, fs,
    io::Write,
    mem::{size_of, zeroed},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
    sync::{Arc, Mutex},
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE},
    UI::WindowsAndMessaging::*,
};

pub(crate) use winrust_common::wide;

/// A text in all languages (ru, en, ja, pt, zh) for static tables: `.get()` picks the current one.
#[derive(Clone, Copy)]
struct Tr(&'static str, &'static str, &'static str, &'static str, &'static str);
impl Tr {
    fn get(&self) -> &'static str {
        t!(self.0, self.1, ja: self.2, pt: self.3, zh: self.4)
    }
    /// The text in `l`, whatever language the process is in (the window shows the one its switch is on).
    fn in_lang(&self, l: i18n::Lang) -> &'static str {
        match l {
            i18n::Lang::Ru => self.0,
            i18n::Lang::En => self.1,
            i18n::Lang::Ja => self.2,
            i18n::Lang::Pt => self.3,
            i18n::Lang::Zh => self.4,
        }
    }
}

/// What installs or uninstalls a plugin.
type Action = fn() -> Result<(), String>;

struct Plugin {
    name: &'static str,
    warn: Tr, // shown in a confirmation box before install
    installed: fn() -> bool,
    actions: (Action, Action), // (install, uninstall)
    bulk: bool, // visible in the window and eligible for bulk install; false = command line only
}
const PLUGINS: &[Plugin] = &[
    Plugin {
        name: "rust-search",
        warn: Tr("Служба поиска Windows (WSearch) будет ОТКЛЮЧЕНА, SearchHost.exe заблокирован, строка поиска на панели задач скрыта: поиск в Пуске, Проводнике и Outlook перестанет работать.", "The Windows Search service (WSearch) will be DISABLED, SearchHost.exe blocked and the taskbar search box hidden: search in Start, Explorer and Outlook will stop working.", "Windows Search サービス (WSearch) が無効になり、SearchHost.exe がブロックされ、タスクバーの検索ボックスが非表示になります。スタート、エクスプローラー、Outlook での検索は動作しなくなります。", "O serviço Pesquisa do Windows (WSearch) será DESATIVADO, o SearchHost.exe bloqueado e a caixa de pesquisa da barra de tarefas ocultada: a pesquisa no Iniciar, no Explorer e no Outlook vai parar de funcionar.", "Windows 搜索服务（WSearch）将被停用，SearchHost.exe 被拦截，任务栏搜索框被隐藏：开始菜单、资源管理器和 Outlook 里的搜索将不再可用。"),
        installed: || prog_dir().join("rs.exe").is_file(),
        actions: (install, uninstall),
        bulk: true,
    },
    Plugin {
        name: "rtaskmgr-win32",
        warn: Tr("Стандартный диспетчер задач будет ЗАМЕНЁН: любой запуск taskmgr.exe откроет rtaskmgr-win32.", "The stock Task Manager will be REPLACED: any launch of taskmgr.exe opens rtaskmgr-win32.", "標準のタスク マネージャーが置き換えられます: taskmgr.exe を起動すると rtaskmgr-win32 が開きます。", "O Gerenciador de Tarefas padrão será SUBSTITUÍDO: qualquer execução do taskmgr.exe abre o rtaskmgr-win32.", "系统自带的任务管理器将被替换：任何启动 taskmgr.exe 的操作都会打开 rtaskmgr-win32。"),
        installed: tm_installed,
        actions: (tm_install, tm_uninstall),
        bulk: true,
    },
    Plugin {
        name: "topbar",
        warn: Tr("Панель задач Windows будет СКРЫТА и заменена панелью внизу экрана. Удаление плагина возвращает её.", "The Windows taskbar will be HIDDEN and replaced by a bar at the bottom of the screen. Uninstalling the plugin brings it back.", "Windows のタスクバーは非表示になり、画面下部のバーに置き換わります。プラグインをアンインストールすると元に戻ります。", "A barra de tarefas do Windows será OCULTADA e substituída por uma barra na parte inferior da tela. Desinstalar o plugin a traz de volta.", "Windows 任务栏将被隐藏，由屏幕底部的一条栏取而代之。卸载这个插件就会恢复。"),
        installed: || bar_dir().join("topbar.exe").is_file(),
        actions: (bar_install, bar_uninstall),
        bulk: true,
    },
    Plugin {
        name: RUST_EXPLORER,
        warn: Tr("ОБЫЧНЫЙ Explorer будет ОТКЛЮЧЁН: после установки панель задач, рабочий стол и окна папок дают topbar и rust-explorer. Сначала установите topbar, без него не будет панели. Ещё для экономии RAM отключается служба InventorySvc, DoSvc ставится вручную, службы svchost объединяются (полностью после перезагрузки); удаление плагина вернёт их. Если что-то пойдёт не так: Ctrl+Alt+Del, Диспетчер задач, Запустить новую задачу, explorer.exe; затем удалите плагин.", "The REGULAR Explorer will be DISABLED: after install, topbar and rust-explorer provide the taskbar, the desktop and folder windows. Install topbar first, without it there will be no bar. To save RAM the InventorySvc service is also disabled, DoSvc is set to manual, and svchost services are merged (fully after a reboot); uninstalling the plugin restores them. If something goes wrong: Ctrl+Alt+Del, Task Manager, Run new task, explorer.exe; then uninstall the plugin.", "通常のエクスプローラーが無効になります: インストール後は topbar と rust-explorer がタスクバー、デスクトップ、フォルダー ウィンドウを提供します。先に topbar をインストールしてください。ないとバーが表示されません。メモリ節約のため、サービス InventorySvc も無効になり、DoSvc は手動に設定され、svchost のサービスは統合されます (完全に反映されるのは再起動後)。プラグインをアンインストールすると元に戻ります。問題が起きたら: Ctrl+Alt+Del、タスク マネージャー、新しいタスクの実行、explorer.exe の順に操作し、その後プラグインをアンインストールしてください。", "O Explorer COMUM será DESATIVADO: depois da instalação, a topbar e o rust-explorer fornecem a barra de tarefas, a área de trabalho e as janelas de pastas. Instale a topbar primeiro; sem ela não haverá barra. Para economizar RAM, o serviço InventorySvc também é desativado, o DoSvc passa para manual e os serviços do svchost são unidos (totalmente após reiniciar); desinstalar o plugin os restaura. Se algo der errado: Ctrl+Alt+Del, Gerenciador de Tarefas, Executar nova tarefa, explorer.exe; depois desinstale o plugin.", "常规资源管理器将被停用：安装后，任务栏、桌面和文件夹窗口都由 topbar 和 rust-explorer 提供。请先安装 topbar，没有它就没有任务栏。为了省内存，还会停用 InventorySvc 服务，把 DoSvc 设为手动，并合并 svchost 服务（重启后完全生效）；卸载插件会把它们恢复。如果出了问题：按 Ctrl+Alt+Del，打开任务管理器，运行新任务，输入 explorer.exe；然后卸载这个插件。"),
        installed: || rx_dir().join("rust-explorer.exe").is_file(),
        actions: (rx_install, rx_uninstall),
        bulk: true,
    },
    Plugin {
        name: "winrust-disk",
        warn: Tr("Ничего системного не меняется: файл в Program Files и ярлык в меню Пуск.", "Nothing in the system is changed: a file in Program Files and a Start menu shortcut.", "システムは何も変更されません: Program Files 内のファイルとスタート メニューのショートカットのみです。", "Nada no sistema é alterado: um arquivo em Program Files e um atalho no menu Iniciar.", "不更改系统里的任何东西：只在 Program Files 里放一个文件，并建一个开始菜单快捷方式。"),
        installed: wz_installed, // also a copy still under the old name (wiztree): the next update moves it
        actions: (wz_install, wz_uninstall),
        bulk: true,
    },
    Plugin {
        name: "photoview",
        warn: Tr("Программа добавляется в «Открыть с помощью» для jpg, png, bmp, gif, tiff, webp, heic, avif. Приложением по умолчанию её делаете вы сами в Параметрах.", "The program is added to 'Open with' for jpg, png, bmp, gif, tiff, webp, heic, avif. You make it the default app yourself in Settings.", "jpg、png、bmp、gif、tiff、webp、heic、avif の「プログラムから開く」にプログラムが追加されます。既定のアプリにするのは設定で自分で行ってください。", "O programa é adicionado a 'Abrir com' para jpg, png, bmp, gif, tiff, webp, heic e avif. Você mesmo o define como app padrão nas Configurações.", "程序会被加入 jpg、png、bmp、gif、tiff、webp、heic、avif 的「打开方式」。要不要设为默认应用，由你在「设置」里决定。"),
        installed: || pv_dir().join("photoview.exe").is_file(),
        actions: (pv_install, pv_uninstall),
        bulk: true,
    },
    Plugin {
        name: "videoview",
        warn: Tr("Программа добавляется в «Открыть с помощью» для mp4, m4v, mov, mkv, webm, avi, wmv. Приложением по умолчанию её делаете вы сами в Параметрах.", "The program is added to 'Open with' for mp4, m4v, mov, mkv, webm, avi, wmv. You make it the default app yourself in Settings.", "mp4、m4v、mov、mkv、webm、avi、wmv の「プログラムから開く」にプログラムが追加されます。既定のアプリにするのは設定で自分で行ってください。", "O programa é adicionado a 'Abrir com' para mp4, m4v, mov, mkv, webm, avi e wmv. Você mesmo o define como app padrão nas Configurações.", "程序会被加入 mp4、m4v、mov、mkv、webm、avi、wmv 的「打开方式」。要不要设为默认应用，由你在「设置」里决定。"),
        installed: || vv_dir().join("videoview.exe").is_file(),
        actions: (vv_install, vv_uninstall),
        bulk: true,
    },
    Plugin {
        name: "rust-settings",
        warn: Tr("Ничего системного не меняется: файл в Program Files и ярлык «WinRust Settings» в меню Пуск. Win+I начинает открывать это окно; удалите плагин, и всё вернётся.", "Nothing in the system is changed: a file in Program Files and a 'WinRust Settings' Start menu shortcut. Win+I starts opening this window; uninstall the plugin and it goes back.", "システムは何も変更されません: Program Files 内のファイルと、スタート メニューの「WinRust Settings」ショートカットのみです。Win+I でこのウィンドウが開くようになります。プラグインをアンインストールすると元に戻ります。", "Nada no sistema é alterado: um arquivo em Program Files e um atalho 'WinRust Settings' no menu Iniciar. O Win+I passa a abrir esta janela; desinstale o plugin e ele volta ao normal.", "不更改系统里的任何东西：只在 Program Files 里放一个文件，并建一个「WinRust Settings」开始菜单快捷方式。Win+I 会开始打开这个窗口；卸载插件后就会恢复原状。"),
        installed: || st_dir().join("rust-settings.exe").is_file(),
        actions: (st_install, st_uninstall),
        bulk: true,
    },
    Plugin {
        name: "rs-term",
        warn: Tr("WinRust Terminal (терминал Warp без аккаунта и облака) скачивается из github.com/limeflash/winrust-terminal: архив 148 МБ, проверяется по хешу. Ничего системного не меняется: папка в Program Files и ярлык «Terminal» в меню Пуск; на панели topbar его открывает Ctrl+Alt+T. Без интернета ставится прежний встроенный rs-term, новый придёт со следующим обновлением.", "WinRust Terminal (Warp's terminal without the account and the cloud) is downloaded from github.com/limeflash/winrust-terminal: a 148 MB archive, checked by its hash. Nothing in the system is changed: a folder in Program Files and a 'Terminal' Start menu shortcut; on the bar, Ctrl+Alt+T opens it. Without internet the old built-in rs-term is installed and the new one comes with the next update.", "WinRust Terminal (アカウントとクラウドを除いた Warp のターミナル) は github.com/limeflash/winrust-terminal からダウンロードされます: 148 MB のアーカイブで、ハッシュで検証されます。システムは何も変更されません: Program Files 内のフォルダーと、スタート メニューの「Terminal」ショートカットのみです。バーでは Ctrl+Alt+T で開きます。インターネットがない場合は従来の内蔵 rs-term がインストールされ、新しいものは次回の更新で入ります。", "O WinRust Terminal (o terminal do Warp sem a conta e a nuvem) é baixado de github.com/limeflash/winrust-terminal: um arquivo de 148 MB, verificado pelo hash. Nada no sistema é alterado: uma pasta em Program Files e um atalho 'Terminal' no menu Iniciar; na barra, Ctrl+Alt+T o abre. Sem internet, o rs-term embutido antigo é instalado e o novo chega com a próxima atualização.", "WinRust Terminal（去掉账户和云端的 Warp 终端）从 github.com/limeflash/winrust-terminal 下载：148 MB 的压缩包，按哈希校验。不更改系统里的任何东西：只在 Program Files 里放一个文件夹，并建一个「Terminal」开始菜单快捷方式；在 topbar 上，Ctrl+Alt+T 打开它。没有网络时会装上原来内置的 rs-term，新终端随下一次更新到来。"),
        installed: term_installed, // WinRust Terminal, or the old built-in one until the next update replaces it
        actions: (term_install, term_uninstall),
        bulk: true,
    },
    Plugin {
        name: EXPLORER_APP,
        warn: Tr("Ничего системного не меняется: файл в Program Files и ярлык «WinRust Explorer» в меню Пуск. Проводник, панель задач и рабочий стол Windows остаются.", "Nothing in the system is changed: a file in Program Files and a 'WinRust Explorer' Start menu shortcut. Explorer, the Windows taskbar and the desktop stay.", "システムは何も変更されません: Program Files 内のファイルと、スタート メニューの「WinRust Explorer」ショートカットのみです。エクスプローラー、Windows のタスクバー、デスクトップはそのままです。", "Nada no sistema é alterado: um arquivo em Program Files e um atalho 'WinRust Explorer' no menu Iniciar. O Explorer, a barra de tarefas do Windows e a área de trabalho permanecem.", "不更改系统里的任何东西：只在 Program Files 里放一个文件，并建一个「WinRust Explorer」开始菜单快捷方式。资源管理器、Windows 任务栏和桌面保持原样。"),
        installed: || files_dir().join(FILES_EXE).is_file(),
        actions: (files_install, files_uninstall),
        bulk: true, // an app like the others (it is updated with them), but only ever its own choice: `selected_by_default`
    },
    // The Windows tools (install/standin.rs): each opens in place of Windows' own program, never by default (`selected_by_default`).
    Plugin {
        name: "rs-notepad",
        warn: Tr("Блокнот Windows будет ЗАМЕНЁН: любой запуск notepad.exe откроет rs-notepad. Удаление плагина возвращает Блокнот Windows.", "Windows Notepad will be REPLACED: any launch of notepad.exe opens rs-notepad. Uninstalling the plugin brings Windows Notepad back.", "Windows のメモ帳が置き換えられます: notepad.exe を起動すると rs-notepad が開きます。プラグインをアンインストールすると Windows のメモ帳に戻ります。", "O Bloco de Notas do Windows será SUBSTITUÍDO: qualquer execução do notepad.exe abre o rs-notepad. Desinstalar o plugin traz o Bloco de Notas do Windows de volta.", "Windows 记事本将被替换：任何启动 notepad.exe 的操作都会打开 rs-notepad。卸载插件即恢复 Windows 记事本。"),
        installed: || standin_installed("rs-notepad"),
        actions: (|| standin_install("rs-notepad"), || standin_uninstall("rs-notepad")),
        bulk: true,
    },
    Plugin {
        name: "rs-calc",
        warn: Tr("Калькулятор Windows будет ЗАМЕНЁН: любой запуск calc.exe откроет rs-calc. Удаление плагина возвращает калькулятор Windows.", "Windows Calculator will be REPLACED: any launch of calc.exe opens rs-calc. Uninstalling the plugin brings Windows Calculator back.", "Windows の電卓が置き換えられます: calc.exe を起動すると rs-calc が開きます。プラグインをアンインストールすると Windows の電卓に戻ります。", "A Calculadora do Windows será SUBSTITUÍDA: qualquer execução do calc.exe abre o rs-calc. Desinstalar o plugin traz a Calculadora do Windows de volta.", "Windows 计算器将被替换：任何启动 calc.exe 的操作都会打开 rs-calc。卸载插件即恢复 Windows 计算器。"),
        installed: || standin_installed("rs-calc"),
        actions: (|| standin_install("rs-calc"), || standin_uninstall("rs-calc")),
        bulk: true,
    },
    Plugin {
        name: "rs-regedit",
        warn: Tr("Редактор реестра Windows будет ЗАМЕНЁН: любой запуск regedit.exe откроет rs-regedit. Удаление плагина возвращает редактор Windows.", "Windows Registry Editor will be REPLACED: any launch of regedit.exe opens rs-regedit. Uninstalling the plugin brings Windows' editor back.", "Windows のレジストリ エディターが置き換えられます: regedit.exe を起動すると rs-regedit が開きます。プラグインをアンインストールすると Windows のエディターに戻ります。", "O Editor do Registro do Windows será SUBSTITUÍDO: qualquer execução do regedit.exe abre o rs-regedit. Desinstalar o plugin traz o editor do Windows de volta.", "Windows 注册表编辑器将被替换：任何启动 regedit.exe 的操作都会打开 rs-regedit。卸载插件即恢复 Windows 自带的编辑器。"),
        installed: || standin_installed("rs-regedit"),
        actions: (|| standin_install("rs-regedit"), || standin_uninstall("rs-regedit")),
        bulk: true,
    },
    Plugin {
        name: "rs-events",
        warn: Tr("Просмотр событий Windows будет ЗАМЕНЁН: eventvwr.exe и eventvwr.msc откроют rs-events. Файлы .msc открывает маленький rs-mmc: остальные консоли он сразу передаёт настоящему mmc. Удаление плагина всё возвращает.", "Windows Event Viewer will be REPLACED: eventvwr.exe and eventvwr.msc open rs-events. .msc files open in the small rs-mmc: every other console it hands straight to the real mmc. Uninstalling the plugin brings it all back.", "Windows のイベント ビューアーが置き換えられます: eventvwr.exe と eventvwr.msc で rs-events が開きます。.msc ファイルは小さな rs-mmc が開き、ほかのコンソールはそのまま本物の mmc に渡します。プラグインをアンインストールするとすべて元に戻ります。", "O Visualizador de Eventos do Windows será SUBSTITUÍDO: eventvwr.exe e eventvwr.msc abrem o rs-events. Arquivos .msc abrem no pequeno rs-mmc: todo outro console ele entrega direto ao mmc real. Desinstalar o plugin traz tudo de volta.", "Windows 事件查看器将被替换：eventvwr.exe 和 eventvwr.msc 会打开 rs-events。.msc 文件由小巧的 rs-mmc 打开：其他控制台它会直接交给真正的 mmc。卸载插件即全部恢复。"),
        installed: || standin_installed("rs-events"),
        actions: (|| standin_install("rs-events"), || standin_uninstall("rs-events")),
        bulk: true,
    },
    Plugin {
        name: "rs-devices",
        warn: Tr("Диспетчер устройств Windows будет ЗАМЕНЁН: devmgmt.msc откроет rs-devices. Файлы .msc открывает маленький rs-mmc: остальные консоли он сразу передаёт настоящему mmc. Удаление плагина всё возвращает.", "Windows Device Manager will be REPLACED: devmgmt.msc opens rs-devices. .msc files open in the small rs-mmc: every other console it hands straight to the real mmc. Uninstalling the plugin brings it all back.", "Windows のデバイス マネージャーが置き換えられます: devmgmt.msc で rs-devices が開きます。.msc ファイルは小さな rs-mmc が開き、ほかのコンソールはそのまま本物の mmc に渡します。プラグインをアンインストールするとすべて元に戻ります。", "O Gerenciador de Dispositivos do Windows será SUBSTITUÍDO: devmgmt.msc abre o rs-devices. Arquivos .msc abrem no pequeno rs-mmc: todo outro console ele entrega direto ao mmc real. Desinstalar o plugin traz tudo de volta.", "Windows 设备管理器将被替换：devmgmt.msc 会打开 rs-devices。.msc 文件由小巧的 rs-mmc 打开：其他控制台它会直接交给真正的 mmc。卸载插件即全部恢复。"),
        installed: || standin_installed("rs-devices"),
        actions: (|| standin_install("rs-devices"), || standin_uninstall("rs-devices")),
        bulk: true,
    },
    Plugin {
        name: "rs-diskmgmt",
        warn: Tr("Управление дисками Windows будет ЗАМЕНЕНО: diskmgmt.msc откроет rs-diskmgmt. Файлы .msc открывает маленький rs-mmc: остальные консоли он сразу передаёт настоящему mmc. Удаление плагина всё возвращает.", "Windows Disk Management will be REPLACED: diskmgmt.msc opens rs-diskmgmt. .msc files open in the small rs-mmc: every other console it hands straight to the real mmc. Uninstalling the plugin brings it all back.", "Windows のディスクの管理が置き換えられます: diskmgmt.msc で rs-diskmgmt が開きます。.msc ファイルは小さな rs-mmc が開き、ほかのコンソールはそのまま本物の mmc に渡します。プラグインをアンインストールするとすべて元に戻ります。", "O Gerenciamento de Disco do Windows será SUBSTITUÍDO: diskmgmt.msc abre o rs-diskmgmt. Arquivos .msc abrem no pequeno rs-mmc: todo outro console ele entrega direto ao mmc real. Desinstalar o plugin traz tudo de volta.", "Windows 磁盘管理将被替换：diskmgmt.msc 会打开 rs-diskmgmt。.msc 文件由小巧的 rs-mmc 打开：其他控制台它会直接交给真正的 mmc。卸载插件即全部恢复。"),
        installed: || standin_installed("rs-diskmgmt"),
        actions: (|| standin_install("rs-diskmgmt"), || standin_uninstall("rs-diskmgmt")),
        bulk: true,
    },
    Plugin {
        name: "debloat",
        warn: Tr("Будут ОТКЛЮЧЕНЫ несколько служб (телеметрия, карты, отчёты об ошибках, диагностика и средства устранения неполадок, AI Fabric) и выставлены политики реестра (Copilot, Recall, реклама, фон Edge; Edge покажет «управляется организацией»). Старые значения сохраняются, uninstall debloat возвращает всё. Приложения не удаляются.", "Several services will be DISABLED (telemetry, maps, error reporting, diagnostics and troubleshooters, AI Fabric) and registry policies set (Copilot, Recall, ads, Edge background; Edge will show 'managed by your organization'). Old values are saved, uninstall debloat restores everything. No apps are removed.", "いくつかのサービス (テレメトリ、マップ、エラー報告、診断とトラブルシューティング ツール、AI Fabric) が無効になり、レジストリ ポリシー (Copilot、Recall、広告、Edge のバックグラウンド動作) が設定されます (Edge には「組織によって管理されています」と表示されます)。元の値は保存され、debloat をアンインストールするとすべて元に戻ります。アプリは削除されません。", "Vários serviços serão DESATIVADOS (telemetria, mapas, relatório de erros, diagnósticos e solucionadores de problemas, AI Fabric) e políticas de registro serão definidas (Copilot, Recall, anúncios, segundo plano do Edge; o Edge mostrará 'gerenciado pela sua organização'). Os valores antigos são salvos; desinstalar o debloat restaura tudo. Nenhum app é removido.", "将停用若干服务（遥测、地图、错误报告、诊断与疑难解答、AI Fabric），并设置注册表策略（Copilot、Recall、广告、后台 Edge；Edge 会显示「由你的组织管理」）。旧值会被保存，卸载 debloat 会全部还原。不会删除任何应用。"),
        installed: || db_dir().join("debloat.exe").is_file(),
        actions: (db_install, db_uninstall),
        bulk: false, // changes system behaviour: only on request, never as part of "install everything"
    },
    Plugin {
        name: "purge",
        warn: Tr("НЕОБРАТИМО: приложения будут удалены для всех пользователей и из образа (новые пользователи их тоже не получат), задачи телеметрии удалены. Вернуть можно только из Store или winget. Магазин, Параметры, Пуск, Калькулятор, Фото и среды выполнения не затрагиваются. OneDrive и Edge не входят: purge.exe --apply --onedrive --edge. Сначала посмотрите список: purge.exe без параметров ничего не меняет.", "IRREVERSIBLE: apps are removed for all users and from the image (new users will not get them), telemetry tasks are deleted. They come back only from the Store or winget. The Store, Settings, Start, Calculator, Photos and runtimes are not touched. OneDrive and Edge are not included: purge.exe --apply --onedrive --edge. Look at the list first: purge.exe with no arguments changes nothing.", "元に戻せません: アプリはすべてのユーザーから、およびイメージから削除され (新しいユーザーにも入りません)、テレメトリ タスクも削除されます。復活するのは Store または winget からのみです。Store、設定、スタート、電卓、フォト、ランタイムは対象外です。OneDrive と Edge は含まれません: purge.exe --apply --onedrive --edge。まず一覧を確認してください: 引数なしの purge.exe は何も変更しません。", "IRREVERSÍVEL: os apps são removidos para todos os usuários e da imagem (novos usuários não os receberão) e as tarefas de telemetria são excluídas. Eles só voltam pela Store ou pelo winget. A Store, as Configurações, o Iniciar, a Calculadora, o Fotos e os runtimes não são afetados. OneDrive e Edge não estão incluídos: purge.exe --apply --onedrive --edge. Veja a lista primeiro: o purge.exe sem argumentos não altera nada.", "不可逆：应用会对所有用户并从镜像中移除（新用户也不会再得到它们），遥测任务会被删除。只能从应用商店或 winget 装回来。应用商店、设置、开始菜单、计算器、照片和运行库不受影响。不包括 OneDrive 和 Edge：`purge.exe --apply --onedrive --edge`。先看清单：不带参数的 purge.exe 不会改动任何东西。"),
        installed: || pu_dir().join("purge.exe").is_file(),
        actions: (pu_install, pu_uninstall),
        bulk: false, // destructive and permanent: only on request, never as part of "install everything"
    },
    Plugin {
        name: "rustyfiles",
        warn: Tr("RustyFiles (github.com/gelenmedya/rustyfiles, MIT) будет скачан из официального релиза (~77 МБ) и установлен для текущего пользователя; обновляется сам. WinRust откроет в нём папки и Проводник.", "RustyFiles (github.com/gelenmedya/rustyfiles, MIT) will be downloaded from its official release (~77 MB) and installed for the current user; it updates itself. WinRust will open folders and Explorer in it.", "RustyFiles (github.com/gelenmedya/rustyfiles、MIT) を公式リリースからダウンロードして (~77 MB) 現在のユーザーにインストールします。自動更新されます。WinRust はフォルダーとエクスプローラーを RustyFiles で開きます。", "RustyFiles (github.com/gelenmedya/rustyfiles, MIT) sera baixado da versao oficial (~77 MB) e instalado para o usuario atual; ele se atualiza sozinho. O WinRust abrira pastas e o Explorador nele.", "RustyFiles（github.com/gelenmedya/rustyfiles，MIT）将从官方发布下载（约 77 MB）并为当前用户安装；它会自动更新。WinRust 将在其中打开文件夹和资源管理器。"),
        installed: rf_installed,
        actions: (rf_install, rf_uninstall),
        bulk: true,
    },
    Plugin {
        name: "argus",
        warn: Tr("Argus (github.com/Ray-lea/Argus, AGPL-3.0) — отдельная программа: будет скачана из официального релиза (~15 МБ) и установлена в Program Files; обновляется сама. После установки WinRust будет открывать её как Диспетчер задач.", "Argus (github.com/Ray-lea/Argus, AGPL-3.0) is a separate program: it will be downloaded from its official release (~15 MB) and installed to Program Files; it updates itself. Once installed, WinRust opens it as Task Manager.", "Argus (github.com/Ray-lea/Argus、AGPL-3.0) は別個のプログラムです: 公式リリースからダウンロードして (~15 MB) Program Files にインストールします。自動更新されます。インストール後、WinRust はタスク マネージャーとして Argus を開きます。", "Argus (github.com/Ray-lea/Argus, AGPL-3.0) e um programa separado: sera baixado da versao oficial (~15 MB) e instalado em Program Files; ele se atualiza sozinho. Depois de instalado, o WinRust o abre como Gerenciador de Tarefas.", "Argus（github.com/Ray-lea/Argus，AGPL-3.0）是独立程序：将从官方发布下载（约 15 MB）并安装到 Program Files；它会自动更新。安装后，WinRust 将把 Argus 作为任务管理器打开。"),
        installed: argus_installed,
        actions: (argus_install, argus_uninstall),
        bulk: true,
    },
    Plugin {
        name: "pecofence",
        warn: Tr("PecoFence (github.com/DayuanJiang/PecoFence, Apache-2.0) — программа-«заборы» для рабочего стола (в духе Stardock Fences): встроена в установщик и ставится в Program Files\\PecoFence с ярлыком «PecoFence». При первом запуске она скрывает значки рабочего стола Windows и раскладывает их по своим зонам; настройки — в %APPDATA%\\PecoFence, при удалении плагина сохраняются.", "PecoFence (github.com/DayuanJiang/PecoFence, Apache-2.0) is a desktop fences app (in the spirit of Stardock Fences): bundled into the installer and placed in Program Files\\PecoFence with a 'PecoFence' shortcut. On its first start it hides the Windows desktop icons and arranges them into its own zones; settings live in %APPDATA%\\PecoFence and are kept on uninstall.", "PecoFence (github.com/DayuanJiang/PecoFence、Apache-2.0) はデスクトップのフェンス アプリ (Stardock Fences 風) です: インストーラーに同梱され、Program Files\\PecoFence に「PecoFence」ショートカット付きで置かれます。初回起動時に Windows のデスクトップ アイコンを隠して独自のゾーンにまとめます。設定は %APPDATA%\\PecoFence にあり、アンインストールしても残ります。", "PecoFence (github.com/DayuanJiang/PecoFence, Apache-2.0) e um aplicativo de cercas na area de trabalho (no espirito do Stardock Fences): incluido no instalador e colocado em Program Files\\PecoFence com um atalho 'PecoFence'. Na primeira execucao ele oculta os icones da area de trabalho do Windows e os organiza em zonas proprias; as configuracoes ficam em %APPDATA%\\PecoFence e sao mantidas ao desinstalar.", "PecoFence（github.com/DayuanJiang/PecoFence，Apache-2.0）是一款桌面围栏应用（类似 Stardock Fences）：已内置于安装程序，安装到 Program Files\\PecoFence 并创建“PecoFence”快捷方式。首次启动时会隐藏 Windows 桌面图标并将其整理到自己的区域中；设置保存在 %APPDATA%\\PecoFence，卸载后仍会保留。"),
        installed: || pc_dir().join("pecofence.exe").is_file(),
        actions: (pc_install, pc_uninstall),
        bulk: true,
    },
];

/// The installable plugins, in install order (topbar comes before rust-explorer, which needs it).
pub(crate) fn ready() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].bulk)
}

/// What the window asks of the machine, answered by the install code the command line uses too: both do exactly the same thing.
struct RealBackend;

impl ui::Backend for RealBackend {
    fn mods(&self) -> Vec<ui::ModInfo> {
        PLUGINS.iter().map(|p| ui::ModInfo { name: p.name, installed: (p.installed)(), bulk: p.bulk }).collect()
    }
    fn install(&self, m: usize) -> Result<String, String> {
        install_plugin(m)
    }
    fn uninstall(&self, m: usize) -> Result<String, String> {
        uninstall_plugin(m)
    }
    fn rollback(&self) -> Result<String, String> {
        rollback()
    }
    fn warning(&self, m: usize, lang: i18n::Lang) -> String {
        PLUGINS[m].warn.in_lang(lang).to_string()
    }
    fn onedrive_hidden(&self) -> bool {
        od_hidden()
    }
    fn set_onedrive_hidden(&self, hide: bool) -> Result<(), String> {
        set_od_hidden(hide)
    }
    fn set_lang(&self, l: i18n::Lang) -> bool {
        i18n::set_lang(l)
    }
    fn version(&self) -> String {
        update::current().to_string()
    }
    fn installed_version(&self) -> Option<String> {
        update::installed()
    }
    fn newer(&self) -> Option<String> {
        update::look_for_update()
    }
    fn open_releases(&self) {
        let _ = Command::new("explorer.exe").arg(format!("{}/latest", update::BASE)).spawn();
    }
    fn sign_out(&self) {
        // the interactive session's, which is not this process's own account when UAC was answered with another administrator's
        let mut session = 0u32;
        // SAFETY: a plain query of this process's session into a local.
        let known = unsafe { windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(windows_sys::Win32::System::Threading::GetCurrentProcessId(), &mut session) } != 0;
        // a failed query leaves 0, and session 0 is never the user's: `shutdown /l` signs out the caller's own session instead
        let r = if known && session != 0 { Command::new("logoff").arg(session.to_string()).creation_flags(0x0800_0000).spawn() } else { Err(std::io::Error::other("session unknown")) };
        if r.is_err() {
            let _ = Command::new("shutdown").arg("/l").creation_flags(0x0800_0000).spawn();
        }
    }
    fn elevated(&self) -> bool {
        winrust_common::proc::elevated()
    }
}

/// The window's size: 1000 x 640 DIPs, less on a screen that cannot hold it.
fn window_size() -> (f32, f32) {
    // SAFETY: plain queries of the screen's DPI and work area.
    unsafe {
        let dc = GetDC(null_mut());
        let scale = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);
        let mut wa: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) == 0 {
            return (1000.0, 640.0);
        }
        (1000.0_f32.min((wa.right - wa.left) as f32 / scale - 24.0).max(720.0), 640.0_f32.min((wa.bottom - wa.top) as f32 / scale - 24.0).max(520.0))
    }
}

fn main() {
    winrust_common::crash::install("installer"); // a panic leaves its message in %LOCALAPPDATA%\WinRust\crash.log before the abort
    let args: Vec<String> = env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(cli(&args));
    }
    // the GPU's device is made on a thread of its own while the list of what is installed is read
    winrust_ui::gfx::fast_start();
    let app = ui::Installer::new(Arc::new(RealBackend), i18n::lang());
    let code = winrust_ui::window::run(Box::new(app), winrust_ui::window::Options { class: "WinRustSetup", size: window_size(), icon: 1, place_file: None });
    winrust_ui::window::quit(code as u32)
}
