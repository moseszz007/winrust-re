//! The modules as the window lists them: the mockup's table (`D` in Installer.html) with its texts in five languages, and which
//! entry of the installer's `PLUGINS` each row is. Pure data.

/// What the switch of a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A plugin of the installer, by its name in `PLUGINS`.
    Plugin(&'static str),
    /// Installed together with another row's plugin (rs-shell comes with the file manager, the hotkeys with the bar): it shows
    /// "Included" in place of a switch.
    With(&'static str),
}

/// The picture of a row's tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    /// `linear-gradient(140deg, a, b)` with a white glyph.
    Gradient(u32, u32),
    /// A plate of the ink with the file manager's folder.
    Folder,
    /// A plate of the ink with the task manager's pulse.
    Pulse,
}

/// The preview of a row: a frame the program drew of itself on its demo machine (`--render`), embedded in the exe. All of them are
/// made again from the built exes by `python scripts\installer-previews.py`; two modules have no window and get a drawn card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shot {
    Bar,
    Desk,
    Keys,
    Explorer,
    Search,
    Tm,
    Term,
    Set,
    Photo,
    Video,
    Tree,
    Notepad,
    Calc,
    Regedit,
    Events,
    Devices,
    Diskmgmt,
    Debloat,
    Purge,
    RustyFiles,
    Argus,
    PecoFence,
}

/// Every picture's size in pixels: the design's card (518 × 322) twice over. The card keeps this shape and never shows a picture
/// larger than this.
pub const PIC_W: f32 = 1036.0;
pub const PIC_H: f32 = 644.0;

