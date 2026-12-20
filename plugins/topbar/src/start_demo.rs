//! The made-up machine of the Start launcher's previews and tests: the apps, tabs, folders, recent files, desktops and account
//! of the "WinRust launcher overview" design. `topbar --render-panel <png> start` shows this and nothing of the machine it runs
//! on, so a published picture never carries somebody's own apps, files or name.
//!
//! An app is named `demo:<id>` here (where the machine's are named by a path), so nothing of it can be started or looked up.

use crate::apps::{App, Recent};
use crate::tabs::{Folder, Item, Tab, Tabs};
use crate::ui::start_panel::{Art, Data, FileArt};
use crate::ui::taskview::Desk;

const PREFIX: &str = "demo:";

// the tiles' colours (the design's `C` table): a gradient from the first down to the second
const DARK: (u32, u32) = (0x3d404b, 0x17181d);
const STEEL: (u32, u32) = (0xa9b1c4, 0x596178);
const ROSE: (u32, u32) = (0xff9cba, 0xd6507d);
const TEAL: (u32, u32) = (0x66d8c0, 0x21806c);
const AMBER: (u32, u32) = (0xffc56e, 0xdf861c);
const RED: (u32, u32) = (0xff8a8a, 0xcf3b45);
const LILAC: (u32, u32) = (0xd4bbff, 0x8a60e6);
const GREEN: (u32, u32) = (0x72e3a3, 0x21925a);
const SKY: (u32, u32) = (0x88ceff, 0x3a7de0);
const BLUE: (u32, u32) = (0x6eaaff, 0x2f5fc8);
const COBALT: (u32, u32) = (0x5aa9ff, 0x2f6fe0);
const ORANGE: (u32, u32) = (0xffad5c, 0xe8682a);
const VIOLET: (u32, u32) = (0xc3a0ff, 0x7c55e0);
const CORAL: (u32, u32) = (0xff8a65, 0xd6452b);
const PEACH: (u32, u32) = (0xffb38a, 0xc9572e);
const LIME: (u32, u32) = (0x8bd46a, 0x3f8f2e);
const MINT: (u32, u32) = (0x5bc8af, 0x24806e);
const SLATE: (u32, u32) = (0x9aa3b8, 0x596178);

const GIT: &str = "M6 3.5v10.5M18 9.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM6 19.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM18 9.5c0 4-4 5-10.5 5.5";

