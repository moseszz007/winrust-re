//! Categories for the Start menu's category view. A Linux `.desktop` file says `Categories=AudioVideo;Player;`; a Windows
//! shortcut and an MSIX manifest carry nothing like that, so a small table of known programs (by name, shortcut file name,
//! package id or install path) plus a few generic keywords decides where an app goes. Names are matched whole-word when
//! they are short ("code" must not match "encode"), and the table is ordered: the first hit wins.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cat {
    Net,
    Media,
    Graphics,
    Games,
    Office,
    Dev,
    System,
    Utils,
    Other,
}

/// The order the rows are drawn in: everyday things first, "Other" last.
pub const ALL: [Cat; 9] = [Cat::Net, Cat::Media, Cat::Games, Cat::Graphics, Cat::Office, Cat::Dev, Cat::System, Cat::Utils, Cat::Other];

impl Cat {
    pub fn title(self) -> &'static str {
        match self {
            Cat::Net => t!("Интернет", "Internet", ja: "インターネット", pt: "Internet", zh: "网络"),
            Cat::Media => t!("Мультимедиа", "Multimedia", ja: "マルチメディア", pt: "Multimídia", zh: "多媒体"),
            Cat::Graphics => t!("Графика", "Graphics", ja: "グラフィック", pt: "Gráficos", zh: "图形"),
            Cat::Games => t!("Игры", "Games", ja: "ゲーム", pt: "Jogos", zh: "游戏"),
            Cat::Office => t!("Офис", "Office", ja: "オフィス", pt: "Escritório", zh: "办公"),
            Cat::Dev => t!("Разработка", "Development", ja: "開発", pt: "Desenvolvimento", zh: "开发"),
            Cat::System => t!("Система", "System", ja: "システム", pt: "Sistema", zh: "系统"),
            Cat::Utils => t!("Утилиты", "Utilities", ja: "ユーティリティ", pt: "Utilitários", zh: "工具"),
            Cat::Other => t!("Другое", "Other", ja: "その他", pt: "Outros", zh: "其他"),
        }
    }

    /// ASCII key of the category: the `--classify` report groups by it, the UI shows `title()`.
    pub fn slug(self) -> &'static str {
        match self {
            Cat::Net => "internet",
            Cat::Media => "media",
            Cat::Graphics => "graphics",
            Cat::Games => "games",
            Cat::Office => "office",
            Cat::Dev => "dev",
            Cat::System => "system",
            Cat::Utils => "utils",
            Cat::Other => "other",
        }
    }

    /// Segoe MDL2 Assets glyph for the category row.
    pub fn glyph(self) -> &'static str {
        match self {
            Cat::Net => "\u{E774}",      // globe
            Cat::Media => "\u{E768}",    // play
            Cat::Graphics => "\u{E91B}", // picture
            Cat::Games => "\u{E7FC}",    // game controller
            Cat::Office => "\u{E8A5}",   // document
            Cat::Dev => "\u{E943}",      // code
            Cat::System => "\u{E770}",   // settings
            Cat::Utils => "\u{E90F}",    // wrench / repair
            Cat::Other => "\u{E712}",    // more
        }
    }
}

/// Whole-word match for short keys, plain substring for long ones: "code" must not hit "encode", "aimp" hits "AIMP 5".
fn hit(hay: &str, key: &str) -> bool {
    if key.len() > 4 {
        return hay.contains(key);
    }
    hay.match_indices(key).any(|(i, _)| {
        let before = hay[..i].chars().next_back();
        let after = hay[i + key.len()..].chars().next();
        !before.is_some_and(|c| c.is_alphanumeric()) && !after.is_some_and(|c| c.is_alphanumeric())
    })
}