/// The card of a module with no window (the design's `isList`): six lines and what happens to each.
pub struct ListCard {
    pub rows: [[&'static str; 5]; 6],
    pub value: [&'static str; 5],
    /// The value's colour and the glow behind the list.
    pub ink: u32,
    pub glow: u32,
}

static DEBLOAT_CARD: ListCard = ListCard {
    rows: [
        ["Telemetry", "Телеметрия", "テレメトリ", "Telemetria", "遥测"],
        ["Copilot", "Copilot", "Copilot", "Copilot", "Copilot"],
        ["Recall", "Recall", "Recall", "Recall", "Recall"],
        ["Ads in Start", "Реклама в «Пуске»", "スタートの広告", "Anúncios no Iniciar", "开始菜单广告"],
        ["Suggested apps", "Предлагаемые приложения", "おすすめアプリ", "Apps sugeridos", "推荐应用"],
        ["Bing in search", "Bing в поиске", "検索の Bing", "Bing na pesquisa", "搜索中的 Bing"],
    ],
    value: ["Off", "Выкл.", "オフ", "Desativado", "关"],
    ink: 0x4cc38a,
    glow: 0x3a1e24,
};

static PURGE_CARD: ListCard = ListCard {
    rows: [
        ["Clipchamp", "Clipchamp", "Clipchamp", "Clipchamp", "Clipchamp"],
        ["News", "Новости", "ニュース", "Notícias", "新闻"],
        ["Weather", "Погода", "天気", "Clima", "天气"],
        ["Xbox overlays", "Xbox-оверлеи", "Xbox オーバーレイ", "Sobreposições do Xbox", "Xbox 覆盖层"],
        ["Teams", "Teams", "Teams", "Teams", "Teams"],
        ["Telemetry tasks", "Задачи телеметрии", "テレメトリ タスク", "Tarefas de telemetria", "遥测任务"],
    ],
    value: ["Remove", "Удалить", "削除", "Remover", "移除"],
    ink: 0xffb877,
    glow: 0x3a2a1a,
};

static RUSTYFILES_CARD: ListCard = ListCard {
    rows: [
        ["Fast copy", "Быстрое копирование", "高速コピー", "Cópia rápida", "快速复制"],
        ["Tabs", "Вкладки", "タブ", "Abas", "标签页"],
        ["Search", "Поиск", "検索", "Pesquisa", "搜索"],
        ["Preview", "Предпросмотр", "プレビュー", "Visualização", "预览"],
        ["Recycle Bin", "Корзина", "ごみ箱", "Lixeira", "回收站"],
        ["Auto-update", "Автообновление", "自動更新", "Atualização automática", "自动更新"],
    ],
    value: ["MIT", "MIT", "MIT", "MIT", "MIT"],
    ink: 0xff8a4c,
    glow: 0x3a2418,
};

static ARGUS_CARD: ListCard = ListCard {
    rows: [
        ["Processes", "Процессы", "プロセス", "Processos", "进程"],
        ["Performance", "Производительность", "パフォーマンス", "Desempenho", "性能"],
        ["Startup apps", "Автозагрузка", "スタートアップ", "Inicialização", "启动项"],
        ["Services", "Службы", "サービス", "Serviços", "服务"],
        ["Speed profiles", "Профили скорости", "速度プロファイル", "Perfis de velocidade", "速度配置"],
        ["Task Manager", "Диспетчер задач", "タスク マネージャー", "Gerenciador de Tarefas", "任务管理器"],
    ],
    value: ["AGPL", "AGPL", "AGPL", "AGPL", "AGPL"],
    ink: 0x7dd3fc,
    glow: 0x152a3a,
};

static PECOFENCE_CARD: ListCard = ListCard {
    rows: [
        ["Desktop zones", "Зоны рабочего стола", "デスクトップのゾーン", "Zonas da área de trabalho", "桌面区域"],
        ["Auto-sorting icons", "Автосортировка значков", "アイコンの自動整理", "Ícones organizados sozinhos", "图标自动整理"],
        ["Snap to grid", "Привязка к сетке", "グリッドにスナップ", "Encaixe na grade", "对齐网格"],
        ["Profiles", "Профили", "プロファイル", "Perfis", "配置文件"],
        ["Portable layout", "Свободная раскладка", "自由なレイアウト", "Layout livre", "自由布局"],
        ["Apache-2.0", "Apache-2.0", "Apache-2.0", "Apache-2.0", "Apache-2.0"],
    ],
    value: ["Fences", "Заборы", "フェンス", "Cercas", "围栏"],
    ink: 0xffb938,
    glow: 0x3a2c12,
};

impl Shot {
    /// The picture, `PIC_W` × `PIC_H`, dark in both modes like the programs' own default; `None` for a drawn card.
    #[must_use]
    pub fn png(self) -> Option<&'static [u8]> {
        Some(match self {
            Shot::Bar => include_bytes!("../../assets/installer/bar.png"),
            Shot::Desk => include_bytes!("../../assets/installer/desk.png"),
            Shot::Keys => include_bytes!("../../assets/installer/keys.png"),
            Shot::Explorer => include_bytes!("../../assets/installer/explorer.png"),
            Shot::Search => include_bytes!("../../assets/installer/search.png"),
            Shot::Tm => include_bytes!("../../assets/installer/tm.png"),
            Shot::Term => include_bytes!("../../assets/installer/term.png"),
            Shot::Set => include_bytes!("../../assets/installer/set.png"),
            Shot::Photo => include_bytes!("../../assets/installer/photo.png"),
            Shot::Video => include_bytes!("../../assets/installer/video.png"),
            Shot::Tree => include_bytes!("../../assets/installer/tree.png"),
            Shot::Notepad => include_bytes!("../../assets/installer/notepad.png"),
            Shot::Calc => include_bytes!("../../assets/installer/calc.png"),
            Shot::Regedit => include_bytes!("../../assets/installer/regedit.png"),
            Shot::Events => include_bytes!("../../assets/installer/events.png"),
            Shot::Devices => include_bytes!("../../assets/installer/devices.png"),
            Shot::Diskmgmt => include_bytes!("../../assets/installer/diskmgmt.png"),
            Shot::Debloat | Shot::Purge | Shot::RustyFiles | Shot::Argus | Shot::PecoFence => return None,
        })
    }

    /// The drawn card of the modules that have no window.
    #[must_use]
    pub fn list(self) -> Option<&'static ListCard> {
        match self {
            Shot::Debloat => Some(&DEBLOAT_CARD),
            Shot::Purge => Some(&PURGE_CARD),
            Shot::RustyFiles => Some(&RUSTYFILES_CARD),
            Shot::Argus => Some(&ARGUS_CARD),
            Shot::PecoFence => Some(&PECOFENCE_CARD),
            _ => None,
        }
    }
}

/// A row of the list.
pub struct Row {
    /// The mockup's id (`topbar`, `shell`, `reshell`, ...), used by the demo states.
    pub id: &'static str,
    /// The program's name, in the list and under the preview.
    pub name: &'static str,
    /// 0 shell, 1 apps, 2 Windows tools (programs that open in place of Windows' own), 3 system.
    pub group: u8,
    /// `Win E`: shown as a key cap, and as `Win + E` under the preview.
    pub key: &'static str,
    pub title: &'static str,
    /// The line under the name, and the paragraph under the preview, in the order of `Lang`: en, ru, ja, pt, zh.
    pub short: [&'static str; 5],
    pub long: [&'static str; 5],
    /// A 24 × 24 stroked icon.
    pub icon: &'static str,
    pub tile: Tile,
    pub shot: Shot,
    pub size_mb: f32,
    pub ram: &'static str,
    pub replaces: Option<[&'static str; 5]>,
    pub new: bool,
    pub source: Source,
}

impl Row {
    /// The file manager alone, an ordinary app next to the Windows taskbar: the row under the full one, which has it in it.
    #[must_use]
    pub fn solo(&self) -> bool {
        self.id == "exapp"
    }
}

const GEAR: &str = "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z";

/// The file manager's folder and the task manager's pulse, for the finished page's chips and the rows' plates (the mockup shows the
/// programs' own icons there).
pub const FOLDER_BACK: &str = "M2.5 6.5a1.5 1.5 0 0 1 1.5-1.5h5l2 2h9a1.5 1.5 0 0 1 1.5 1.5V18a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 18z";
pub const FOLDER_FRONT: &str = "M2.5 9.5A1.5 1.5 0 0 1 4 8h16a1.5 1.5 0 0 1 1.5 1.5V18a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 18z";
pub const PULSE_BOX: &str = "M6 3.5h12A3.5 3.5 0 0 1 21.5 7v10a3.5 3.5 0 0 1-3.5 3.5H6A3.5 3.5 0 0 1 2.5 17V7A3.5 3.5 0 0 1 6 3.5z";
pub const PULSE_LINE: &str = "M5 13h3.2l2-5 3.4 9 2-4H19";

pub static ROWS: [Row; 23] = [
    Row {
        id: "topbar",
        name: "topbar",
        group: 0,
        key: "",
        title: "Bar",
        short: ["Bottom bar: windows, clock, volume, menus", "Нижняя панель: окна, часы, громкость, меню", "下部バー: ウィンドウ、時計、音量、メニュー", "Barra inferior: janelas, relógio, volume, menus", "底部栏：窗口、时钟、音量、菜单"],
        long: [
            "The bar at the bottom of the screen: pinned and running apps, quick settings, calendar, language and tray. Themes, position and size are set in Bar settings.",
            "Панель внизу экрана: закреплённые и открытые приложения, быстрые настройки, календарь, язык и трей. Тема, положение и размер — в настройках панели.",
            "画面下部のバー: ピン留めと実行中のアプリ、クイック設定、カレンダー、言語、トレイ。テーマ、位置、サイズはバーの設定で変更できます。",
            "A barra na parte inferior da tela: apps fixados e em execução, configurações rápidas, calendário, idioma e bandeja. Tema, posição e tamanho são definidos nas configurações da barra.",
            "屏幕底部的栏：固定和正在运行的应用、快速设置、日历、语言和托盘。主题、位置和大小可在栏设置中调整。",
        ],
        icon: "M3 5h18v14H3zM3 15h18",
        tile: Tile::Gradient(0x3b82f6, 0x1e40af),
        shot: Shot::Bar,
        size_mb: 2.4,
        ram: "6 MB",
        replaces: Some(["Taskbar", "Панель задач", "タスクバー", "Barra de tarefas", "任务栏"]),
        new: false,
        source: Source::Plugin("topbar"),
    },
    Row {
        id: "shell",
        name: "rs-shell",
        group: 0,
        key: "",
        title: "Shell",
        short: ["Runs WinRust as your shell, keeps the bar alive", "Запускает WinRust как оболочку и следит за панелью", "WinRust をシェルとして実行し、バーを維持します", "Executa a WinRust como seu shell e mantém a barra ativa", "将 WinRust 作为外壳运行，并保持栏存活"],
        long: [
            "Starts the wallpaper, startup apps and the bar at sign-in and restarts the bar if it ever crashes. If it keeps crashing, Explorer comes back as a fallback.",
            "При входе запускает обои, автозагрузку и панель и перезапускает панель, если она упала. Если падает снова и снова — возвращается Проводник.",
            "サインイン時に壁紙、スタートアップ アプリ、バーを起動し、バーが落ちた場合は再起動します。落ち続ける場合は、フォールバックとしてエクスプローラーに戻ります。",
            "Inicia o plano de fundo, os apps de inicialização e a barra no login e reinicia a barra se ela travar. Se continuar travando, o Explorer volta como alternativa.",
            "登录时启动壁纸、启动项和栏；栏崩溃时会自动重启。如果持续崩溃，则回退到资源管理器。",
        ],
        icon: "M12 3l8 4v10l-8 4-8-4V7zM12 12l8-4M12 12v9M12 12L4 8",
        tile: Tile::Gradient(0x64748b, 0x334155),
        shot: Shot::Desk,
        size_mb: 1.2,
        ram: "1.3 MB",
        replaces: Some(["explorer.exe", "explorer.exe", "explorer.exe", "explorer.exe", "explorer.exe"]),
        new: false,
        source: Source::With("rust-explorer"),
    },
    Row {
        id: "reshell",
        name: "reshell",
        group: 0,
        key: "",
        title: "Hotkeys",
        short: ["Desktop hotkeys for desktops, Settings and files", "Горячие клавиши рабочего стола", "デスクトップ、設定、ファイル用のホットキー", "Atalhos para áreas de trabalho, Configurações e arquivos", "用于桌面、设置和文件的快捷键"],
        long: [
            "Keyboard shortcuts that work everywhere: switch virtual desktops, open Settings and the file manager, show the desktop, clipboard history.",
            "Сочетания, которые работают везде: переключение рабочих столов, Параметры, файловый менеджер, показ рабочего стола, история буфера.",
            "どこでも使えるキーボード ショートカット: 仮想デスクトップの切り替え、設定とファイル マネージャーの起動、デスクトップの表示、クリップボード履歴。",
            "Atalhos de teclado que funcionam em qualquer lugar: alternar áreas de trabalho virtuais, abrir Configurações e o gerenciador de arquivos, mostrar a área de trabalho, histórico da área de transferência.",
            "随处可用的键盘快捷键：切换虚拟桌面、打开设置和文件管理器、显示桌面、剪贴板历史。",
        ],
        icon: "M3 7h18v10H3zM7 11h.01M11 11h.01M15 11h.01M8 14h8",
        tile: Tile::Gradient(0x8b5cf6, 0x5b21b6),
        shot: Shot::Keys,
        size_mb: 0.9,
        ram: "0.8 MB",
        replaces: None,
        new: false,
        source: Source::With("topbar"),
    },
    Row {
        id: "explorer",
        name: "rust-explorer",
        group: 0,
        key: "Win E",
        title: "File manager",
        short: ["Tabbed file manager that can replace Explorer", "Файловый менеджер с вкладками", "エクスプローラーを置き換えられるタブ付きファイル マネージャー", "Gerenciador de arquivos com abas que pode substituir o Explorer", "带标签页、可取代资源管理器的文件管理器"],
        long: [
            "Tabs, a preview pane, search across folders, drag and drop and real progress for copy jobs. Opens in milliseconds.",
            "Вкладки, панель просмотра, поиск по папкам, перетаскивание и понятный прогресс копирования. Открывается за миллисекунды.",
            "タブ、プレビュー ウィンドウ、フォルダーをまたぐ検索、ドラッグ アンド ドロップ、コピー ジョブの実際の進行状況。ミリ秒で開きます。",
            "Abas, painel de visualização, pesquisa entre pastas, arrastar e soltar e progresso real das cópias. Abre em milissegundos.",
            "标签页、预览窗格、跨文件夹搜索、拖放，以及真实的复制进度。毫秒级打开。",
        ],
        icon: "M3.5 7.5V18h17V9h-9l-2-2h-6z",
        tile: Tile::Folder,
        shot: Shot::Explorer,
        size_mb: 3.1,
        ram: "9 MB",
        replaces: Some(["File Explorer", "Проводник", "エクスプローラー", "Explorador de Arquivos", "文件资源管理器"]),
        new: false,
        source: Source::Plugin("rust-explorer"),
    },
    Row {
        id: "exapp",
        name: "rust-explorer",
        group: 0,
        key: "",
        title: "File manager · app only",
        short: [
            "Just the file manager, next to the Windows taskbar",
            "Только файловый менеджер, рядом с панелью задач Windows",
            "ファイル マネージャーだけを Windows のタスクバーと一緒に",
            "Só o gerenciador de arquivos, ao lado da barra de tarefas do Windows",
            "只装文件管理器，与 Windows 任务栏并用",
        ],
        long: [
            "Installs the file manager as an ordinary app with a Start shortcut. The Windows taskbar, desktop and Explorer stay exactly as they are — nothing is replaced. Updates arrive together with the rest of WinRust.",
            "Ставит файловый менеджер как обычное приложение с ярлыком в Пуске. Панель задач Windows, рабочий стол и Проводник остаются как есть — ничего не заменяется. Обновляется вместе с остальным WinRust.",
            "ファイル マネージャーを通常のアプリとしてインストールし、スタートにショートカットを作成します。Windows のタスクバー、デスクトップ、エクスプローラーはそのままで、何も置き換えません。更新は WinRust のほかのモジュールと一緒に届きます。",
            "Instala o gerenciador de arquivos como um app comum, com um atalho no Iniciar. A barra de tarefas do Windows, a área de trabalho e o Explorer ficam exatamente como estão — nada é substituído. As atualizações chegam junto com o resto da WinRust.",
            "把文件管理器作为普通应用安装，并在开始菜单里建一个快捷方式。Windows 任务栏、桌面和资源管理器保持原样，不取代任何东西。随 WinRust 的其他模块一起更新。",
        ],
        icon: "M3.5 7.5V18h17V9h-9l-2-2h-6z",
        tile: Tile::Folder,
        shot: Shot::Explorer,
        size_mb: 3.1,
        ram: "9 MB",
        replaces: None, // the pane says "Replaces nothing" in its place (`text::T::replaces_nothing`)
        new: false,
        source: Source::Plugin("rust-explorer-app"),
    },
    Row {
        id: "search",
        name: "rust-search",
        group: 0,
        key: "Alt Space",
        title: "Search",
        short: ["File search across all NTFS drives", "Поиск файлов на всех NTFS-дисках", "すべての NTFS ドライブでのファイル検索", "Pesquisa de arquivos em todas as unidades NTFS", "覆盖所有 NTFS 驱动器的文件搜索"],
        long: [
            "Finds files on every NTFS drive as you type, launches apps and runs commands. Reads the drive index directly, so there is nothing to wait for.",
            "Ищет файлы на всех NTFS-дисках прямо при вводе, запускает приложения и команды. Читает индекс диска напрямую, ждать нечего.",
            "入力に合わせてすべての NTFS ドライブからファイルを検索し、アプリやコマンドを起動します。ドライブのインデックスを直接読み取るため、待たされません。",
            "Encontra arquivos em todas as unidades NTFS enquanto você digita, abre apps e executa comandos. Lê o índice da unidade diretamente, então não há espera.",
            "输入时即可在所有 NTFS 驱动器上查找文件，还能启动应用和运行命令。直接读取磁盘索引，无需等待。",
        ],
        icon: "M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4",
        tile: Tile::Gradient(0x0ea5e9, 0x0369a1),
        shot: Shot::Search,
        size_mb: 1.8,
        ram: "12 MB",
        replaces: Some(["Windows Search", "Поиск Windows", "Windows 検索", "Pesquisa do Windows", "Windows 搜索"]),
        new: false,
        source: Source::Plugin("rust-search"),
    },
    Row {
        id: "taskmgr",
        name: "rtaskmgr",
        group: 1,
        key: "Ctrl Shift Esc",
        title: "Task Manager",
        short: ["Processes, performance and the rs-du disk cleaner", "Процессы, производительность и очистка rs-du", "プロセス、パフォーマンス、ディスク クリーナー rs-du", "Processos, desempenho e o limpador de disco rs-du", "进程、性能和磁盘清理工具 rs-du"],
        long: [
            "Processes grouped by app with suspicious ones flagged, live performance graphs, startup apps, services and speed profiles.",
            "Процессы по приложениям с пометкой подозрительных, живые графики, автозагрузка, службы и профили скорости.",
            "アプリごとにまとめたプロセス (不審なものは警告表示)、リアルタイムのパフォーマンス グラフ、スタートアップ アプリ、サービス、速度プロファイル。",
            "Processos agrupados por app com os suspeitos sinalizados, gráficos de desempenho em tempo real, apps de inicialização, serviços e perfis de velocidade.",
            "按应用分组的进程（可疑进程会被标记）、实时性能图表、启动项、服务和速度配置。",
        ],
        icon: "M3 12h4l2.5-6 4 12 2.5-6H21",
        tile: Tile::Pulse,
        shot: Shot::Tm,
        size_mb: 2.6,
        ram: "5 MB",
        replaces: Some(["Task Manager", "Диспетчер задач", "タスク マネージャー", "Gerenciador de Tarefas", "任务管理器"]),
        new: false,
        source: Source::Plugin("rtaskmgr-win32"),
    },
    Row {
        id: "term",
        name: "winrust-terminal", // shown; the plugin behind it is still called rs-term (`selection::canonical_name`)
        group: 1,
        key: "Ctrl Alt T",
        title: "Terminal",
        short: ["Warp's terminal: blocks, completions, palette", "Терминал Warp: блоки, подсказки, палитра", "Warp のターミナル: ブロック、補完、パレット", "O terminal do Warp: blocos, sugestões, paleta", "Warp 终端：命令块、补全、命令面板"],
        long: [
            "Warp's terminal without the account and the cloud: every command and its output as a block, an input editor with completions for hundreds of commands, the command palette, workflows, tabs and split panes. Downloaded from its own repository when installed.",
            "Терминал Warp без аккаунта и облака: каждая команда с выводом — отдельный блок, редактор ввода с подсказками для сотен команд, палитра команд, workflows, вкладки и сплиты. Скачивается из своего репозитория при установке.",
            "アカウントとクラウドを除いた Warp のターミナル: コマンドと出力をひとつのブロックに、数百のコマンドに対応した補完付きの入力エディター、コマンド パレット、ワークフロー、タブと分割ペイン。インストール時に専用のリポジトリからダウンロードされます。",
            "O terminal do Warp sem a conta e a nuvem: cada comando e sua saída num bloco, um editor de entrada com sugestões para centenas de comandos, a paleta de comandos, workflows, abas e painéis divididos. Baixado do próprio repositório na instalação.",
            "去掉账户和云端的 Warp 终端：每条命令连同输出是一个块，输入编辑器为数百条命令提供补全，还有命令面板、工作流、标签页和分屏。安装时从它自己的仓库下载。",
        ],
        icon: "M4 5h16v14H4zM7.5 10l3 2.5-3 2.5M13 15h4",
        tile: Tile::Gradient(0x334155, 0x0f172a),
        shot: Shot::Term,
        size_mb: 362.0, // unpacked in Program Files (v0.1.0); the download is a 148 MB zip
        ram: "~200 MB", // shortcut: Warp's usual figure, not measured on WinRust Terminal yet
        replaces: Some(["Windows Terminal", "Windows Terminal", "Windows Terminal", "Windows Terminal", "Windows Terminal"]),
        new: true,
        source: Source::Plugin("rs-term"),
    },
    Row {
        id: "settings",
        name: "rust-settings",
        group: 1,
        key: "Win I",
        title: "Settings",
        short: ["Display, sound, network, Bluetooth and more", "Экран, звук, сеть, Bluetooth и другое", "ディスプレイ、サウンド、ネットワーク、Bluetooth など", "Tela, som, rede, Bluetooth e mais", "显示、声音、网络、蓝牙等"],
        long: [
            "The settings people change every day in one fast window: displays, sound devices, Wi-Fi and Ethernet, Bluetooth, power, apps and updates.",
            "Ежедневные настройки в одном быстром окне: экраны, звук, Wi‑Fi и Ethernet, Bluetooth, питание, приложения и обновления.",
            "毎日使う設定を 1 つの高速なウィンドウに: ディスプレイ、サウンド デバイス、Wi-Fi とイーサネット、Bluetooth、電源、アプリ、更新。",
            "As configurações que as pessoas mudam todo dia em uma janela rápida: telas, dispositivos de som, Wi-Fi e Ethernet, Bluetooth, energia, apps e atualizações.",
            "把日常常用的设置集中在一个快速的窗口里：显示器、声音设备、Wi-Fi 和以太网、蓝牙、电源、应用和更新。",
        ],
        icon: GEAR,
        tile: Tile::Gradient(0x6b7280, 0x374151),
        shot: Shot::Set,
        size_mb: 2.9,
        ram: "7 MB",
        replaces: Some(["Settings", "Параметры", "設定", "Configurações", "设置"]),
        new: true,
        source: Source::Plugin("rust-settings"),
    },
    Row {
        id: "photo",
        name: "photoview",
        group: 1,
        key: "",
        title: "Photo viewer",
        short: ["Fast photo viewer, added to Open with", "Быстрый просмотр фото, пункт «Открыть с помощью»", "高速なフォト ビューアー。「プログラムから開く」に追加されます", "Visualizador de fotos rápido, adicionado a Abrir com", "快速的图片查看器，会加入“打开方式”"],
        long: [
            "Opens pictures instantly, flips through the folder with the arrow keys, zooms to the cursor and shows details and colors.",
            "Открывает фото мгновенно, листает папку стрелками, увеличивает к курсору и показывает сведения и цвета.",
            "写真を一瞬で開き、矢印キーでフォルダー内を切り替え、カーソル位置にズームし、詳細情報と色を表示します。",
            "Abre fotos na hora, percorre a pasta com as setas, dá zoom no cursor e mostra detalhes e cores.",
            "瞬间打开图片，用方向键浏览文件夹，以光标为中心缩放，并显示详细信息和颜色。",
        ],
        icon: "M4 18l5-6 4 4 3-3 4 5M15.5 8.5h.01",
        tile: Tile::Gradient(0xf59e0b, 0xdb2777),
        shot: Shot::Photo,
        size_mb: 1.1,
        ram: "4 MB",
        replaces: Some(["Photos", "Фотографии", "フォト", "Fotos", "照片"]),
        new: false,
        source: Source::Plugin("photoview"),
    },
    Row {
        id: "video",
        name: "videoview",
        group: 1,
        key: "",
        title: "Video player",
        short: ["Light video player, added to Open with", "Лёгкий видеоплеер, пункт «Открыть с помощью»", "軽量なビデオ プレーヤー。「プログラムから開く」に追加されます", "Reprodutor de vídeo leve, adicionado a Abrir com", "轻量的视频播放器，会加入“打开方式”"],
        long: [
            "Plays videos with Windows' own codecs and hardware decoding: previews on the seek bar, subtitles, speed, a queue from the folder and a mini player.",
            "Играет видео кодеками Windows с аппаратным декодированием: превью на полосе перемотки, субтитры, скорость, очередь из папки и мини-плеер.",
            "Windows 標準のコーデックとハードウェア デコードで動画を再生します。シーク バーのプレビュー、字幕、再生速度、フォルダーの再生キュー、ミニ プレーヤーを備えています。",
            "Reproduz vídeos com os codecs do próprio Windows e decodificação por hardware: pré-visualização na barra de busca, legendas, velocidade, fila da pasta e mini player.",
            "使用 Windows 自带的编解码器和硬件解码播放视频：进度条预览、字幕、倍速、文件夹播放队列和迷你播放器。",
        ],
        icon: "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM10 9.5v5l4.5-2.5z",
        tile: Tile::Gradient(0xff8a65, 0xd6452b),
        shot: Shot::Video,
        size_mb: 1.3,
        ram: "—",
        replaces: Some(["Movies & TV", "Кино и ТВ", "映画 & テレビ", "Filmes e TV", "电影和电视"]),
        new: true,
        source: Source::Plugin("videoview"),
    },
    Row {
        id: "disk",
        name: "winrust-disk",
        group: 1,
        key: "",
        title: "Disk map",
        short: ["See what takes up space on a drive", "Карта занятого места на диске", "ドライブの使用領域をマップで表示", "Veja o que ocupa espaço em uma unidade", "查看磁盘空间被什么占用"],
        long: [
            "Scans a drive in seconds and draws it as a map, so the biggest folders and files stand out.",
            "Сканирует диск за секунды и рисует его картой — сразу видно самые большие папки и файлы.",
            "ドライブを数秒でスキャンしてマップとして描画し、最も大きいフォルダーとファイルがひと目で分かります。",
            "Examina uma unidade em segundos e a desenha como um mapa, destacando as maiores pastas e arquivos.",
            "几秒内扫描磁盘并绘制成地图，最大的文件夹和文件一目了然。",
        ],
        icon: "M4 4h9v10H4zM15 4h5v6h-5zM15 12h5v8h-5zM4 16h9v4H4z",
        tile: Tile::Gradient(0x10b981, 0x047857),
        shot: Shot::Tree,
        size_mb: 1.6,
        ram: "—",
        replaces: None,
        new: false,
        source: Source::Plugin("winrust-disk"),
    },
    // Third-party programs from their own authors, downloaded from their official releases and installed silently.
    Row {
        id: "rustyfiles",
        name: "RustyFiles",
        group: 1,
        key: "",
        title: "RustyFiles",
        short: ["Fast file manager, downloaded from its official release", "Быстрый файловый менеджер, скачивается из официального релиза", "高速ファイル マネージャー。公式リリースからダウンロード", "Gerenciador de arquivos rapido, baixado da versao oficial", "快速文件管理器，从官方发布下载"],
        long: [
            "A separate open-source file manager (MIT). The installer downloads the official setup (~77 MB), checks its SHA-256 and runs it silently for the current user. WinRust then opens folders and Explorer in RustyFiles; it keeps updating itself.",
            "Отдельный открытый файловый менеджер (MIT). Установщик скачивает официальную сборку (~77 МБ), проверяет SHA-256 и тихо ставит её для текущего пользователя. После этого WinRust открывает папки и Проводник в RustyFiles; программа сама обновляется.",
            "独立したオープンソースのファイル マネージャー (MIT)。インストーラーが公式セットアップ (~77 MB) をダウンロードして SHA-256 を確認し、現在のユーザー向けにサイレント インストールします。その後 WinRust はフォルダーとエクスプローラーを RustyFiles で開きます。自動更新されます。",
            "Um gerenciador de arquivos open-source separado (MIT). O instalador baixa a versao oficial (~77 MB), confere o SHA-256 e a instala em silencio para o usuario atual. Depois o WinRust abre pastas e o Explorador no RustyFiles; ele se atualiza sozinho.",
            "独立的开源文件管理器（MIT）。安装程序下载官方安装包（约 77 MB），校验 SHA-256 并为当前用户静默安装。之后 WinRust 在 RustyFiles 中打开文件夹和资源管理器；它会自动更新。",
        ],
        icon: "M3.5 7.5V18h17V9h-9l-2-2h-6z",
        tile: Tile::Folder,
        shot: Shot::RustyFiles,
        size_mb: 180.0,
        ram: "~80 MB",
        replaces: Some(["File Explorer", "Проводник", "エクスプローラー", "Explorador de Arquivos", "文件资源管理器"]),
        new: true,
        source: Source::Plugin("rustyfiles"),
    },
    Row {
        id: "argus",
        name: "Argus",
        group: 1,
        key: "",
        title: "Argus",
        short: ["Task manager, downloaded from its official release", "Диспетчер задач, скачивается из официального релиза", "タスク マネージャー。公式リリースからダウンロード", "Gerenciador de tarefas, baixado da versao oficial", "任务管理器，从官方发布下载"],
        long: [
            "A separate task manager (AGPL-3.0, its own program). The installer downloads the official x64 setup (~15 MB), checks its SHA-256 and runs it silently into Program Files. WinRust then opens Argus for Task Manager, Win+X and Ctrl+Shift+Esc; it keeps updating itself.",
            "Отдельный диспетчер задач (AGPL-3.0, самостоятельная программа). Установщик скачивает официальную x64-сборку (~15 МБ), проверяет SHA-256 и тихо ставит её в Program Files. После этого WinRust открывает Argus как Диспетчер задач, из Win+X и по Ctrl+Shift+Esc; программа сама обновляется.",
            "独立したタスク マネージャー (AGPL-3.0、別個のプログラム)。インストーラーが公式 x64 セットアップ (~15 MB) をダウンロードして SHA-256 を確認し、Program Files にサイレント インストールします。その後 WinRust はタスク マネージャー、Win+X、Ctrl+Shift+Esc で Argus を開きます。自動更新されます。",
            "Um gerenciador de tarefas separado (AGPL-3.0, programa proprio). O instalador baixa a versao oficial x64 (~15 MB), confere o SHA-256 e a instala em silencio em Program Files. Depois o WinRust abre o Argus como Gerenciador de Tarefas, no Win+X e em Ctrl+Shift+Esc; ele se atualiza sozinho.",
            "独立的任务管理器（AGPL-3.0，独立程序）。安装程序下载官方 x64 安装包（约 15 MB），校验 SHA-256 并静默安装到 Program Files。之后 WinRust 在任务管理器、Win+X 和 Ctrl+Shift+Esc 中打开 Argus；它会自动更新。",
        ],
        icon: "M3 12h4l2.5-6 4 12 2.5-6H21",
        tile: Tile::Pulse,
        shot: Shot::Argus,
        size_mb: 60.0,
        ram: "~50 MB",
        replaces: Some(["Task Manager", "Диспетчер задач", "タスク マネージャー", "Gerenciador de Tarefas", "任务管理器"]),
        new: true,
        source: Source::Plugin("argus"),
    },
    // PecoFence: bundled into the installer (fetched from its official release at build time), installed as a folder in Program Files.
    Row {
        id: "pecofence",
        name: "PecoFence",
        group: 1,
        key: "",
        title: "PecoFence",
        short: ["Desktop fences: icons in tidy zones, bundled in the installer", "Заборы на рабочем столе: значки по аккуратным зонам, встроена в установщик", "デスクトップのフェンス: アイコンをゾーンに整理、インストーラーに同梱", "Cercas na área de trabalho: ícones em zonas organizadas, incluídas no instalador", "桌面围栏：把图标整理到整齐的区域中，已内置于安装程序"],
        long: [
            "Desktop fences (in the spirit of Stardock Fences): zones that hold shortcuts and files, automatic sorting, snap to grid and profiles. It comes inside WinRust.exe and is copied to Program Files\\PecoFence with a PecoFence shortcut. On its first start it hides the Windows desktop icons and arranges them into its own zones. Settings stay in %APPDATA%\\PecoFence.",
            "Заборы на рабочем столе (в духе Stardock Fences): зоны со значками и файлами, автосортировка, привязка к сетке и профили. Встроена в WinRust.exe и копируется в Program Files\\PecoFence с ярлыком «PecoFence». При первом запуске скрывает значки рабочего стола Windows и раскладывает их по своим зонам. Настройки — в %APPDATA%\\PecoFence.",
            "デスクトップのフェンス (Stardock Fences 風): ショートカットやファイルを入れるゾーン、自動並べ替え、グリッドへのスナップ、プロファイル。WinRust.exe に同梱され、Program Files\\PecoFence に PecoFence ショートカット付きでコピーされます。初回起動時に Windows のデスクトップ アイコンを隠し、独自のゾーンに整理します。設定は %APPDATA%\\PecoFence に保存されます。",
            "Cercas na area de trabalho (no espirito do Stardock Fences): zonas com atalhos e arquivos, ordenacao automatica, encaixe na grade e perfis. Vem dentro do WinRust.exe e e copiado para Program Files\\PecoFence com um atalho PecoFence. Na primeira execucao oculta os icones da area de trabalho do Windows e os organiza em suas zonas. As configuracoes ficam em %APPDATA%\\PecoFence.",
            "桌面围栏（类似 Stardock Fences）：用区域收纳快捷方式和文件，支持自动整理、对齐网格和配置文件。已内置于 WinRust.exe，安装时复制到 Program Files\\PecoFence 并创建 PecoFence 快捷方式。首次启动时会隐藏 Windows 桌面图标并将其整理到自己的区域中。设置保存在 %APPDATA%\\PecoFence。",
        ],
        icon: "M4 4h7v7H4zM13 4h7v4h-7zM13 10h7v10h-7zM4 13h7v7H4z",
        tile: Tile::Gradient(0xffb938, 0xb45309),
        shot: Shot::PecoFence,
        size_mb: 18.0,
        ram: "~60 MB",
        replaces: None,
        new: true,
        source: Source::Plugin("pecofence"),
    },
    // The Windows tools: each opens in place of Windows' own program (install/standin.rs), so none is on by default or in the safe set.
    Row {
        id: "notepad",
        name: "rs-notepad",
        group: 2,
        key: "",
        title: "Notepad",
        short: ["Opens in place of Windows Notepad", "Открывается вместо Блокнота Windows", "Windows のメモ帳の代わりに開きます", "Abre no lugar do Bloco de Notas do Windows", "代替 Windows 记事本打开"],
        long: [
            "Tabs, find and replace, go to line and every encoding written back as it was read; stays quick in a 50 MB file and keeps unsaved tabs as drafts.",
            "Вкладки, поиск и замена, переход к строке, любая кодировка сохраняется как была прочитана; не тормозит на файле в 50 МБ и хранит несохранённые вкладки как черновики.",
            "タブ、検索と置換、行へ移動。どのエンコードも読んだとおりに書き戻します。50 MB のファイルでも軽快で、未保存のタブは下書きとして残ります。",
            "Abas, localizar e substituir, ir para a linha e toda codificação gravada como foi lida; continua rápido num arquivo de 50 MB e guarda abas não salvas como rascunhos.",
            "标签页、查找和替换、转到行，所有编码按读取时的样子写回；50 MB 的文件也照样流畅，未保存的标签页会保留为草稿。",
        ],
        icon: "M7 3h7l5 5v13H7zM14 3v5h5M10 12h6M10 16h6",
        tile: Tile::Gradient(0x60a5fa, 0x2563eb),
        shot: Shot::Notepad,
        size_mb: 1.1,
        ram: "—",
        replaces: Some(["Notepad", "Блокнот", "メモ帳", "Bloco de Notas", "记事本"]),
        new: true,
        source: Source::Plugin("rs-notepad"),
    },
    Row {
        id: "calc",
        name: "rs-calc",
        group: 2,
        key: "",
        title: "Calculator",
        short: ["Opens in place of Windows Calculator", "Открывается вместо калькулятора Windows", "Windows の電卓の代わりに開きます", "Abre no lugar da Calculadora do Windows", "代替 Windows 计算器打开"],
        long: [
            "Standard, scientific, programmer and converter, with exact decimal arithmetic, history, memory and the whole keyboard.",
            "Обычный, инженерный, программистский и конвертер, с точной десятичной арифметикой, журналом, памятью и полной клавиатурой.",
            "標準、関数電卓、プログラマー、単位変換。正確な 10 進演算、履歴、メモリ、キーボードのすべてに対応します。",
            "Padrão, científica, programador e conversor, com aritmética decimal exata, histórico, memória e o teclado inteiro.",
            "标准、科学、程序员和换算器，精确的十进制运算，带历史记录、存储和完整的键盘操作。",
        ],
        icon: "M7 3h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM8 6.5h8v3.5H8zM8.5 14h.01M12 14h.01M15.5 14h.01M8.5 17.5h.01M12 17.5h.01M15.5 17.5h.01",
        tile: Tile::Gradient(0x94a3b8, 0x475569),
        shot: Shot::Calc,
        size_mb: 1.0,
        ram: "—",
        replaces: Some(["Calculator", "Калькулятор", "電卓", "Calculadora", "计算器"]),
        new: true,
        source: Source::Plugin("rs-calc"),
    },
    Row {
        id: "regedit",
        name: "rs-regedit",
        group: 2,
        key: "",
        title: "Registry Editor",
        short: ["Opens in place of Windows' regedit", "Открывается вместо regedit Windows", "Windows の regedit の代わりに開きます", "Abre no lugar do regedit do Windows", "代替 Windows 的 regedit 打开"],
        long: [
            "A tree read on worker threads, editors per value type, find over the whole registry, and a .reg backup before every change or delete.",
            "Дерево читается в фоне, у каждого типа значения свой редактор, поиск по всему реестру и копия .reg перед каждым изменением или удалением.",
            "ツリーはバックグラウンドで読み込み、値の種類ごとのエディター、レジストリ全体の検索、変更や削除の前には必ず .reg のバックアップ。",
            "Árvore lida em segundo plano, editores por tipo de valor, busca no registro inteiro e um backup .reg antes de cada alteração ou exclusão.",
            "在后台线程读取树，每种值类型都有专门的编辑器，可搜索整个注册表，每次修改或删除前先备份为 .reg。",
        ],
        icon: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z",
        tile: Tile::Gradient(0x22d3ee, 0x0e7490),
        shot: Shot::Regedit,
        size_mb: 1.2,
        ram: "—",
        replaces: Some(["Registry Editor", "Редактор реестра", "レジストリ エディター", "Editor do Registro", "注册表编辑器"]),
        new: true,
        source: Source::Plugin("rs-regedit"),
    },
    Row {
        id: "events",
        name: "rs-events",
        group: 2,
        key: "",
        title: "Event Viewer",
        short: ["Opens in place of the Event Viewer", "Открывается вместо Просмотра событий", "イベント ビューアーの代わりに開きます", "Abre no lugar do Visualizador de Eventos", "代替事件查看器打开"],
        long: [
            "The logs with the day's errors first, a level filter over the whole log, search, events by day with their details, and export.",
            "Журналы с ошибками за день наверху, фильтр по уровню на весь журнал, поиск, события по дням с подробностями и экспорт.",
            "その日のエラーを先頭にしたログ、ログ全体へのレベル フィルター、検索、日ごとのイベントと詳細、エクスポート。",
            "Os logs com os erros do dia primeiro, filtro de nível no log inteiro, busca, eventos por dia com detalhes e exportação.",
            "日志中当天的错误排在最前，按级别筛选整个日志，搜索，按天查看事件及详情，并可导出。",
        ],
        icon: "M4 5h16M4 12h10M4 19h7M18 14v3M18 20h.01",
        tile: Tile::Gradient(0xfbbf24, 0xd97706),
        shot: Shot::Events,
        size_mb: 1.1,
        ram: "—",
        replaces: Some(["Event Viewer", "Просмотр событий", "イベント ビューアー", "Visualizador de Eventos", "事件查看器"]),
        new: true,
        source: Source::Plugin("rs-events"),
    },
    Row {
        id: "devices",
        name: "rs-devices",
        group: 2,
        key: "",
        title: "Device Manager",
        short: ["Opens in place of Device Manager", "Открывается вместо Диспетчера устройств", "デバイス マネージャーの代わりに開きます", "Abre no lugar do Gerenciador de Dispositivos", "代替设备管理器打开"],
        long: [
            "Devices by class with their problems first, a card with state, driver and recent events, and enable, update or roll back behind a question.",
            "Устройства по классам, проблемные наверху, карточка с состоянием, драйвером и последними событиями; включение, обновление и откат с подтверждением.",
            "問題のあるデバイスを先頭にクラス別に表示。状態、ドライバー、最近のイベントを示すカード。有効化、更新、ロールバックは確認のうえで。",
            "Dispositivos por classe com os problemas primeiro, um cartão com estado, driver e eventos recentes, e ativar, atualizar ou reverter após uma pergunta.",
            "按类别列出设备，有问题的排在最前；卡片显示状态、驱动和最近事件；启用、更新或回滚前都会先确认。",
        ],
        icon: "M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4",
        tile: Tile::Gradient(0xa78bfa, 0x6d28d9),
        shot: Shot::Devices,
        size_mb: 1.0,
        ram: "—",
        replaces: Some(["Device Manager", "Диспетчер устройств", "デバイス マネージャー", "Gerenciador de Dispositivos", "设备管理器"]),
        new: true,
        source: Source::Plugin("rs-devices"),
    },
    Row {
        id: "diskmgmt",
        name: "rs-diskmgmt",
        group: 2,
        key: "",
        title: "Disk Management",
        short: ["Opens in place of Disk Management", "Открывается вместо Управления дисками", "ディスクの管理の代わりに開きます", "Abre no lugar do Gerenciamento de Disco", "代替磁盘管理打开"],
        long: [
            "The disks drawn to scale with their volumes and locked partitions explained; resize, new volume, letter, label and format behind checks.",
            "Диски в масштабе с томами и объяснением, почему раздел заблокирован; изменение размера, новый том, буква, метка и форматирование с проверками.",
            "ディスクとボリュームを実寸の比率で描き、ロックされたパーティションには理由を表示。サイズ変更、新しいボリューム、ドライブ文字、ラベル、フォーマットはチェックのうえで。",
            "Os discos desenhados em escala com seus volumes e o motivo das partições bloqueadas; redimensionar, novo volume, letra, rótulo e formatar após verificações.",
            "按比例绘制磁盘及其卷，并说明分区被锁定的原因；调整大小、新建卷、驱动器号、卷标和格式化都会先经过检查。",
        ],
        icon: "M3 13h18v6H3zM5 13l2.5-8h9l2.5 8M7 16h.01M10 16h.01",
        tile: Tile::Gradient(0x34d399, 0x0f766e),
        shot: Shot::Diskmgmt,
        size_mb: 1.1,
        ram: "—",
        replaces: Some(["Disk Management", "Управление дисками", "ディスクの管理", "Gerenciamento de Disco", "磁盘管理"]),
        new: true,
        source: Source::Plugin("rs-diskmgmt"),
    },
    Row {
        id: "debloat",
        name: "debloat",
        group: 3,
        key: "",
        title: "Debloat",
        short: ["Turns off telemetry, Copilot, Recall and Start ads", "Отключает телеметрию, Copilot, Recall и рекламу", "テレメトリ、Copilot、Recall、スタートの広告をオフにします", "Desativa telemetria, Copilot, Recall e anúncios no Iniciar", "关闭遥测、Copilot、Recall 和开始菜单广告"],
        long: [
            "Switches off data collection, Copilot, Recall, suggested apps and ads in Start. Every change is listed and can be undone.",
            "Выключает сбор данных, Copilot, Recall, предлагаемые приложения и рекламу в «Пуске». Все изменения видны и обратимы.",
            "データ収集、Copilot、Recall、おすすめアプリ、スタートの広告をオフにします。すべての変更が一覧表示され、元に戻せます。",
            "Desativa a coleta de dados, o Copilot, o Recall, os apps sugeridos e os anúncios no Iniciar. Toda alteração é listada e pode ser desfeita.",
            "关闭数据收集、Copilot、Recall、推荐应用和开始菜单中的广告。每项更改都会列出，并且可以撤销。",
        ],
        icon: "M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z",
        tile: Tile::Gradient(0xef4444, 0x991b1b),
        shot: Shot::Debloat,
        size_mb: 0.4,
        ram: "—",
        replaces: None,
        new: false,
        source: Source::Plugin("debloat"),
    },
    // The mockup's text calls this "clears temp files and caches"; what the module does is removing the preinstalled apps for good, and
    // the row says so (the texts below are the installer's own, from its warning).
    Row {
        id: "purge",
        name: "purge",
        group: 3,
        key: "",
        title: "Purge",
        short: [
            "Permanently removes bundled apps and telemetry tasks",
            "Безвозвратно удаляет предустановленные приложения",
            "プリインストールのアプリを完全に削除します",
            "Remove de vez os apps pré-instalados",
            "永久移除预装应用",
        ],
        long: [
            "PERMANENTLY removes the bundled junk like Tiny11 does: Clipchamp, News, Weather, Xbox overlays, Teams, Cortana, Widgets, Skype, Solitaire and more, plus telemetry tasks. There is no undo.",
            "БЕЗВОЗВРАТНО удаляет предустановленный мусор, как Tiny11: Clipchamp, Новости, Погода, Xbox-оверлеи, Teams, Cortana, виджеты, Skype, Solitaire и др., а также задачи телеметрии. Отката нет.",
            "Tiny11 のように、プリインストールの不要なアプリを完全に削除します: Clipchamp、ニュース、天気、Xbox オーバーレイ、Teams、Cortana、ウィジェット、Skype、ソリティアなどと、テレメトリ タスク。元に戻すことはできません。",
            "Remove DE VEZ o lixo pré-instalado, como o Tiny11 faz: Clipchamp, Notícias, Clima, sobreposições do Xbox, Teams, Cortana, Widgets, Skype, Paciência e mais, além de tarefas de telemetria. Não há como desfazer.",
            "像 Tiny11 那样永久移除捆绑的垃圾：Clipchamp、新闻、天气、Xbox 覆盖层、Teams、Cortana、小组件、Skype、纸牌等等，还有遥测任务。无法撤销。",
        ],
        icon: "M4 7h16M9 7V4.5h6V7M6.5 7l1 13h9l1-13M10 11v5M14 11v5",
        tile: Tile::Gradient(0xf97316, 0xc2410c),
        shot: Shot::Purge,
        size_mb: 0.7,
        ram: "—",
        replaces: None,
        new: false,
        source: Source::Plugin("purge"),
    },
];

#[must_use]
pub fn index_of(id: &str) -> Option<usize> {
    ROWS.iter().position(|r| r.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_the_groups_are_in_order() {
        for (i, r) in ROWS.iter().enumerate() {
            assert_eq!(index_of(r.id), Some(i), "{} appears twice", r.id);
        }
        assert!(ROWS.windows(2).all(|w| w[0].group <= w[1].group), "the rows are listed group by group");
    }

    #[test]
    fn every_row_has_a_text_in_every_language() {
        for r in &ROWS {
            for (k, s) in r.short.iter().chain(r.long.iter()).enumerate() {
                assert!(!s.trim().is_empty(), "{}: text {k} is empty", r.id);
            }
        }
    }

    #[test]
    fn every_row_has_a_picture_of_one_size_or_a_drawn_card() {
        for r in &ROWS {
            match (r.shot.png(), r.shot.list()) {
                (Some(b), None) => {
                    assert_eq!(&b[..8], b"\x89PNG\r\n\x1a\n", "{} is not a PNG", r.id);
                    // IHDR: the width and the height, big-endian, at 16 and 20
                    let px = |at: usize| u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as f32;
                    assert_eq!((px(16), px(20)), (PIC_W, PIC_H), "{}: run scripts\\installer-previews.py", r.id);
                }
                (None, Some(card)) => assert!(card.rows.iter().flatten().chain(&card.value).all(|s| !s.is_empty()), "{}", r.id),
                _ => panic!("{} has a picture or a card, one of them", r.id),
            }
        }
    }
}