/// Every app of the design in the order "All apps" lists them (the apps of a folder stand where the folder does): its id, its
/// name, the line glyph of its tile and the tile's colours. The design shows the first eight with their real icons, which are
/// not WinRust's to ship: here each has a plain glyph on its own colour.
const APPS: [(&str, &str, &str, (u32, u32)); 37] = [
    ("claude", "Claude", "M12 3v6M12 15v6M3 12h6M15 12h6M5.6 5.6l4.3 4.3M14.1 14.1l4.3 4.3M18.4 5.6l-4.3 4.3M9.9 14.1l-4.3 4.3", (0xe8936f, 0xc15f3c)),
    ("files", "File manager", "M3.5 7.5A1.5 1.5 0 0 1 5 6h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z", (0x6aa6ff, 0x2f6fd8)),
    ("edge", "Microsoft Edge", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18", (0x39c6e0, 0x1a7fa6)),
    ("spotify", "Spotify", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM7.5 9.5c3-1 6.5-.7 9 .8M8 12.6c2.5-.8 5.3-.5 7.5.7M8.7 15.5c2-.5 3.9-.3 5.6.6", (0x3be07a, 0x14a348)),
    ("tm", "Task Manager", "M3 12h4l2.5-6 4 12 2.5-6h5", DARK),
    ("outlook", "Outlook", "M4 6h16v12H4zM4 7l8 6 8-6", (0x4a90e8, 0x1a57b8)),
    ("discord", "Discord", "M5 5h14a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-7l-4 4v-4H5a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM9 10.5h.01M15 10.5h.01", (0x7c86f7, 0x4450d8)),
    ("telegram", "Telegram", "M21 4L3 11l6 2.5M21 4l-4 15-8-5.5M21 4L9 13.5v5l3-3", (0x55bdf0, 0x1c8ad0)),
    ("settings", "Settings", crate::ui::icons::GEAR, STEEL),
    ("terminal", "Terminal", "M4 5h16v14H4zM7.5 10l3 2.5-3 2.5M13 15h4", DARK),
    ("photos", "Photos", "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9.5h.01", ROSE),
    ("disk", "Disk map", "M4 4h9v10H4zM15 4h5v6h-5zM15 12h5v8h-5zM4 16h9v4H4z", TEAL),
    // the folder "Craft"
    ("artcraft", "ArtCraft Launcher", "M14.5 4.5l5 5L10 19l-5.5 1 1-5.5zM12.5 6.5l5 5", BLUE),
    ("deckcraft", "DeckCraft", "M3 4h18M5 4v11h14V4M12 15v4M8.5 20h7M9 11l2-2 2 2 2-3", ORANGE),
    ("filmcraft", "FilmCraft", "M4 5h16v14H4zM8 5v14M16 5v14M4 9h4M4 15h4M16 9h4M16 15h4", VIOLET),
    ("gridcraft", "GridCraft", "M4 5h16v14H4zM4 10h16M4 15h16M10 5v14", GREEN),
    ("pdfcraft", "PdfCraft", "M6 3h8l4.5 4.5V21H6zM14 3v4.5h4.5M9 13h6M9 17h4", RED),
    ("photocraft", "PhotoCraft", "M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M16.5 6.5l.7 1.6 1.6.7-1.6.7-.7 1.6-.7-1.6-1.6-.7 1.6-.7z", SKY),
    // the folder "Developer"
    ("gitbash", "Git Bash", GIT, CORAL),
    ("gitgui", "Git GUI", GIT, PEACH),
    ("python", "Python 3.15", "M8.5 8l-4 4 4 4M15.5 8l4 4-4 4M13.5 5l-3 14", BLUE),
    ("node", "Node.js", "M12 2.8l8 4.6v9.2l-8 4.6-8-4.6V7.4zM9 9.5v5M15 9.5c-2 0-3 .5-3 1.5s1 1.5 3 2 0 2.5-3 1.5", LIME),
    ("android", "Android Studio", "M7.5 3h9A1.5 1.5 0 0 1 18 4.5v15a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 6 19.5v-15A1.5 1.5 0 0 1 7.5 3zM11 18h2", MINT),
    ("inno", "Inno Setup", "M12 3l8 4.5v9L12 21l-8-4.5v-9zM12 12l8-4.5M12 12v9M12 12L4 7.5", SLATE),
    ("notepad", "Notepad", "M6 3h9l3 3v15H6zM9 9h6M9 13h6M9 17h4", AMBER),
    ("calendar", "Calendar", "M4 6h16v14H4zM4 10h16M8 3v4M16 3v4", RED),
    ("camera", "Camera", "M4 8h4l2-3h4l2 3h4v11H4zM12 16.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z", DARK),
    ("paint", "Paint", "M12 21a9 9 0 1 1 9-9c0 2-1.5 3-3 3h-2a2 2 0 0 0-1.5 3.3A2 2 0 0 1 12 21zM7.5 11h.01M10 7.5h.01M14.5 7.5h.01", LILAC),
    ("maps", "Maps", "M9 4L3 6v14l6-2 6 2 6-2V4l-6 2zM9 4v14M15 6v14", GREEN),
    ("weather", "Weather", "M7 18a4 4 0 0 1-.5-8 5.5 5.5 0 0 1 10.6-1.3A4.5 4.5 0 0 1 17 18z", SKY),
    ("store", "Store", "M4 8h16l-1 12H5zM9 8V6a3 3 0 0 1 6 0v2", BLUE),
    // the folder "Utilities"
    ("calc", "Calculator", "M6 3h12v18H6zM9 7h6M9 11h.01M12 11h.01M15 11h.01M9 14h.01M12 14h.01M15 14h.01M9 17h.01M12 17h.01M15 17h.01", DARK),
    ("clock", "Clock", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2", DARK),
    ("snip", "Snipping", "M6 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.1 7.9L20 20M8.1 16.1L20 4", ROSE),
    ("rec", "Recorder", "M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM5 11a7 7 0 0 0 14 0M12 18v3", RED),
    ("cpanel", "Control Panel", "M4 7h10M18 7h2M4 17h2M10 17h10M14 5v4M6 15v4", COBALT),
    ("a11y", "Accessibility", "M12 5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM5 8l7 1.5L19 8M12 9.5V15M9 21l3-6 3 6", BLUE),
];

/// Made-up Steam games (neutral names, app ids no game has) for the states that show games: the id, the name, a line glyph and the
/// tile's colours. In the grid they stand where the machine's would, among the apps after the built-in ones.
const GAMES: [(u32, &str, &str, (u32, u32)); 3] = [
    (990_001, "Ember Grove", "M12 3c3 4 5 6 5 10a5 5 0 0 1-10 0c0-4 2-6 5-10zM12 21v-3", ORANGE),
    (990_002, "Quiet Orchard", "M12 21v-8M12 13c-4 0-6-3-6-7 4 0 6 3 6 7zM12 13c4 0 6-3 6-7-4 0-6 3-6 7z", GREEN),
    (990_003, "Tidal Arcade", "M3 8c3-3 6-3 9 0s6 3 9 0M3 13c3-3 6-3 9 0s6 3 9 0M3 18c3-3 6-3 9 0s6 3 9 0", SKY),
];

/// The states that have the made-up games: `games*` and the menus of a game.
fn has_games(state: &str) -> bool {
    state.starts_with("games") || state.ends_with("-game")
}

/// The recent files of the design: name, folder, day (0 today, 1 yesterday, 2 earlier), time, is it a folder, and for a file
/// the two colours and the tag of its picture.
type File = (&'static str, &'static str, usize, &'static str, bool, Option<(u32, u32, &'static str)>);
const FILES: [File; 13] = [
    ("WinRust", r"C:\Projects", 0, "08:12", true, None),
    ("wallpaper.jpg", r"C:\Users\Alex\Downloads", 0, "07:58", false, Some((0x1d3a6e, 0x7fb2ff, "JPG"))),
    ("Screenshot 2026-11-26 194.png", r"C:\Users\Alex\Pictures\Screenshots", 0, "07:46", false, Some((0x2f5fc8, 0x9cc4ff, "PNG"))),
    ("mountains.jpg", r"C:\Users\Alex\Pictures", 0, "07:31", false, Some((0x21806c, 0x9be3cf, "JPG"))),
    ("config.toml", r"C:\", 0, "06:50", false, Some((0x6f7486, 0xc9cdd8, "TOML"))),
    ("Plan 2027.docx", r"C:\Users\Alex\Documents", 1, "18:44", false, Some((0x2f5fc8, 0x88aaf2, "W"))),
    ("README.md", r"C:\Projects\WinRust", 1, "18:20", false, Some((0x5f6677, 0xa9b0bf, "MD"))),
    ("invoice-november.pdf", r"C:\Users\Alex\Downloads", 1, "16:02", false, Some((0xb4232a, 0xf28b8f, "PDF"))),
    ("Budget 2027.xlsx", r"C:\Users\Alex\Documents", 1, "11:15", false, Some((0x16803c, 0x7fd39f, "X"))),
    ("Photos", r"D:\", 2, "Mon", true, None),
    ("aurora.jpg", r"C:\Users\Alex\Pictures", 2, "Mon", false, Some((0x7c55e0, 0xc3a0ff, "JPG"))),
    ("Inter-4.0.zip", r"C:\Users\Alex\Downloads", 2, "Sun", false, Some((0xb77a14, 0xf4c46a, "ZIP"))),
    ("install.log", r"C:\", 2, "Sun", false, Some((0x6f7486, 0xc9cdd8, "LOG"))),
];

fn key(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// The design's apps, in the order of "All apps".
#[must_use]
pub fn apps() -> Vec<App> {
    APPS.iter().map(|&(id, name, ..)| App { name: name.to_string(), path: key(id).encode_utf16().collect() }).collect()
}

/// The apps of a state: the design's, and in the states that have them the made-up games, after the built-in apps (where the machine's
/// own would stand in "All apps").
#[must_use]
pub fn apps_for(state: &str) -> Vec<App> {
    let mut v = apps();
    if has_games(state) {
        let games = GAMES.iter().map(|&(id, name, ..)| App { name: name.to_string(), path: winrust_common::steam::run_uri(id).encode_utf16().collect() });
        v.splice(12..12, games);
    }
    v
}

/// The tile of a demo app, by the name the tabs know it under (a game by its address).
#[must_use]
pub fn art(name: &str) -> Art {
    if let Some(id) = winrust_common::steam::appid_of_uri(name) {
        return GAMES.iter().find(|g| g.0 == id).map_or(Art::Wait, |&(_, _, d, (a, b))| Art::Tile(d, a, b));
    }
    let id = name.strip_prefix(PREFIX).unwrap_or(name);
    APPS.iter().find(|a| a.0.eq_ignore_ascii_case(id)).map_or(Art::Wait, |&(_, _, d, (a, b))| Art::Tile(d, a, b))
}

/// The picture of a demo file: `None` for a folder (and for anything that is not of the demo), which has the plain one.
#[must_use]
pub fn file_art(path: &str) -> Option<FileArt> {
    let name = path.rsplit('\\').next()?;
    let &(name, .., art) = FILES.iter().find(|f| f.0 == name)?;
    let (back, front, tag) = art?;
    let image = [".jpg", ".png"].iter().any(|e| name.ends_with(e));
    Some(FileArt { kind: if image { 2 } else { 1 }, back, front, tag })
}

fn path_of(f: &File) -> String {
    format!("{}\\{}", f.1.trim_end_matches('\\'), f.0)
}

/// The recent files, newest first (the shelf shows the first four of them).
#[must_use]
pub fn recent() -> Vec<Recent> {
    let day = |d: usize| ["Today", "Yesterday"].get(d).copied();
    FILES.iter().map(|f| Recent { name: f.0.to_string(), path: path_of(f), when: day(f.2).map_or_else(|| f.3.to_string(), |d| format!("{d}, {}", f.3)), day: f.2, dir: f.4 }).collect()
}

/// What the file search would answer for `q`: the demo files whose name has it.
#[must_use]
pub fn files_for(q: &str) -> Vec<(String, bool)> {
    let q = q.trim().to_lowercase();
    FILES.iter().filter(|f| !q.is_empty() && f.0.to_lowercase().contains(&q)).take(3).map(|f| (path_of(f), f.4)).collect()
}

fn folder(name: &str, apps: &[&str]) -> Item {
    Item::Folder(Folder { name: name.to_string(), apps: apps.iter().map(|a| key(a)).collect() })
}

fn tab(name: &str, apps: &[&str], folders: &[(usize, Item)]) -> Tab {
    let mut items: Vec<Item> = apps.iter().map(|a| Item::App(key(a))).collect();
    for (at, f) in folders {
        items.insert((*at).min(items.len()), f.clone());
    }
    Tab { name: name.to_string(), items, auto: None }
}

const UTILITIES: [&str; 6] = ["calc", "clock", "snip", "rec", "cpanel", "a11y"];

/// The tabs of a state of the design: none yet (`notabs`, and `welcome` with the card still shown), the five of the design, with
/// six more (`many`) or with an empty one (`empty`).
#[must_use]
pub fn tabs(state: &str) -> Tabs {
    let mut t = Tabs::memory();
    t.seen = state != "welcome";
    if matches!(state, "welcome" | "notabs") {
        return t;
    }
    t.all = vec![
        folder("Craft", &["artcraft", "deckcraft", "filmcraft", "gridcraft", "pdfcraft", "photocraft"]),
        folder("Developer", &["gitbash", "gitgui", "python", "node", "android", "inno"]),
        folder("Utilities", &UTILITIES),
    ];
    t.tabs = vec![
        tab("Work", &["claude", "files", "outlook", "notepad", "calendar"], &[(5, folder("Documents", &["deckcraft", "gridcraft", "pdfcraft"]))]),
        tab("Developer", &["terminal", "claude", "python", "node", "android", "inno"], &[(2, folder("Git", &["gitbash", "gitgui"]))]),
        tab("Craft", &["photos", "paint", "artcraft", "deckcraft", "filmcraft", "gridcraft", "pdfcraft", "photocraft"], &[]),
        tab("Internet", &["edge", "spotify", "outlook", "discord", "telegram", "maps", "weather"], &[]),
        tab("System", &["files", "tm", "settings", "disk", "camera", "store"], &[(6, folder("Utilities", &UTILITIES))]),
    ];
    match state {
        "many" => t.tabs.extend([
            tab("Games", &["spotify", "discord"], &[]),
            tab("Study", &["notepad", "calendar", "pdfcraft"], &[]),
            tab("Clients", &["outlook", "telegram"], &[]),
            tab("Media", &["photos", "camera", "filmcraft"], &[]),
            tab("Finance", &["gridcraft", "calc"], &[]),
            tab("Travel", &["maps", "weather"], &[]),
        ]),
        "empty" => t.tabs.push(tab("Games", &[], &[])),
        _ => {}
    }
    t
}

/// The desktops of the design: `n` of them, the first the current one, with the windows the design draws on the first three.
#[must_use]
pub fn desks(n: usize) -> Vec<Desk> {
    // left, top, width, height on a tile of 160 × 90
    const WINS: [&[(f32, f32, f32, f32)]; 3] = [&[(8.0, 8.0, 94.0, 60.0), (68.0, 24.0, 84.0, 54.0)], &[(14.0, 8.0, 132.0, 68.0)], &[(8.0, 9.0, 70.0, 66.0), (82.0, 9.0, 70.0, 66.0)]];
    (0..n)
        .map(|i| Desk {
            name: format!("Desktop {}", i + 1),
            current: i == 0,
            wallpaper: String::new(),
            // as fractions of the screen, which the tile draws in its inner part (8 px in, 12 above its foot)
            wins: WINS.get(i).map_or_else(Vec::new, |w| w.iter().map(|&(l, t, w, h)| (0, ((l - 8.0) / 144.0, (t - 8.0) / 70.0, w / 144.0, h / 70.0))).collect()),
            icons: Vec::new(),
            own_wall: false,
        })
        .collect()
}

/// Everything the launcher shows in a state of the design (see [`tabs`]; `norecent` has no recent files), with `n_desks`
/// desktops. Nothing of the machine is in it.
#[must_use]
pub fn data(state: &str, n_desks: usize) -> Data {
    Data {
        tabs: tabs(state),
        apps: Some(apps_for(state)),
        recent: if state == "norecent" { Vec::new() } else { recent() },
        user: ("Alex".to_string(), "Local account".to_string()),
        desks: desks(n_desks),
        can_add_desk: n_desks < 4,
        on_desk: std::rc::Rc::new(|_| {}),
    }
}