/// Known programs, most specific first. A program is looked up by its Start label ("AIMP"), the shortcut or package id in
/// its path ("AIMP.lnk", "Microsoft.Todos_...") and that path's folders ("\Steam\...").
const RULES: &[(&str, Cat)] = &[
    // ---- media players and audio/video ----
    ("aimp", Cat::Media),
    ("vlc", Cat::Media),
    ("potplayer", Cat::Media),
    ("kmplayer", Cat::Media),
    ("mpc-hc", Cat::Media),
    ("mpv", Cat::Media),
    ("foobar", Cat::Media),
    ("winamp", Cat::Media),
    ("musicbee", Cat::Media),
    ("aplayer", Cat::Media),
    ("spotify", Cat::Media),
    ("deezer", Cat::Media),
    ("tidal", Cat::Media),
    ("soundcloud", Cat::Media),
    ("яндекс музыка", Cat::Media),
    ("яндексмузыка", Cat::Media),
    ("yandex music", Cat::Media),
    ("yandexmusic", Cat::Media),
    ("itunes", Cat::Media),
    ("apple music", Cat::Media),
    ("amazon music", Cat::Media),
    ("windows media player", Cat::Media),
    ("media player", Cat::Media),
    ("obs studio", Cat::Media),
    ("obs64", Cat::Media),
    ("audacity", Cat::Media),
    ("reaper", Cat::Media),
    ("cubase", Cat::Media),
    ("fl studio", Cat::Media),
    ("ableton", Cat::Media),
    ("lively", Cat::Media),
    ("проигрыватель", Cat::Media),
    ("музыка", Cat::Media),
    // ---- graphics, photos, 3D ----
    ("photoshop", Cat::Graphics),
    ("lightroom", Cat::Graphics),
    ("gimp", Cat::Graphics),
    ("krita", Cat::Graphics),
    ("paint.net", Cat::Graphics),
    ("paint 3d", Cat::Graphics),
    ("paint", Cat::Graphics),
    ("camera", Cat::Media),
    ("камера", Cat::Media),
    ("inkscape", Cat::Graphics),
    ("illustrator", Cat::Graphics),
    ("coreldraw", Cat::Graphics),
    ("figma", Cat::Graphics),
    ("blender", Cat::Graphics),
    ("3ds max", Cat::Graphics),
    ("autodesk", Cat::Graphics),
    ("maya", Cat::Graphics),
    ("zbrush", Cat::Graphics),
    ("substance", Cat::Graphics),
    ("irfanview", Cat::Graphics),
    ("xnview", Cat::Graphics),
    ("faststone", Cat::Graphics),
    ("photoview", Cat::Graphics),
    ("фотографии", Cat::Graphics),
    ("график", Cat::Graphics),
    // ---- browsers, messengers, mail, network ----
    ("google chrome", Cat::Net),
    ("chrome", Cat::Net),
    ("firefox", Cat::Net),
    ("microsoft edge", Cat::Net),
    ("edge", Cat::Net),
    ("msedge", Cat::Net),
    ("opera", Cat::Net),
    ("vivaldi", Cat::Net),
    ("brave", Cat::Net),
    ("yandex browser", Cat::Net),
    ("яндекс браузер", Cat::Net),
    ("tor browser", Cat::Net),
    ("telegram", Cat::Net),
    ("whatsapp", Cat::Net),
    ("discord", Cat::Net),
    ("slack", Cat::Net),
    ("microsoft teams", Cat::Net),
    ("teams", Cat::Net),
    ("zoom", Cat::Net),
    ("skype", Cat::Net),
    ("viber", Cat::Net),
    ("signal", Cat::Net),
    ("element", Cat::Net),
    ("trueconf", Cat::Net),
    ("rudesktop", Cat::Net),
    ("remote desktop", Cat::Net),
    ("удалённ", Cat::Net),
    ("удаленн", Cat::Net),
    ("quick assist", Cat::Net),
    ("phone link", Cat::Net),
    ("ваш телефон", Cat::Net),
    ("max", Cat::Net),
    ("vk play", Cat::Games), // a game launcher, listed before the plain "VK" messenger
    ("vk", Cat::Net),
    ("deepseek", Cat::Net),
    ("icq", Cat::Net),
    ("thunderbird", Cat::Net),
    ("outlook", Cat::Net),
    ("kde connect", Cat::Net),
    ("localsend", Cat::Net),
    ("anydesk", Cat::Net),
    ("teamviewer", Cat::Net),
    ("rustdesk", Cat::Net),
    ("vpn", Cat::Net),
    ("wireguard", Cat::Net),
    ("openvpn", Cat::Net),
    ("radmin", Cat::Net),
    ("flclash", Cat::Net),
    ("clash", Cat::Net),
    ("v2ray", Cat::Net),
    ("nekoray", Cat::Net),
    ("amnezia", Cat::Net),
    ("outline", Cat::Net),
    ("qbittorrent", Cat::Net),
    ("utorrent", Cat::Net),
    ("transmission", Cat::Net),
    ("deluge", Cat::Net),
    ("dropbox", Cat::Net),
    ("onedrive", Cat::Net),
    ("google drive", Cat::Net),
    ("yandex disk", Cat::Net),
    ("яндекс диск", Cat::Net),
    ("nextcloud", Cat::Net),
    ("syncthing", Cat::Net),
    ("filezilla", Cat::Net),
    ("winscp", Cat::Net),
    ("браузер", Cat::Net),
    ("мессенджер", Cat::Net),
    // ---- games and their launchers ----
    ("steam", Cat::Games),
    ("epic games", Cat::Games),
    ("gog galaxy", Cat::Games),
    ("battle.net", Cat::Games),
    ("ea app", Cat::Games),
    ("origin", Cat::Games),
    ("ubisoft connect", Cat::Games),
    ("rockstar games", Cat::Games),
    ("playnite", Cat::Games),
    ("itch.io", Cat::Games),
    ("xbox", Cat::Games),
    ("minecraft", Cat::Games),
    ("игр", Cat::Games),
    // ---- documents, notes, office ----
    ("microsoft word", Cat::Office),
    ("winword", Cat::Office),
    ("excel", Cat::Office),
    ("powerpoint", Cat::Office),
    ("microsoft office", Cat::Office),
    ("libreoffice", Cat::Office),
    ("openoffice", Cat::Office),
    ("onlyoffice", Cat::Office),
    ("adobe acrobat", Cat::Office),
    ("acrobat", Cat::Office),
    ("adobe reader", Cat::Office),
    ("foxit", Cat::Office),
    ("pdf", Cat::Office),
    ("obsidian", Cat::Office),
    ("notion", Cat::Office),
    ("evernote", Cat::Office),
    ("joplin", Cat::Office),
    ("onenote", Cat::Office),
    ("sticky notes", Cat::Office),
    ("записки", Cat::Office),
    ("wordpad", Cat::Office),
    ("microsoft to do", Cat::Office),
    ("to do", Cat::Office),
    ("todoist", Cat::Office),
    ("todo", Cat::Office),
    ("ticktick", Cat::Office),
    ("logseq", Cat::Office),
    ("anytype", Cat::Office),
    ("deepl", Cat::Office),
    ("переводчик", Cat::Office),
    ("бухгалтер", Cat::Office),
    ("1с", Cat::Office),
    ("блокнот", Cat::Utils),
    // ---- development ----
    ("visual studio code", Cat::Dev),
    ("vscode", Cat::Dev),
    ("code", Cat::Dev), // a code editor by its own name; whole-word, so "codec" stays out
    ("visual studio", Cat::Dev),
    ("pycharm", Cat::Dev),
    ("intellij", Cat::Dev),
    ("webstorm", Cat::Dev),
    ("clion", Cat::Dev),
    ("goland", Cat::Dev),
    ("rider", Cat::Dev),
    ("android studio", Cat::Dev),
    ("eclipse", Cat::Dev),
    ("netbeans", Cat::Dev),
    ("sublime", Cat::Dev),
    ("notepad++", Cat::Dev),
    ("neovim", Cat::Dev),
    ("vim", Cat::Dev),
    ("emacs", Cat::Dev),
    ("github", Cat::Dev),
    ("gitkraken", Cat::Dev),
    ("sourcetree", Cat::Dev),
    ("git", Cat::Dev),
    ("cmake", Cat::Dev),
    ("docker", Cat::Dev),
    ("postman", Cat::Dev),
    ("insomnia", Cat::Dev),
    ("dbeaver", Cat::Dev),
    ("heidisql", Cat::Dev),
    ("pgadmin", Cat::Dev),
    ("mysql", Cat::Dev),
    ("sqlite", Cat::Dev),
    ("mongodb", Cat::Dev),
    ("redis", Cat::Dev),
    ("python", Cat::Dev),
    ("node.js", Cat::Dev),
    ("nodejs", Cat::Dev),
    ("rustup", Cat::Dev),
    ("dev-c++", Cat::Dev),
    ("mingw", Cat::Dev),
    ("msys", Cat::Dev),
    ("mobaxterm", Cat::Dev),
    ("putty", Cat::Dev),
    ("opencode", Cat::Dev),
    ("claude", Cat::Net),
    ("chatgpt", Cat::Net),
    ("разработ", Cat::Dev),
    // ---- system: drivers, hardware, security, maintenance ----
    ("nvidia", Cat::System),
    ("geforce", Cat::System),
    ("amd", Cat::System),
    ("radeon", Cat::System),
    ("intel", Cat::System),
    ("realtek", Cat::System),
    ("driver", Cat::System),
    ("bios", Cat::System),
    ("uefi", Cat::System),
    ("msi center", Cat::System),
    ("armoury", Cat::System),
    ("afterburner", Cat::System),
    ("rivatuner", Cat::System),
    ("hwinfo", Cat::System),
    ("hwmonitor", Cat::System),
    ("aida64", Cat::System),
    ("cpu-z", Cat::System),
    ("gpu-z", Cat::System),
    ("crystaldiskinfo", Cat::System),
    ("crystaldiskmark", Cat::System),
    ("partition", Cat::System),
    ("acronis", Cat::System),
    ("macrium", Cat::System),
    ("aomei", Cat::System),
    ("backup", Cat::System),
    ("tweaker", Cat::System),
    ("debloat", Cat::System),
    ("ccleaner", Cat::System),
    ("cleaner", Cat::System),
    ("systemcare", Cat::System),
    ("autoruns", Cat::System),
    ("process explorer", Cat::System),
    ("processhacker", Cat::System),
    ("systeminformer", Cat::System),
    ("taskmgr", Cat::System),
    ("диспетчер задач", Cat::System),
    ("powershell", Cat::System),
    ("terminal", Cat::System),
    ("командная строка", Cat::System),
    ("bluetooth tweaker", Cat::System),
    ("bluetooth", Cat::System),
    ("mediatek", Cat::System),
    ("kerberos", Cat::System),
    ("disk", Cat::System),
    ("defender", Cat::System),
    ("security", Cat::System),
    ("antivirus", Cat::System),
    ("kaspersky", Cat::System),
    ("eset", Cat::System),
    ("dr.web", Cat::System),
    ("avast", Cat::System),
    ("malwarebytes", Cat::System),
    ("bitdefender", Cat::System),
    ("firewall", Cat::System),
    ("wintoys", Cat::System),
    ("winrust disk", Cat::Utils), // our own disk cleaner, before the generic "disk"
    ("startallback", Cat::System),
    ("explorerpatcher", Cat::System),
    ("rainmeter", Cat::System),
    ("параметры", Cat::System),
    ("настройки", Cat::System),
    ("драйвер", Cat::System),
    // ---- utilities: files, archives, screenshots, small tools ----
    ("7-zip", Cat::Utils),
    ("notepad", Cat::Utils),
    ("character map", Cat::Utils),
    ("clock", Cat::Utils),
    ("winrar", Cat::Utils),
    ("bandizip", Cat::Utils),
    ("peazip", Cat::Utils),
    ("zip", Cat::Utils),
    ("everything", Cat::Utils),
    ("wiztree", Cat::Utils),
    ("treesize", Cat::Utils),
    ("sharex", Cat::Utils),
    ("snagit", Cat::Utils),
    ("greenshot", Cat::Utils),
    ("lightshot", Cat::Utils),
    ("snipping", Cat::Utils),
    ("clipboard", Cat::Utils),
    ("ditto", Cat::Utils),
    ("recorder", Cat::Utils),
    ("powertoys", Cat::Utils),
    ("калькулятор", Cat::Utils),
    ("calculator", Cat::Utils),
    ("таблица символов", Cat::Utils),
    ("проводник", Cat::Utils),
    ("файлы", Cat::Utils),
    ("rustyfiles", Cat::Utils),
    ("explorer", Cat::Utils),
    ("утилит", Cat::Utils),
    // ---- the long tail found on a real machine: SDK kits, vendor tools, OEM utilities ----
    ("windows kits", Cat::Dev),
    ("software development kit", Cat::Dev),
    ("application verifier", Cat::Dev),
    ("global flags", Cat::Dev),
    ("windbg", Cat::Dev),
    ("gpuview", Cat::Dev),
    ("performance analyzer", Cat::Dev),
    ("ollama", Cat::Dev),
    ("unsloth", Cat::Dev),
    ("pinokio", Cat::Dev),
    ("visio", Cat::Office),
    ("word", Cat::Office),
    ("pdfxedit", Cat::Office),
    ("sumatrapdf", Cat::Office),
    ("killerpdf", Cat::Office),
    ("jopdf", Cat::Office),
    ("naps2", Cat::Office),
    ("hp scan", Cat::Office),
    ("em client", Cat::Net),
    ("chatbox", Cat::Net),
    ("fluxer", Cat::Net),
    ("yuchat", Cat::Net),
    ("perplexity", Cat::Net),
    ("thorium", Cat::Net),
    ("stacher", Cat::Net),
    ("tartube", Cat::Net),
    ("torrserver", Cat::Net),
    ("nekobox", Cat::Net),
    ("zapret", Cat::Net),
    ("peace", Cat::Net),
    ("wireshark", Cat::Net),
    ("4g", Cat::Net),
    ("vice city", Cat::Games),
    ("midnight fight", Cat::Games),
    ("handbrake", Cat::Media),
    ("video converter", Cat::Media),
    ("splitcam", Cat::Media),
    ("equalizer apo", Cat::Media),
    ("lav filters", Cat::Media),
    ("lav splitter", Cat::Media),
    ("lav audio", Cat::Media),
    ("lav video", Cat::Media),
    ("x264", Cat::Media),
    ("local vot", Cat::Media),
    ("upscayl", Cat::Graphics),
    ("imageglass", Cat::Graphics),
    ("honeyview", Cat::Graphics),
    ("photo viewer", Cat::Graphics),
    ("adobe", Cat::Graphics),
    ("batteryhub", Cat::System),
    ("hdsentinel", Cat::System),
    ("windirstat", Cat::System),
    ("win32diskimager", Cat::System),
    ("veracrypt", Cat::System),
    ("reg organizer", Cat::System),
    ("regorganizer", Cat::System),
    ("registry editor", Cat::System),
    ("occt", Cat::System),
    ("latencymon", Cat::System),
    ("fps monitor", Cat::System),
    ("pc monitor", Cat::System),
    ("h2testw", Cat::System),
    ("diskmark", Cat::System),
    ("mchose", Cat::System),
    ("flydigi", Cat::System),
    ("gamesir", Cat::System),
    ("keylocker", Cat::System),
    ("yogadns", Cat::System),
    ("unigetui", Cat::System),
    ("winrust settings", Cat::System),
    ("microsoft store", Cat::System),
    ("command prompt", Cat::System),
    ("component services", Cat::System),
    ("computer management", Cat::System),
    ("event viewer", Cat::System),
    ("performance monitor", Cat::System),
    ("resource monitor", Cat::System),
    ("task manager", Cat::System),
    ("task scheduler", Cat::System),
    ("system configuration", Cat::System),
    ("system information", Cat::System),
    ("iscsi initiator", Cat::System),
    ("memory diagnostics", Cat::System),
    ("odbc data sources", Cat::System),
    ("print management", Cat::System),
    ("recoverydrive", Cat::System),
    ("control panel", Cat::System),
    ("службы", Cat::System),
    ("выполнить", Cat::System),
    ("панель управления", Cat::System),
    ("свойства системы", Cat::System),
    ("управление компьютером", Cat::System),
    ("управление дисками", Cat::System),
    ("восстановление системы", Cat::System),
    ("просмотр событий", Cat::System),
    ("монитор ресурсов", Cat::System),
    ("сетевые подключения", Cat::System),
    ("администрирование", Cat::System),
    ("magnify", Cat::Utils),
    ("narrator", Cat::Utils),
    ("on-screen keyboard", Cat::Utils),
    ("voiceaccess", Cat::Utils),
    ("livecaptions", Cat::Utils),
    ("экранная лупа", Cat::Utils),
    ("экранный диктор", Cat::Utils),
    ("экранная клавиатура", Cat::Utils),
    ("aml_burn_tool", Cat::System),
    ("phoenix", Cat::System),
    // ---- the rest of the real machine's Start list ----
    ("x264vfw", Cat::Media),
    ("videolan", Cat::Media),
    ("dfrgui", Cat::System),
    ("оптимизация дисков", Cat::System),
    ("очистка диска", Cat::System),
    ("game bar", Cat::Games),
    ("partassist", Cat::System),
    ("workplace", Cat::Net),
    ("безопасность windows", Cat::System),
    ("диспетчер устройств", Cat::System),
    ("iscsi", Cat::System),
    ("инструменты windows", Cat::System),
    ("odbc", Cat::System),
    ("конфигурация системы", Cat::System),
    ("программы и компоненты", Cat::System),
    ("редактор реестра", Cat::System),
    ("сведения о системе", Cat::System),
    ("системные инструменты", Cat::System),
    ("специальные возможности", Cat::System),
    ("проверки памяти", Cat::System),
    ("связь с телефоном", Cat::Net),
    ("chromium", Cat::Net),
    ("календарь", Cat::Office),
    ("почта", Cat::Net),
    ("средство записи", Cat::Utils),
    ("стандартные", Cat::Utils),
    ("часы", Cat::Utils),
    ("run.lnk", Cat::System),
    ("services.lnk", Cat::System),
    ("documentation", Cat::Dev),
];

/// Path-only hints, used when no name matched: an app installed under one of these folders belongs to the family.
const PATH_RULES: &[(&str, Cat)] = &[
    (r"\steam\steamapps\", Cat::Games),
    (r"\epic games\", Cat::Games),
    (r"\games\", Cat::Games),
    (r"\windows kits\", Cat::Dev),
    (r"\microsoft office\", Cat::Office),
    (r"\jetbrains\", Cat::Dev),
    (r"\adobe\", Cat::Graphics),
    (r"\autodesk\", Cat::Graphics),
    (r"\nvidia corporation\", Cat::System),
    (r"\amd\", Cat::System),
    (r"\realtek\", Cat::System),
    (r"\windowsapps\microsoft.xbox", Cat::Games),
    (r"\windowsapps\microsoft.windowscalculator", Cat::Utils),
    (r"\windowsapps\microsoft.windowsterminal", Cat::System),
    (r"\windowsapps\microsoft.todos", Cat::Office),
];

/// The category of an app: its Start label (what the user sees), and the shortcut path or `shell:AppsFolder\<id>` address.
pub fn of(label: &str, path: &str) -> Cat {
    let label = label.to_lowercase();
    let path = path.to_lowercase();
    for (key, cat) in RULES {
        if hit(&label, key) || hit(&path, key) {
            return *cat;
        }
    }
    for (key, cat) in PATH_RULES {
        if path.contains(key) {
            return *cat;
        }
    }
    Cat::Other
}

/// The category a slug names ("media", "system", ...): how Start's category rows remember their kind in a path.
pub fn from_slug(slug: &str) -> Option<Cat> {
    ALL.iter().copied().find(|c| c.slug() == slug)
}

/// The category rows for the user's preferences: slugs in `order` first, the rest of `ALL` after them, minus `hidden`.
pub fn display_order(order: &[String], hidden: &std::collections::BTreeSet<String>) -> Vec<Cat> {
    let mut v: Vec<Cat> = Vec::new();
    for slug in order {
        if let Some(c) = from_slug(slug) {
            if !v.contains(&c) {
                v.push(c);
            }
        }
    }
    for c in ALL {
        if !v.contains(&c) {
            v.push(c);
        }
    }
    v.retain(|c| !hidden.contains(c.slug()));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(label: &str) -> Cat {
        of(label, "")
    }

    #[test]
    fn known_programs_land_in_their_category() {
        assert_eq!(cat("AIMP"), Cat::Media);
        assert_eq!(cat("VLC media player"), Cat::Media);
        assert_eq!(cat("Spotify"), Cat::Media);
        assert_eq!(cat("Telegram Desktop"), Cat::Net);
        assert_eq!(cat("Google Chrome"), Cat::Net);
        assert_eq!(cat("Steam"), Cat::Games);
        assert_eq!(cat("Playnite Desktop Application"), Cat::Games);
        assert_eq!(cat("Photoshop 2024"), Cat::Graphics);
        assert_eq!(cat("Microsoft Word"), Cat::Office);
        assert_eq!(cat("Joplin"), Cat::Office);
        assert_eq!(cat("Visual Studio Code"), Cat::Dev);
        assert_eq!(cat("7-Zip File Manager"), Cat::Utils);
        assert_eq!(cat("ShareX"), Cat::Utils);
        assert_eq!(cat("NVIDIA Broadcast"), Cat::System);
        assert_eq!(cat("CrystalDiskInfo"), Cat::System);
    }

    #[test]
    fn short_keys_match_whole_words_only() {
        // "code" must not come from "encode", "git" from "digit", "max" from "maxthon"
        assert_eq!(of("Encoder", ""), Cat::Other);
        assert_eq!(of("Digital", ""), Cat::Other);
        assert_eq!(of("Maxthon", ""), Cat::Other);
        assert_eq!(of("Code::Blocks", ""), Cat::Dev); // whole word after "::"
        assert_eq!(of("Visual Studio Code", ""), Cat::Dev);
    }

    #[test]
    fn the_path_names_store_apps_and_install_folders() {
        assert_eq!(of("To Do", r"shell:AppsFolder\Microsoft.Todos_8wekyb3d8bbwe!App"), Cat::Office);
        assert_eq!(of("Some game", r"E:\Steam\steamapps\common\SomeGame\game.exe"), Cat::Games);
        assert_eq!(of("Figma", r"C:\Users\user\AppData\Local\Figma\Figma.exe"), Cat::Graphics);
        assert_eq!(of("NVIDIA App", r"C:\Program Files\NVIDIA Corporation\NVIDIA App\CEF\NVIDIA App.exe"), Cat::System);
    }

    #[test]
    fn anything_unrecognised_is_other() {
        assert_eq!(cat("Qwertyuiop"), Cat::Other);
        assert_eq!(cat(""), Cat::Other);
        assert_eq!(of("", r"C:\Tools\thing.exe"), Cat::Other);
    }

    #[test]
    fn slugs_round_trip() {
        for c in ALL {
            assert_eq!(from_slug(c.slug()), Some(c));
        }
        assert_eq!(from_slug("nope"), None);
    }

    #[test]
    fn display_order_follows_the_user_prefs() {
        let order = vec!["dev".to_string(), "games".to_string(), "nope".to_string()];
        let hidden = std::collections::BTreeSet::from(["system".to_string()]);
        let v = display_order(&order, &hidden);
        assert_eq!(v[0], Cat::Dev);
        assert_eq!(v[1], Cat::Games);
        assert!(!v.contains(&Cat::System));
        assert_eq!(v.len(), 8);
        assert_eq!(*v.last().unwrap(), Cat::Other);
    }
}
