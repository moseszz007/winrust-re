//! topbar: which app a window belongs to. The window of a helper process (Steam's steamwebhelper.exe, a Squirrel app's versioned
//! exe, a Java app under javaw.exe, a Store app in ApplicationFrameHost) is not the app's own exe: pinning that exe starts nothing
//! and names the button after the helper. [`resolve`] finds the app the window stands for, in this order:
//!   a. what the window says itself: RelaunchCommand (with its display name and icon), then its AppUserModelID (or the package's
//!      own) matched to a Start menu shortcut that carries it or to an app of the Apps folder (a Store app);
//!   b. a Start menu shortcut of the app: one whose target is the window's exe, or the exe of an ancestor process of the same
//!      install tree (`steamwebhelper.exe` <- `steam.exe`), or an exe next to it / in its parent folder (Squirrel:
//!      `discord\app-1.0.9\Discord.exe` <- `discord\Update.exe --processStart Discord.exe`);
//!   c. the ancestor exe itself, named by its product name;
//!   d. the window's own exe, as before.
//! The resolution is a pure function over what was read ([`Window`], the shortcuts, the Store apps); the reading is below it
//! ([`of`] for a window, cached). The result names the pin's target, its name and icon, and the running button's label and group.
use super::*;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------------------------------------------------
// the pure part

/// One process of a window's chain: its exe (lower-case path) and what it was started with (`None` = could not be read).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Proc {
    pub exe: String,
    pub args: Option<String>,
}

/// What a window says about how to start its app again (System.AppUserModel.Relaunch*), the values as the app wrote them.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Relaunch {
    pub command: String,
    /// The display name, already a plain string (`@dll,-12` resources are loaded by the reader).
    pub name: String,
    /// "path[,index]" of the icon.
    pub icon: String,
}

/// What was read of a window: its process and the parents, its properties.
#[derive(Clone, Debug, Default)]
pub(crate) struct Window {
    /// `[the window's process, its parent, the parent's parent...]`; as far as they could be read.
    pub chain: Vec<Proc>,
    /// The window's own AppUserModelID ("" = none).
    pub aumid: String,
    pub relaunch: Option<Relaunch>,
    /// The AppUserModelID of the package the process runs in (a Store app's), "" for a plain process.
    pub pkg_aumid: String,
}

/// A Start menu shortcut, read once.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Link {
    pub path: String,
    pub name: String,
    /// Lower-case exe path, "" if it has none (a Store app's).
    pub target: String,
    pub args: String,
    pub aumid: String,
}

/// An app of the shell's Apps folder: the Store apps and the apps that carry an explicit AppUserModelID.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Store {
    pub id: String,
    pub name: String,
}

/// What the machine has to offer: the Start menu shortcuts, the Apps folder and Steam's installed games.
#[derive(Default)]
pub(crate) struct Known {
    pub links: Vec<Link>,
    pub store: Vec<Store>,
    pub games: Vec<winrust_common::steam::Game>,
}

/// What starts the app (and what a pin of it holds).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Launch {
    /// A shortcut file: pinned as a copy of it, so its target, arguments and icon stay.
    Lnk(String),
    /// A Store app: started by its app id, as the launcher does.
    Aumid(String),
    /// A Steam game: started by Steam (`steam://rungameid/<id>`), as its Start entry is. The game's own exe started outside Steam
    /// often fails (no overlay, no login, no cloud saves).
    Steam(u32),
    Exe { exe: String, args: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Via {
    Relaunch,
    Aumid,
    Shortcut,
    Ancestor,
    Own,
    /// The window's exe lives in the folder of a game of Steam's library.
    Game,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Resolved {
    pub name: String,
    pub launch: Launch,
    /// The exe the app is known by on the bar (lower-case): what a pin's target is compared with, and what the windows of the app
    /// are grouped by.
    pub exe: String,
    pub args: String,
    /// The window's own AppUserModelID, lower-case.
    pub aumid: String,
    /// What the shell is asked for the icon: a shortcut, `shell:AppsFolder\<id>` or an exe.
    pub icon_from: String,
    pub via: Via,
    /// `icon_from` is the icon the window names itself (RelaunchIconResource without a command): it wins over the exe's (#591).
    pub named_icon: bool,
}

pub(crate) fn dir_of(p: &str) -> &str {
    p.rsplit_once('\\').map_or("", |x| x.0)
}

fn file_of(p: &str) -> &str {
    p.rsplit('\\').next().unwrap_or(p)
}

/// "steamwebhelper.exe" -> "Steamwebhelper".
pub(crate) fn stem_title(exe: &str) -> String {
    let f = file_of(exe);
    let f = f.rsplit_once('.').map_or(f, |(a, _)| a);
    f.chars().take(1).flat_map(char::to_uppercase).chain(f.chars().skip(1)).collect()
}

/// A folder that many unrelated programs share (a drive, the Windows folder, Program Files, the user's AppData): sharing it makes
/// two exes neighbours of no one.
fn too_broad(dir: &str) -> bool {
    let d = dir.trim_end_matches('\\').to_lowercase();
    let Some((_, tail)) = d.split_once('\\') else { return true }; // "c:" or ""
    matches!(tail, "windows" | "windows\\system32" | "windows\\syswow64" | "program files" | "program files (x86)" | "programdata" | "users" | "program files\\windowsapps")
        || tail.ends_with("\\appdata\\local")
        || tail.ends_with("\\appdata\\roaming")
        || tail.ends_with("\\appdata\\local\\programs")
        || (tail.starts_with("users\\") && !tail["users\\".len()..].contains('\\'))
}

/// `a` is `b`, or lies under it (whole folder names).
fn under(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.len() > b.len() && a.is_char_boundary(b.len()) && a[..b.len()].eq_ignore_ascii_case(b) && a[b.len()..].starts_with('\\')
}

/// Two exes of one install: one's folder is the other's, or lies under it, and that folder is not one everything shares.
fn same_tree(a: &str, b: &str) -> bool {
    let (da, db) = (dir_of(a), dir_of(b));
    let (short, long) = if da.len() <= db.len() { (da, db) } else { (db, da) };
    under(long, short) && !too_broad(short)
}

/// What an exe's version resource says it is: the product and the company ("" = not said).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ident {
    pub product: String,
    pub company: String,
}

impl Ident {
    fn known(&self) -> bool {
        !generic_product(&self.product)
    }
}

/// Two identities of one program: the same company (or one that does not say) and one product name that begins with the other
/// ("Steam" and "Steam Client WebHelper"). Another company, or an unrelated product (a game that Steam runs), is another program.
fn related(a: &Ident, b: &Ident) -> bool {
    if !a.known() || !b.known() {
        return false;
    }
    let (pa, pb) = (a.product.trim().to_lowercase(), b.product.trim().to_lowercase());
    let (ca, cb) = (a.company.trim().to_lowercase(), b.company.trim().to_lowercase());
    let words = pa == pb || pb.starts_with(&format!("{pa} ")) || pa.starts_with(&format!("{pb} "));
    words && (ca.is_empty() || cb.is_empty() || ca == cb)
}

/// Folders that hold other programs' files, not the app's own: a program under one of them was not made by the app above it.
fn content_dir(name: &str) -> bool {
    matches!(name.to_lowercase().as_str(), "steamapps" | "apps" | "games" | "game" | "plugins" | "extensions" | "mods" | "workshop" | "library" | "common")
}

/// `c` is a helper of the program `a` that started it, not another program that `a` merely launched. The version resources are the
/// signal (Steam's own helper says it is part of Steam, a game that Steam started says it is another product); the folders support
/// it: the two share an install tree, and when a resource says nothing, only a helper at most one folder away, with no folder of
/// content between.
fn helper_of(c: &str, a: &str, ident: &dyn Fn(&str) -> Ident) -> bool {
    if !same_tree(c, a) {
        return false;
    }
    let (ic, ia) = (ident(c), ident(a));
    if ic.known() && ia.known() {
        return related(&ic, &ia);
    }
    let (dc, da) = (dir_of(c), dir_of(a));
    let (short, long) = if dc.len() <= da.len() { (dc, da) } else { (da, dc) };
    let between: Vec<&str> = long[short.len()..].split('\\').filter(|s| !s.is_empty()).collect();
    between.len() <= 1 && !between.iter().any(|s| content_dir(s)) && !content_dir(short.rsplit('\\').next().unwrap_or(""))
}

/// The processes of the chain that belong to the window's own program: the process itself, then the parents as long as each one is
/// the one before it's program ([`helper_of`]; a parent in Explorer's folder is the shell that started it, not the app).
fn tree<'a>(chain: &'a [Proc], ident: &dyn Fn(&str) -> Ident) -> &'a [Proc] {
    let mut n = chain.len().min(1);
    while n < chain.len() && helper_of(&chain[n - 1].exe, &chain[n].exe, ident) {
        n += 1;
    }
    &chain[..n]
}

/// The arguments a pin may keep that a window (or its process) gave: the ones an installed Start shortcut of the exe has, and the
/// switches that only choose a profile or a web app (`--profile-directory=`, `--app-id=`). Anything else (a token, a session id, a
/// path of a file) is not written into a pin that lasts.
pub(crate) fn safe_args(args: &str, links: &[Link], exe: &str) -> String {
    let clean = |t: &str| t.replace('"', "").to_lowercase();
    let known: Vec<String> = links.iter().filter(|l| l.target == exe).flat_map(|l| split_tokens(&l.args)).map(|t| clean(&t)).collect();
    split_tokens(args)
        .into_iter()
        .filter(|t| {
            let c = clean(t);
            c.starts_with("--profile-directory=") || c.starts_with("--app-id=") || known.contains(&c)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A command line's arguments apart, at spaces outside quotes, each as it was written (quotes kept).
fn split_tokens(s: &str) -> Vec<String> {
    let (mut v, mut cur, mut quoted) = (Vec::new(), String::new(), false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    v.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    v
}

/// The arguments as a program receives them: apart, with the quotes taken off.
pub(crate) fn args_vec(s: &str) -> Vec<String> {
    split_tokens(s).into_iter().map(|t| t.replace('"', "")).collect()
}

/// Two sets of arguments start the same app: a browser's default profile is the one it starts with no argument at all, so a pin made
/// from its window (`--profile-directory=Default`) and its Start menu shortcut (none) are one.
pub(crate) fn same_args(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.split_whitespace().filter(|w| !w.eq_ignore_ascii_case("--profile-directory=default")).collect::<Vec<_>>().join(" ").to_lowercase();
    norm(a) == norm(b)
}

fn norm_args(a: &str) -> String {
    a.replace('"', "").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// How well a shortcut's arguments say it is the one the process was started from: 3 the same, 2 the process has them among its
/// own, 1 the shortcut has none, 0 other arguments.
fn args_score(link: &str, process: Option<&str>) -> u8 {
    let l = norm_args(link);
    match process.map(norm_args) {
        Some(p) if !l.is_empty() && p == l => 3,
        Some(p) if !l.is_empty() && p.contains(&l) => 2,
        _ if l.is_empty() => 1,
        _ => 0,
    }
}

/// The shortcut whose target is `exe`; of several (two browser profiles, two Java apps under one javaw.exe) the one whose arguments
/// match what the process was started with, else the first. A host (javaw.exe runs any Java app) takes no shortcut of other arguments.
fn by_target<'a>(links: &'a [Link], p: &Proc) -> Option<&'a Link> {
    let host = is_host(&p.exe);
    let mut best: Option<(&Link, u8)> = None;
    for l in links.iter().filter(|l| !l.target.is_empty() && l.target == p.exe) {
        let s = args_score(&l.args, p.args.as_deref());
        if best.is_none_or(|b| s > b.1) {
            best = Some((l, s));
        }
    }
    best.filter(|b| !host || b.1 > 0).map(|b| b.0)
}

/// A shortcut to another exe of the same folder or the parent folder that starts this one: Squirrel's `Update.exe --processStart
/// App.exe` (it stands in the parent of the `app-1.2.3` folder the running exe lives in) names the exe in its arguments, or the
/// shortcut's exe says it is the same program (the same company, a product named alike). A shortcut that is merely near ("Foo Help"
/// beside foo.exe) is no one's.
fn near<'a>(links: &'a [Link], p: &Proc, ident: &dyn Fn(&str) -> Ident) -> Option<&'a Link> {
    let (dir, file) = (dir_of(&p.exe), file_of(&p.exe).to_lowercase());
    let parent = dir_of(dir);
    links
        .iter()
        .filter(|l| l.target.ends_with(".exe") && l.target != p.exe)
        .filter(|l| {
            let ld = dir_of(&l.target);
            (ld.eq_ignore_ascii_case(dir) || ld.eq_ignore_ascii_case(parent)) && !too_broad(ld)
        })
        .find(|l| split_tokens(&norm_args(&l.args)).iter().any(|t| *t == file || t.ends_with(&format!("={file}"))) || related(&ident(&p.exe), &ident(&l.target)))
}

/// "\"C:\x\app.exe\" --flag" -> ("c:\x\app.exe", "--flag"). None when no exe stands at its start.
pub(crate) fn split_command(cmd: &str) -> Option<(String, String)> {
    let c = cmd.trim();
    let (exe, rest) = if let Some(q) = c.strip_prefix('"') {
        q.split_once('"')?
    } else {
        let low = c.to_lowercase();
        let end = low.match_indices(".exe").map(|(i, _)| i + 4).find(|&e| low[e..].chars().next().is_none_or(char::is_whitespace))?;
        c.split_at(end)
    };
    let exe = exe.trim();
    exe.to_lowercase().ends_with(".exe").then(|| (exe.to_lowercase(), rest.trim().to_string()))
}

/// An installed web app (a Chromium PWA): its app id names it (`pwa:...`, `..._crx_...`) or its shortcut starts the browser
/// with `--app-id=...`. Its own icon is the shortcut's, not the browser's that the exe and the Apps folder return.
pub(crate) fn is_pwa_link(l: &Link, id: &str) -> bool {
    let id = id.to_lowercase();
    id.starts_with("pwa:") || id.contains("_crx_") || l.args.to_lowercase().split_whitespace().any(|a| a == "--app-id" || a.starts_with("--app-id="))
}

/// "path,index" -> the path, when the index is the first icon (the shell is asked for a file's icon, not for the n-th).
fn icon_file(icon: &str) -> Option<String> {
    let (path, idx) = icon.rsplit_once(',').map_or((icon, "0"), |(p, i)| (p, i.trim()));
    let path = path.trim().trim_matches('"');
    (matches!(idx, "0" | "-0") && !path.is_empty()).then(|| path.to_lowercase())
}

/// A product name that says nothing about the app ("Microsoft® Windows® Operating System").
fn generic_product(n: &str) -> bool {
    let l = n.to_lowercase();
    l.trim().is_empty() || l.contains("operating system") || l.starts_with("microsoft") && l.contains("windows")
}

/// Whether the arguments of the window's process decide the answer: an exe that two shortcuts start with different arguments (two
/// browser profiles), or that hosts apps (javaw.exe: the shortcut that is its own is the one with its jar).
fn needs_args(w: &Window, known: &Known, ident: &dyn Fn(&str) -> Ident) -> bool {
    tree(&w.chain, ident).iter().any(|p| {
        let n = known.links.iter().filter(|l| l.target == p.exe).count();
        n >= 2 || n == 1 && is_host(&p.exe)
    })
}

/// Which app a window stands for. `ident` reads an exe's product and company (empty = none).
pub(crate) fn resolve(w: &Window, known: &Known, ident: &dyn Fn(&str) -> Ident) -> Resolved {
    let r = resolve_app(w, known, ident);
    // a window that names its icon but no command (two profiles of one app) still looks like itself (#591)
    match w.relaunch.as_ref().filter(|x| r.via != Via::Relaunch && x.command.is_empty()).and_then(|x| icon_file(&x.icon)) {
        Some(icon) => Resolved { icon_from: icon, named_icon: true, ..r },
        None => r,
    }
}

fn resolve_app(w: &Window, known: &Known, ident: &dyn Fn(&str) -> Ident) -> Resolved {
    let own = w.chain.first().cloned().unwrap_or_default();
    let aumid = w.aumid.to_lowercase();
    let res = |name: String, launch: Launch, exe: &str, args: &str, icon_from: String, via| Resolved { name, launch, exe: exe.to_lowercase(), args: args.to_string(), aumid: aumid.clone(), icon_from, via, named_icon: false };
    let from_link = |l: &Link, via| res(l.name.clone(), Launch::Lnk(l.path.clone()), &l.target, &l.args, l.path.clone(), via);

    // 0. a game of Steam's library: the window's own exe is in the game's folder. The library names it, its windows are one app, and
    // pinning it pins Steam's address. (A game is not Steam, though Steam started it: this is why it is asked before the ancestors.)
    if let Some(g) = winrust_common::steam::owner(&known.games, &own.exe) {
        return res(g.name.clone(), Launch::Steam(g.appid), &own.exe, "", own.exe.clone(), Via::Game);
    }
    // a. the window's own word
    if let Some(r) = &w.relaunch
        && let Some((exe, args)) = split_command(&r.command)
    {
        // what a window writes there may carry a token or a session: an installed shortcut of the exe that starts it the same way is the
        // pin, else the exe with only the arguments that are safe to keep (see `safe_args`)
        let safe = safe_args(&args, &known.links, &exe);
        if let Some(l) = known.links.iter().find(|l| l.target == exe && same_args(&l.args, &safe)) {
            return from_link(l, Via::Relaunch);
        }
        let name = if r.name.is_empty() { stem_title(&exe) } else { r.name.clone() };
        let icon = icon_file(&r.icon).unwrap_or_else(|| exe.clone());
        return res(name, Launch::Exe { exe: exe.clone(), args: safe.clone() }, &exe, &safe, icon, Via::Relaunch);
    }
    let id = if w.aumid.is_empty() { &w.pkg_aumid } else { &w.aumid };
    if !id.is_empty() {
        if let Some(l) = known.links.iter().find(|l| l.aumid.eq_ignore_ascii_case(id)) {
            // a shortcut with no exe of its own (a Store app's) is started by its id
            let r = from_link(l, Via::Aumid);
            // an installed web app (Chromium PWA): the browser exe gives the browser's icon; its shortcut names the app's own
            let r = if is_pwa_link(l, id) { Resolved { icon_from: l.path.clone(), named_icon: true, ..r } } else { r };
            return if l.target.is_empty() { Resolved { launch: Launch::Aumid(id.clone()), exe: own.exe.clone(), ..r } } else { r };
        }
        if let Some(s) = known.store.iter().find(|s| s.id.eq_ignore_ascii_case(id)) {
            // named_icon: the icon is the AppsFolder entry's (the app's own), never the host browser's or exe's the window runs in —
            // installed PWAs and packaged Store apps share msedge.exe/chrome.exe or ApplicationFrameHost with other apps
            return Resolved { named_icon: true, ..res(s.name.clone(), Launch::Aumid(s.id.clone()), &own.exe, "", format!(r"shell:AppsFolder\{}", s.id), Via::Aumid) };
        }
    }

    // b. a Start menu shortcut of the app
    let chain = tree(&w.chain, ident);
    if let Some(l) = chain.iter().find_map(|p| by_target(&known.links, p)).or_else(|| chain.iter().find_map(|p| near(&known.links, p, ident))) {
        return from_link(l, Via::Shortcut);
    }
    // c. the ancestor itself
    if let Some(top) = chain.last().filter(|_| chain.len() > 1) {
        let n = ident(&top.exe).product;
        let name = if generic_product(&n) { stem_title(&top.exe) } else { n };
        return res(name, Launch::Exe { exe: top.exe.clone(), args: String::new() }, &top.exe, "", top.exe.clone(), Via::Ancestor);
    }
    // d. the window's exe, with the arguments of its process that are safe to keep
    let args = safe_args(own.args.as_deref().unwrap_or_default(), &known.links, &own.exe);
    res(stem_title(&own.exe), Launch::Exe { exe: own.exe.clone(), args: args.clone() }, &own.exe, &args, own.exe.clone(), Via::Own)
}

impl Resolved {
    /// What `open` is handed: the shortcut, `shell:AppsFolder\<id>`, or the exe (its arguments go by [`Resolved::start`]).
    pub(crate) fn open_target(&self) -> String {
        match &self.launch {
            Launch::Lnk(p) => p.clone(),
            Launch::Aumid(id) => format!(r"shell:AppsFolder\{id}"),
            Launch::Steam(id) => winrust_common::steam::run_uri(*id),
            Launch::Exe { exe, .. } => exe.clone(),
        }
    }

    /// What the windows of one app are grouped by (the window's own AppUserModelID tells two web apps of one browser apart). Of a host
    /// (javaw.exe runs any Java app) the shortcut or the arguments tell the apps apart too.
    pub(crate) fn group(&self) -> String {
        // the launcher and the game of one Steam game (different exes) are one app
        if let Launch::Steam(id) = &self.launch {
            return format!("steam|{id}");
        }
        let host = if is_host(&self.exe) { format!("|{}|{}", self.open_target().to_lowercase(), self.args.to_lowercase()) } else { String::new() };
        format!("{}|{}{host}", self.exe, self.aumid)
    }

    /// Starts the app as the user: a shortcut or a Store app as `open` does, an exe with its arguments under the user's normal token
    /// (the bar may run elevated).
    pub(crate) unsafe fn start(&self) {
        if let Launch::Exe { exe, args } = &self.launch
            && !args.is_empty()
            && winrust_common::proc::spawn_as_user(std::path::Path::new(exe), &args_vec(args)).is_ok()
        {
            return;
        }
        open(&wide(&self.open_target()));
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// the reading

fn prop_text(ps: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, pid: u32) -> String {
    use windows::{Win32::{Foundation::PROPERTYKEY, System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc}}, core::GUID};
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid };
    // SAFETY: the string is allocated by the call, copied and freed here.
    unsafe {
        let Ok(v) = ps.GetValue(&key) else { return String::new() };
        let Ok(p) = PropVariantToStringAlloc(&v) else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// A resource string ("@C:\x\app.dll,-101") loaded, or the text itself.
unsafe fn load_text(s: &str) -> String {
    if !s.starts_with('@') {
        return s.to_string();
    }
    let mut b = [0u16; 260];
    if windows_sys::Win32::UI::Shell::SHLoadIndirectString(wide(s).as_ptr(), b.as_mut_ptr(), b.len() as u32, null_mut()) >= 0 { wstr_of(&b) } else { String::new() }
}

/// The relaunch properties of a window (None when it sets neither a command nor an icon; an empty command when only the icon).
unsafe fn relaunch_of(h: HWND) -> Option<Relaunch> {
    use windows::Win32::{Foundation::HWND as WHWND, UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow};
    let ps = SHGetPropertyStoreForWindow::<windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore>(WHWND(h)).ok()?;
    let command = expand_env(&prop_text(&ps, 2)); // RelaunchCommand
    let icon = expand_env(&prop_text(&ps, 3)); // RelaunchIconResource
    // an app that sets no command (or one that is not a file here) leaves the question to the rules below, but keeps its icon (#591)
    let ok = split_command(&command).is_some_and(|(exe, _)| std::path::Path::new(&exe).is_file());
    (ok || icon_file(&icon).is_some()).then(|| Relaunch { command: if ok { command } else { String::new() }, icon, name: load_text(&prop_text(&ps, 4)) })
}

/// The package a process runs in, as an AppUserModelID ("" for a plain process).
unsafe fn package_aumid(pid: u32) -> String {
    use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    let p = OpenProcess(0x1000, 0, pid);
    if p.is_null() {
        return String::new();
    }
    let (mut b, mut n) = ([0u16; 130], 130u32);
    let rc = GetApplicationUserModelId(p, &mut n, b.as_mut_ptr());
    CloseHandle(p);
    if rc == 0 { wstr_of(&b) } else { String::new() }
}

thread_local! {
    static SNAP: RefCell<(u64, HashMap<u32, u32>)> = RefCell::new((0, HashMap::new())); // when, pid -> parent pid
}

/// The parent of a process, from a snapshot of all of them kept for a second or two.
unsafe fn parent_of(pid: u32) -> Option<u32> {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let now = now_ms();
    if SNAP.with_borrow(|s| now.saturating_sub(s.0) > 1500 || !s.1.contains_key(&pid)) {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut m = HashMap::new();
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(s, &mut e) != 0;
        while ok {
            m.insert(e.th32ProcessID, e.th32ParentProcessID);
            ok = Process32NextW(s, &mut e) != 0;
        }
        CloseHandle(s);
        SNAP.set((now, m));
    }
    SNAP.with_borrow(|s| s.1.get(&pid).copied())
}

unsafe fn created(pid: u32) -> Option<u64> {
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    let p = OpenProcess(0x1000, 0, pid);
    if p.is_null() {
        return None;
    }
    let (mut c, mut x, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
    let ok = GetProcessTimes(p, &mut c, &mut x, &mut k, &mut u) != 0;
    CloseHandle(p);
    ok.then(|| (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
}

pub(crate) fn exe_of_pid(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
    // SAFETY: a query into a local buffer; a failure leaves the length untouched and is not read.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(p);
        (ok && n as usize <= b.len()).then(|| String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
    }
}

/// The window's process and its parents (at most eight): a parent that is gone and whose number someone else has now (it started
/// after its child) ends the chain.
unsafe fn chain_of(pid: u32) -> Vec<Proc> {
    let mut v = Vec::new();
    let (mut cur, mut born) = (pid, created(pid));
    while v.len() < 8 {
        let Some(exe) = exe_of_pid(cur) else { break };
        v.push(Proc { exe, args: None });
        let Some(parent) = parent_of(cur).filter(|&p| p != 0 && p != cur) else { break };
        let (pb, cb) = (created(parent), born);
        if pb.is_none() || cb.is_none() || pb > cb {
            break;
        }
        (cur, born) = (parent, pb);
    }
    v
}

/// What a process was started with, read from its memory: only when it matters (see [`needs_args`]) or for a pin, so that nothing
/// (an anti-cheat, an EDR) sees the bar reading every process.
fn args_of_pid(pid: u32) -> Option<String> {
    winrust_common::proc::cmdline(pid).map(|c| args_of_cmdline(&c))
}

thread_local! {
    static IDENTS: RefCell<HashMap<String, Ident>> = RefCell::new(HashMap::new());
}

/// What an exe's version resource says it is ("Steam", "Valve Corporation"), read once per exe.
fn ident_of(exe: &str) -> Ident {
    if let Some(i) = IDENTS.with_borrow(|m| m.get(exe).cloned()) {
        return i;
    }
    let read = |key| notify::version_string(exe, key).unwrap_or_default();
    let i = Ident { product: read("ProductName"), company: read("CompanyName") };
    IDENTS.with_borrow_mut(|m| {
        if m.len() > 512 {
            m.clear();
        }
        m.insert(exe.to_string(), i.clone());
    });
    i
}

/// A Start menu shortcut read: its target, arguments and AppUserModelID.
unsafe fn read_link(path: &str, name: &str) -> Link {
    let w = wide(path);
    Link { path: path.to_string(), name: name.to_string(), target: lnk_target(&w), args: lnk_args(&w), aumid: lnk_aumid(&w) }
}

/// The shortcuts of the Start menu and the Apps folder entries, read from what `apps::load` listed.
pub(crate) unsafe fn read_known() -> Known {
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // a thread of its own
    let mut k = Known::default();
    for a in apps::all() {
        let path = wstr_of(&a.path);
        if let Some(id) = path.strip_prefix(r"shell:AppsFolder\") {
            k.store.push(Store { id: id.to_string(), name: a.name });
        } else if path.to_lowercase().ends_with(".lnk") {
            k.links.push(read_link(&path, &a.name));
        }
    }
    k.games = apps::games();
    // the Apps folder also lists what the Start menu has shortcuts for; the ones that carry an id answer to it, the rest are
    // plain apps found already
    for (name, id) in apps::apps_folder() {
        if !k.store.iter().any(|s| s.id.eq_ignore_ascii_case(&id)) && (id.contains('!') || id.contains('.') && !id.contains('\\')) {
            k.store.push(Store { id, name });
        }
    }
    k
}

static KNOWN: Mutex<Option<(u32, u64, Arc<Known>)>> = Mutex::new(None); // the app list's generation it was read at, when, what
static READING: AtomicBool = AtomicBool::new(false);

/// What the machine has: read on a thread of its own once the app list is there, and again (at most once a minute) when the list
/// changed. Until the first reading is done: `None`.
fn known() -> Option<Arc<Known>> {
    let (gen_, now) = (apps::GEN.load(Relaxed), unsafe { now_ms() });
    let cur = KNOWN.lock().unwrap().clone();
    let stale = cur.as_ref().is_none_or(|c| c.0 != gen_ && now.saturating_sub(c.1) > 60_000);
    if stale && gen_ > 0 && !READING.swap(true, Relaxed) {
        thread::spawn(move || {
            // SAFETY: COM is initialised for this thread alone.
            let k = unsafe { read_known() };
            *KNOWN.lock().unwrap() = Some((gen_, unsafe { now_ms() }, Arc::new(k)));
            READING.store(false, Relaxed);
        });
    }
    cur.map(|c| c.2)
}

/// The same, read on this thread (the live test).
#[cfg(test)]
pub(crate) unsafe fn known_now() -> Arc<Known> {
    let k = Arc::new(read_known());
    *KNOWN.lock().unwrap() = Some((apps::GEN.load(Relaxed), now_ms(), k.clone()));
    k
}

/// What is read of a window; `with_args` also reads what its process was started with. The window's own properties are given: they
/// are read on a worker (see [`props_for`]).
pub(crate) unsafe fn window_facts(h: HWND, aumid: &str, with_args: bool, relaunch: Option<Relaunch>) -> Window {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let mut chain = chain_of(pid);
    if let (true, Some(own)) = (with_args, chain.first_mut()) {
        own.args = args_of_pid(pid);
    }
    Window { chain, aumid: aumid.to_string(), relaunch, pkg_aumid: package_aumid(pid) }
}

// A window's own properties (its relaunch command) are asked of the window, and a window that is hung does not answer: the bar's
// thread never asks. A thread of its own reads them (one per window at a time, none for a hung one) and leaves the answer here; the
// bar uses what is known, the exe rules until then, and takes the answer when it is there.

/// What a window answered: for which process (its number and start time: a number alone is reused), when, how often it was asked.
struct Asked {
    pid: u32,
    born: u64,
    when: u64,
    reads: u8,
    relaunch: Option<Relaunch>,
}

static PROPS: Mutex<Option<HashMap<usize, Asked>>> = Mutex::new(None);
static PENDING: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// A read of window `k` may begin: none is out for it. (The caller ends it with [`end_read`].)
fn begin_read(pending: &mut Vec<usize>, k: usize) -> bool {
    if pending.contains(&k) {
        return false;
    }
    pending.push(k);
    true
}

fn end_read(pending: &mut Vec<usize>, k: usize) {
    pending.retain(|&p| p != k);
}

/// Whether the properties of a window are to be read (again): never read, or read once and said nothing (apps set them shortly after
/// they start: asked again after 4 s), or old (30 s).
fn props_due(read: Option<(u64, u8, bool)>, now: u64) -> bool {
    match read {
        None => true,
        Some((when, reads, has)) => {
            let age = now.saturating_sub(when);
            age > 30_000 || (!has && reads < 2 && age > 4000)
        }
    }
}

/// The relaunch properties of window `h` as they are known (and when they were read, 0 = never); asks for them on a worker when they
/// are due.
unsafe fn props_for(h: HWND, pid: u32, born: u64) -> (Option<Relaunch>, u64) {
    let now = now_ms();
    let (cur, due) = {
        let g = PROPS.lock().unwrap();
        let e = g.as_ref().and_then(|m| m.get(&(h as usize))).filter(|e| e.pid == pid && e.born == born);
        (e.map(|e| (e.relaunch.clone(), e.when)), props_due(e.map(|e| (e.when, e.reads, e.relaunch.is_some())), now))
    };
    if due && IsHungAppWindow(h) == 0 && begin_read(&mut PENDING.lock().unwrap(), h as usize) {
        let k = h as usize;
        thread::spawn(move || {
            // SAFETY: COM is initialised for this thread alone; the window handle is only asked about.
            let relaunch = unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let result = relaunch_of(k as HWND);
                if com {
                    windows::Win32::System::Com::CoUninitialize();
                }
                result
            };
            let mut g = PROPS.lock().unwrap();
            let m = g.get_or_insert_with(HashMap::new);
            let reads = m.get(&k).filter(|e| e.pid == pid && e.born == born).map_or(0, |e| e.reads.saturating_add(1));
            m.insert(k, Asked { pid, born, when: unsafe { now_ms() }, reads, relaunch });
            drop(g);
            end_read(&mut PENDING.lock().unwrap(), k);
        });
    }
    cur.unwrap_or((None, 0))
}

/// The app of window `h` read afresh, with the arguments of its process: for pinning it (the pin keeps what is safe of them).
pub(crate) unsafe fn fresh(h: HWND) -> Rc<Resolved> {
    let k = known();
    let empty = Known::default();
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let relaunch = props_for(h, pid, created(pid).unwrap_or(0)).0;
    Rc::new(resolve(&window_facts(h, &win_aumid(h), true, relaunch), k.as_deref().unwrap_or(&empty), &ident_of))
}

/// What was answered for a window: its process (number and start time), when, how many times it was asked, the properties it had then,
/// the answer.
struct Seen {
    pid: u32,
    born: u64,
    when: u64,
    reads: u8,
    stamp: u64,
    answer: Rc<Resolved>,
}

impl Seen {
    /// The answer still stands: the same process, the same properties, and not too old.
    fn usable(&self, pid: u32, born: u64, stamp: u64, now: u64) -> bool {
        self.pid == pid && self.born == born && self.stamp == stamp && now.saturating_sub(self.when) < meta_ttl(self.reads)
    }
}

thread_local! {
    // by hwnd, on the same cadence as the AppUserModelID in refresh.rs
    static SEEN: RefCell<HashMap<usize, Seen>> = RefCell::new(HashMap::new());
}

/// Forgets the windows that are gone (what is known of the others stays).
pub(crate) fn forget_gone(live: &[HWND]) {
    SEEN.with_borrow_mut(|m| m.retain(|k, _| live.iter().any(|&h| h as usize == *k)));
    if let Some(m) = PROPS.lock().unwrap().as_mut() {
        m.retain(|k, _| live.iter().any(|&h| h as usize == *k));
    }
}

/// The app of window `h` (`aumid` is its AppUserModelID, which the caller has at hand). Kept for a while like the rest of what is read
/// of a window, and read again when its properties arrive; before the shortcuts are known the answer is asked again soon.
pub(crate) unsafe fn of(h: HWND, aumid: &str) -> Rc<Resolved> {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, &mut pid);
    let (now, born) = (now_ms(), created(pid).unwrap_or(0));
    let (relaunch, stamp) = props_for(h, pid, born);
    if let Some(r) = SEEN.with_borrow(|m| m.get(&(h as usize)).filter(|e| e.usable(pid, born, stamp, now)).map(|e| e.answer.clone())) {
        return r;
    }
    let k = known();
    let empty = Known::default();
    let mut f = window_facts(h, aumid, false, relaunch);
    if k.as_deref().is_some_and(|k| needs_args(&f, k, &ident_of)) && !f.chain.is_empty() {
        f.chain[0].args = args_of_pid(pid);
    }
    let r = Rc::new(resolve(&f, k.as_deref().unwrap_or(&empty), &ident_of));
    SEEN.with_borrow_mut(|m| {
        let reads = m.get(&(h as usize)).filter(|e| e.pid == pid && e.born == born).map_or(0, |e| e.reads.saturating_add(1));
        // no shortcuts yet: look again in a moment (the stamp is set back so it is stale after 0.5 s)
        let when = if k.is_some() { now } else { now.saturating_sub(meta_ttl(reads).saturating_sub(500)) };
        m.insert(h as usize, Seen { pid, born, when, reads, stamp, answer: r.clone() });
    });
    r
}

// ---------------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn p(exe: &str, args: Option<&str>) -> Proc {
        Proc { exe: exe.to_string(), args: args.map(str::to_string) }
    }
    fn link(name: &str, target: &str, args: &str) -> Link {
        Link { path: format!(r"c:\sm\{name}.lnk"), name: name.to_string(), target: target.to_string(), args: args.to_string(), aumid: String::new() }
    }
    fn win(chain: Vec<Proc>) -> Window {
        Window { chain, ..Window::default() }
    }
    fn product(exe: &str) -> Ident {
        let id = |p: &str, c: &str| Ident { product: p.into(), company: c.into() };
        match file_of(exe) {
            "steam.exe" => id("Steam", "Valve Corporation"),
            "steamwebhelper.exe" => id("Steam Client WebHelper", "Valve Corporation"),
            "game.exe" => id("Cardinal", "Relic Entertainment"),
            "spotify.exe" => id("Spotify", "Spotify AB"),
            "notepad.exe" => id("Microsoft® Windows® Operating System", "Microsoft Corporation"),
            _ => Ident::default(),
        }
    }
    fn known(links: Vec<Link>) -> Known {
        Known { links, ..Known::default() }
    }
    const STEAM: &str = r"c:\program files (x86)\steam\steam.exe";
    const HELPER: &str = r"c:\program files (x86)\steam\bin\cef\cef.win7x64\steamwebhelper.exe";

    #[test]
    fn the_window_of_steams_helper_is_steam() {
        let k = known(vec![link("Steam", STEAM, ""), link("Notepad", r"c:\windows\system32\notepad.exe", "")]);
        let w = win(vec![p(HELPER, Some("--type=renderer")), p(STEAM, None), p(r"c:\windows\explorer.exe", None)]);
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str()), ("Steam", Via::Shortcut, STEAM));
        assert_eq!(r.launch, Launch::Lnk(r"c:\sm\Steam.lnk".into()));
        // the helper's own windows and Steam's own are one group
        let own = resolve(&win(vec![p(STEAM, None)]), &k, &product);
        assert_eq!(r.group(), own.group());
    }

    #[test]
    fn a_squirrel_app_takes_the_shortcut_to_its_updater_with_the_arguments() {
        let (up, app) = (r"c:\users\a\appdata\local\discord\update.exe", r"c:\users\a\appdata\local\discord\app-1.0.9002\discord.exe");
        // the shell started the exe, nothing of the install is above it: found by the folder next to it
        let k = known(vec![link("Discord", up, "--processStart Discord.exe"), link("Other", r"c:\users\a\appdata\local\other\update.exe", "--processStart Other.exe")]);
        let r = resolve(&win(vec![p(app, None), p(r"c:\windows\explorer.exe", None)]), &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str(), r.args.as_str()), ("Discord", Via::Shortcut, up, "--processStart Discord.exe"));
        // with the updater as the parent it is the ancestor's shortcut
        let r = resolve(&win(vec![p(app, None), p(up, None)]), &k, &product);
        assert_eq!((r.name.as_str(), r.via), ("Discord", Via::Shortcut));
        // a shortcut next to it that does not start it (another app's updater, a Help of the vendor's) is no one's, alone or not
        let k = known(vec![link("Other", r"c:\users\a\appdata\local\discord\update.exe", "--processStart Other.exe"), link("Help", r"c:\users\a\appdata\local\discord\help.exe", "")]);
        assert_eq!(resolve(&win(vec![p(app, None)]), &k, &product).via, Via::Own, "two near ones and none its own");
        let k = known(vec![link("Foo Help", r"c:\apps\foo\help.exe", "")]);
        let r = resolve(&win(vec![p(r"c:\apps\foo\foo.exe", None)]), &k, &product);
        assert_eq!((r.name.as_str(), r.via), ("Foo", Via::Own), "the vendor's only shortcut beside the exe does not rename it");
        // one that says it is the same program (the same company, a product named alike) is
        let k = known(vec![link("Steam", STEAM, "")]);
        assert_eq!(resolve(&win(vec![p(r"c:\program files (x86)\steam\bin\steamwebhelper.exe", None)]), &k, &product).via, Via::Shortcut);
    }

    #[test]
    fn a_plain_app_is_itself_and_a_shortcut_to_it_names_it() {
        let exe = r"c:\program files\spotify\spotify.exe";
        let r = resolve(&win(vec![p(exe, None)]), &known(vec![]), &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str(), r.launch.clone()), ("Spotify", Via::Own, exe, Launch::Exe { exe: exe.into(), args: String::new() }));
        let r = resolve(&win(vec![p(exe, None)]), &known(vec![link("Spotify Premium", exe, "")]), &product);
        assert_eq!((r.name.as_str(), r.via), ("Spotify Premium", Via::Shortcut));
        // of the arguments the process has, a pin keeps only the safe ones
        let r = resolve(&win(vec![p(exe, Some("--profile x --profile-directory=Work --auth=zzz"))]), &known(vec![]), &product);
        assert_eq!(r.launch, Launch::Exe { exe: exe.into(), args: "--profile-directory=Work".into() });
        assert_eq!(resolve(&win(vec![p(exe, Some("--profile x"))]), &known(vec![]), &product).args, "");
    }

    #[test]
    fn a_pwa_window_whose_aumid_matches_a_shortcut_wears_the_shortcuts_own_icon() {
        let chrome = r"c:\program files\google\chrome\application\chrome.exe";
        let mut l = link("Mail", chrome, "--app-id=abcdefghijklmnop");
        l.aumid = "pwa:abcdefghijklmnop".into();
        let mut w = win(vec![p(chrome, Some("--app-id=abcdefghijklmnop"))]);
        w.aumid = "pwa:abcdefghijklmnop".into();
        let r = resolve(&w, &known(vec![l.clone()]), &product);
        assert_eq!((r.via, r.icon_from.as_str(), r.named_icon), (Via::Aumid, r"c:\sm\Mail.lnk", true));
        assert!(is_pwa_link(&l, &w.aumid));
        let plain = link("Chrome", chrome, "");
        assert!(!is_pwa_link(&plain, "chrome"));
    }

    #[test]
    fn a_window_that_names_only_its_icon_wears_it() {
        let exe = r"c:\x\claude.exe";
        let mut w = win(vec![p(exe, None)]);
        w.relaunch = Some(Relaunch { icon: r"C:\X\work.ico,0".into(), ..Relaunch::default() });
        let r = resolve(&w, &known(vec![]), &product);
        assert_eq!((r.via, r.exe.as_str(), r.icon_from.as_str(), r.named_icon), (Via::Own, exe, r"c:\x\work.ico", true), "the app stays itself, its look is the window's (#591)");
        w.relaunch = Some(Relaunch { icon: r"c:\x\work.dll,3".into(), ..Relaunch::default() });
        assert!(!resolve(&w, &known(vec![]), &product).named_icon, "an icon of another index is not asked for");
    }

    #[test]
    fn a_window_that_says_how_to_relaunch_is_believed() {
        let mut w = win(vec![p(r"c:\x\helper.exe", None)]);
        w.relaunch = Some(Relaunch { command: "\"C:\\X\\Real App.exe\" --room 4".into(), name: "Real".into(), icon: r"C:\X\real.ico,0".into() });
        let r = resolve(&w, &known(vec![link("Helper", r"c:\x\helper.exe", "")]), &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str(), r.icon_from.as_str()), ("Real", Via::Relaunch, r"c:\x\real app.exe", r"c:\x\real.ico"));
        // what the window wrote (--room 4) is not written into a pin that lasts: no shortcut of the exe has it, it is no profile switch
        assert_eq!((r.args.as_str(), r.launch.clone()), ("", Launch::Exe { exe: r"c:\x\real app.exe".into(), args: String::new() }));
        // without a display name: the exe's; an icon of another index is not asked for
        w.relaunch = Some(Relaunch { command: r"c:\x\real.exe".into(), name: String::new(), icon: r"c:\x\real.dll,3".into() });
        let r = resolve(&w, &known(vec![]), &product);
        assert_eq!((r.name.as_str(), r.icon_from.as_str()), ("Real", r"c:\x\real.exe"));
        // an installed shortcut of the exe that starts it the same way is the pin (Steam: its name, its icon, nothing else to trust)
        w.relaunch = Some(Relaunch { command: format!("\"{STEAM}\" -token abc123"), name: "Steam".into(), icon: String::new() });
        let k = known(vec![link("Steam", STEAM, ""), link("Steam Beta", STEAM, "-beta")]);
        let r = resolve(&w, &k, &product);
        assert_eq!((r.via, r.launch.clone(), r.name.as_str()), (Via::Relaunch, Launch::Lnk(r"c:\sm\Steam.lnk".into()), "Steam"), "the token is dropped, so the plain shortcut is the same start");
        // a switch an installed shortcut has is kept, and the shortcut that has it is the pin
        w.relaunch = Some(Relaunch { command: format!("\"{STEAM}\" -beta -token abc123"), name: String::new(), icon: String::new() });
        assert_eq!(resolve(&w, &k, &product).launch, Launch::Lnk(r"c:\sm\Steam Beta.lnk".into()));
        // a browser: the profile and the web app are kept, the rest of the line is not; the default profile is the plain shortcut
        let chrome = r"c:\program files\chrome\chrome.exe";
        let k = known(vec![link("Chrome", chrome, "")]);
        w.relaunch = Some(Relaunch { command: format!("\"{chrome}\" --profile-directory=Default --session-id=77"), name: "Chrome".into(), icon: String::new() });
        assert_eq!(resolve(&w, &k, &product).launch, Launch::Lnk(r"c:\sm\Chrome.lnk".into()));
        w.relaunch = Some(Relaunch { command: format!("\"{chrome}\" --profile-directory=\"Profile 2\" --app-id=abc --user-data-dir=c:\\p --session-id=77"), name: "Chrome".into(), icon: String::new() });
        assert_eq!(resolve(&w, &k, &product).launch, Launch::Exe { exe: chrome.into(), args: "--profile-directory=\"Profile 2\" --app-id=abc".into() });
        // a command that is no exe is not one
        w.relaunch = Some(Relaunch { command: "cmd /c start x".into(), ..Relaunch::default() });
        assert_eq!(resolve(&w, &known(vec![]), &product).via, Via::Own);
    }

    #[test]
    fn the_app_id_finds_the_shortcut_that_carries_it_or_the_store_app() {
        let mut l = link("Chat", r"c:\x\chat\update.exe", "--processStart chat.exe");
        l.aumid = "com.squirrel.Chat.Chat".into();
        let k = Known { links: vec![link("Z", r"c:\z.exe", ""), l], store: vec![Store { id: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(), name: "Calculator".into() }], ..Known::default() };
        let mut w = win(vec![p(r"c:\x\chat\app-1\chat.exe", None)]);
        w.aumid = "com.squirrel.chat.chat".into();
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.args.as_str()), ("Chat", Via::Aumid, "--processStart chat.exe"));
        // a Store app in the frame host: by its id, the window's exe stays for the bar's own matching
        let mut w = win(vec![p(r"c:\windows\system32\applicationframehost.exe", None)]);
        w.aumid = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into();
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via, r.launch.clone()), ("Calculator", Via::Aumid, Launch::Aumid("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into())));
        assert_eq!(r.icon_from, r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
        assert!(r.named_icon, "the Store entry's own icon wins over the exe the window runs in");
        // an installed PWA (an MSIX package hosted by msedge.exe): the app's AppsFolder entry, not the browser's icon
        let k2 = Known {
            links: vec![link("Microsoft Edge", r"c:\program files (x86)\microsoft\edge\application\msedge.exe", "")],
            store: vec![Store { id: "web.max.ru-B67E795E_j73y7kxtkvwvj!App".into(), name: "MAX".into() }],
            ..Known::default()
        };
        let mut w = win(vec![p(r"c:\program files (x86)\microsoft\edge\application\msedge.exe", None)]);
        w.aumid = "web.max.ru-b67e795e_j73y7kxtkvwvj!app".into();
        let r = resolve(&w, &k2, &product);
        assert_eq!((r.name.as_str(), r.via, r.named_icon, r.launch.clone()), ("MAX", Via::Aumid, true, Launch::Aumid("web.max.ru-B67E795E_j73y7kxtkvwvj!App".into())));
        assert_eq!(r.icon_from, r"shell:AppsFolder\web.max.ru-B67E795E_j73y7kxtkvwvj!App");
        // a packaged process: the package's id
        let mut w = win(vec![p(r"c:\program files\windowsapps\claude_1_x64__abc\app\claude.exe", None)]);
        w.pkg_aumid = "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into();
        assert_eq!(resolve(&w, &k, &product).via, Via::Aumid);
        // an id nobody knows leaves it to the rules below
        w.pkg_aumid = "Nobody!App".into();
        assert_eq!(resolve(&w, &k, &product).via, Via::Own);
    }

    #[test]
    fn two_shortcuts_to_one_exe_go_by_the_arguments_of_the_process() {
        let chrome = r"c:\program files\chrome\chrome.exe";
        let k = known(vec![link("Chrome", chrome, ""), link("Chrome Work", chrome, "--profile-directory=\"Profile 2\""), link("Chrome Play", chrome, "--profile-directory=Profile 3")]);
        let name = |args: Option<&str>| resolve(&win(vec![p(chrome, args)]), &k, &product).name;
        assert_eq!(name(Some("--profile-directory=\"Profile 2\" --flag")), "Chrome Work");
        assert_eq!(name(Some("--profile-directory=Profile 3")), "Chrome Play");
        assert_eq!(name(Some("")), "Chrome", "no arguments: the plain one");
        assert_eq!(name(None), "Chrome", "unknown: the first");
        // a host takes only a shortcut that is its own: a Java app does not become another Java app
        let java = r"c:\program files\java\bin\javaw.exe";
        let k = known(vec![link("App A", java, "-jar c:\\a\\a.jar"), link("App B", java, "-jar \"c:\\b\\b.jar\"")]);
        let r = |args: Option<&str>| resolve(&win(vec![p(java, args)]), &k, &product);
        assert_eq!(r(Some("-jar c:\\b\\b.jar")).name, "App B");
        assert_eq!(r(Some("-jar c:\\c\\c.jar")).via, Via::Own);
        assert_eq!(r(Some("-jar c:\\c\\c.jar")).name, "Javaw");
    }

    #[test]
    fn the_arguments_of_a_process_are_read_only_when_they_decide() {
        let chrome = r"c:\program files\chrome\chrome.exe";
        let two = known(vec![link("Chrome", chrome, ""), link("Chrome Work", chrome, "--profile-directory=Work")]);
        let one = known(vec![link("Chrome", chrome, "")]);
        let w = win(vec![p(chrome, None)]);
        assert!(needs_args(&w, &two, &product), "two shortcuts to one exe");
        assert!(!needs_args(&w, &one, &product) && !needs_args(&w, &known(vec![]), &product), "one or none: nothing to tell apart");
        let java = r"c:\program files\java\bin\javaw.exe";
        assert!(needs_args(&win(vec![p(java, None)]), &known(vec![link("App", java, "-jar a.jar")]), &product), "a host's shortcut is its own by its arguments");
        assert!(!needs_args(&win(vec![p(java, None)]), &known(vec![]), &product));
    }

    #[test]
    fn no_shortcut_leaves_the_ancestor_named_by_its_product() {
        let r = resolve(&win(vec![p(HELPER, None), p(STEAM, None), p(r"c:\windows\explorer.exe", None)]), &known(vec![]), &product);
        assert_eq!((r.name.as_str(), r.via, r.exe.as_str()), ("Steam", Via::Ancestor, STEAM));
        assert_eq!(r.launch, Launch::Exe { exe: STEAM.into(), args: String::new() });
        // a product that says nothing ("Microsoft Windows") gives the file's name
        let r = resolve(&win(vec![p(r"c:\apps\foo\bin\x.exe", None), p(r"c:\apps\foo\notepad.exe", None)]), &known(vec![]), &product);
        assert_eq!(r.name, "Notepad");
    }

    #[test]
    fn the_shell_and_shared_folders_are_not_an_install() {
        let k = known(vec![link("Calculator", r"c:\windows\system32\calc.exe", ""), link("Explorer", r"c:\windows\explorer.exe", "")]);
        // notepad started from Explorer: it stays notepad, not the shell, and not its neighbour in system32
        let w = win(vec![p(r"c:\windows\system32\notepad.exe", None), p(r"c:\windows\explorer.exe", None)]);
        let r = resolve(&w, &k, &product);
        assert_eq!((r.name.as_str(), r.via), ("Notepad", Via::Own));
        assert!(!same_tree(r"c:\windows\system32\a.exe", r"c:\windows\explorer.exe"));
        assert!(same_tree(HELPER, STEAM) && same_tree(STEAM, HELPER));
        assert!(!same_tree(r"c:\program files\a\a.exe", r"c:\program files\b\b.exe"));
        assert!(too_broad(r"c:\users\ann\appdata\local") && too_broad(r"c:\") && too_broad(r"c:\users\ann") && !too_broad(r"c:\users\ann\appdata\local\discord"));
    }

    #[test]
    fn commands_and_icons_are_taken_apart() {
        assert_eq!(split_command(r#""C:\A B\x.exe" -a "b c""#), Some((r"c:\a b\x.exe".into(), r#"-a "b c""#.into())));
        assert_eq!(split_command(r"C:\A B\x.exe -a"), Some((r"c:\a b\x.exe".into(), "-a".into())));
        assert_eq!(split_command("rundll32 x"), None);
        assert_eq!(icon_file(r"C:\a.ico"), Some(r"c:\a.ico".into()));
        assert_eq!(icon_file(r"c:\a.dll,0"), Some(r"c:\a.dll".into()));
        assert_eq!(icon_file(r"c:\a.dll,-12"), None);
    }

    #[test]
    fn a_game_that_steam_started_is_not_steam_but_steams_helper_is() {
        let game = r"c:\program files (x86)\steam\steamapps\common\game\game.exe";
        let k = known(vec![link("Steam", STEAM, "")]);
        // the game says it is another product by another company
        let r = resolve(&win(vec![p(game, None), p(STEAM, None)]), &k, &product);
        assert_eq!((r.name.as_str(), r.via), ("Game", Via::Own));
        // and one that says nothing is not a helper: three folders away, through steamapps
        let silent = |_: &str| Ident::default();
        let r = resolve(&win(vec![p(game, None), p(STEAM, None)]), &k, &silent);
        assert_eq!(r.via, Via::Own);
        assert!(!helper_of(game, STEAM, &silent));
        assert!(helper_of(HELPER, STEAM, &product), "the helper's resource names the same company and a product that begins with Steam's");
        // no resource on either side: a helper one folder away is a helper, a program of another company never is
        assert!(helper_of(r"c:\apps\foo\bin\helper.exe", r"c:\apps\foo\foo.exe", &silent));
        assert!(!helper_of(r"c:\apps\foo\games\x.exe", r"c:\apps\foo\foo.exe", &silent), "a content folder between");
        assert!(!helper_of(r"c:\apps\foo\a\b\x.exe", r"c:\apps\foo\foo.exe", &silent), "two folders away");
        let other = |e: &str| if e.ends_with("x.exe") { Ident { product: "Steam Tool".into(), company: "Someone Else".into() } } else { product(e) };
        assert!(!helper_of(r"c:\program files (x86)\steam\x.exe", STEAM, &other), "a product named alike by another company");
    }

    #[test]
    fn a_window_in_a_games_folder_is_that_game_and_pins_steams_address() {
        let game = |id: u32, name: &str, dir: &str| winrust_common::steam::Game { appid: id, name: name.into(), dir: dir.into(), size: 0, last_played: 0, icon: None, exe: None };
        let dir = r"h:\steamlibrary\steamapps\common\age of empires iv";
        let exe = format!(r"{dir}\relicardinal.exe");
        let k = Known { links: vec![link("Steam", STEAM, "")], games: vec![game(1466860, "Age of Empires IV: Anniversary Edition", r"H:\SteamLibrary\steamapps\common\Age of Empires IV")], ..Known::default() };
        // started by Steam (it is the parent) or by hand: named by the library, never Steam, and it starts through Steam
        for chain in [vec![p(&exe, None), p(STEAM, None)], vec![p(&exe, None), p(r"c:\windows\explorer.exe", None)]] {
            let r = resolve(&win(chain), &k, &product);
            assert_eq!((r.name.as_str(), r.via, r.exe.as_str()), ("Age of Empires IV: Anniversary Edition", Via::Game, exe.as_str()));
            assert_eq!(r.launch, Launch::Steam(1466860));
            assert_eq!(r.open_target(), "steam://rungameid/1466860");
            assert_eq!(r.icon_from, exe);
        }
        // a helper of the game that lives in its folder is the game's window too: one button
        let helper = format!(r"{dir}\bin\crashpad_handler.exe");
        assert_eq!(resolve(&win(vec![p(&helper, None)]), &k, &product).launch, Launch::Steam(1466860));
        // Steam's own windows are still Steam, and a program outside every game's folder is not a game
        let steam = resolve(&win(vec![p(HELPER, None), p(STEAM, None)]), &k, &product);
        assert_eq!((steam.name.as_str(), steam.via), ("Steam", Via::Shortcut));
        assert_eq!(resolve(&win(vec![p(r"h:\steamlibrary\steamapps\common\age of empires iv 2\x.exe", None)]), &k, &product).via, Via::Own);
        // no library read (Steam not installed): the old rules, unchanged
        let none = resolve(&win(vec![p(&exe, None), p(STEAM, None)]), &known(vec![link("Steam", STEAM, "")]), &product);
        assert_eq!(none.via, Via::Own);
        // the windows of one game are one group, whichever exe of it they run (a launcher and the game), and not Steam's or another game's
        let other = resolve(&win(vec![p(&format!(r"{dir}\launcher\start.exe"), None)]), &k, &product);
        let game_win = resolve(&win(vec![p(&exe, None)]), &k, &product);
        assert_ne!(other.exe, game_win.exe);
        assert_eq!(other.group(), game_win.group());
        assert_eq!(game_win.group(), "steam|1466860");
        assert_ne!(game_win.group(), steam.group());
        // the pin of a game and its windows meet on the id the pin carries
        assert_eq!(crate::pins::steam_pin_id(1466860), "steam.app.1466860");
    }

    #[test]
    fn two_java_apps_under_one_javaw_are_two_buttons_and_start_with_their_own_arguments() {
        let java = r"c:\program files\java\bin\javaw.exe";
        let k = known(vec![link("App A", java, "-jar c:\\a\\a.jar"), link("App B", java, "-jar c:\\b\\b.jar")]);
        let of = |args: &str| resolve(&win(vec![p(java, Some(args))]), &k, &product);
        let (a, b) = (of("-jar c:\\a\\a.jar"), of("-jar c:\\b\\b.jar"));
        assert_eq!((a.name.as_str(), b.name.as_str()), ("App A", "App B"));
        assert_ne!(a.group(), b.group());
        assert_eq!(a.group(), of("-jar c:\\a\\a.jar").group());
        // an ordinary exe is one group, whatever shortcut found it
        let plain = resolve(&win(vec![p(STEAM, None)]), &known(vec![link("Steam", STEAM, "")]), &product);
        assert_eq!(plain.group(), format!("{STEAM}|"));
    }

    #[test]
    fn the_arguments_a_pin_keeps_are_the_shortcuts_and_the_profile_switches() {
        let chrome = r"c:\c\chrome.exe";
        let links = [link("Chrome Work", chrome, "--profile-directory=\"Work\" --flag")];
        let keep = |a: &str| safe_args(a, &links, chrome);
        assert_eq!(keep("--profile-directory=\"Work\" --flag --token=1"), "--profile-directory=\"Work\" --flag");
        assert_eq!(keep("--PROFILE-DIRECTORY=x --app-id=zz"), "--PROFILE-DIRECTORY=x --app-id=zz");
        assert_eq!(keep("--user-data-dir=c:\\x --session=5 -jar a.jar"), "");
        assert_eq!(safe_args("--flag", &links, r"c:\other.exe"), "", "another exe's shortcut says nothing");
        assert_eq!(args_vec("-jar \"c:\\a b\\x.jar\" --k=\"v w\""), ["-jar", "c:\\a b\\x.jar", "--k=v w"]);
        assert!(same_args("", "--profile-directory=Default") && same_args("-A  b", "-a b") && !same_args("", "--x"));
    }

    #[test]
    fn a_read_of_a_windows_properties_is_never_begun_twice_and_is_due_when_it_should_be() {
        let mut out = Vec::new();
        assert!(begin_read(&mut out, 7) && !begin_read(&mut out, 7), "one at a time for a window");
        assert!(begin_read(&mut out, 8), "another window has its own");
        end_read(&mut out, 7);
        assert!(begin_read(&mut out, 7));
        // never read: due; read and found: not for 30 s; read and empty: once more after 4 s, then like the rest
        assert!(props_due(None, 0));
        assert!(!props_due(Some((1000, 0, true)), 1000 + 29_000) && props_due(Some((1000, 0, true)), 1000 + 31_000));
        assert!(!props_due(Some((1000, 0, false)), 1000 + 3000) && props_due(Some((1000, 0, false)), 1000 + 5000));
        assert!(!props_due(Some((1000, 2, false)), 1000 + 5000), "asked twice: the app has nothing to say");
    }

    #[test]
    fn an_answer_stands_for_the_same_process_with_the_same_properties_and_not_for_a_reused_window() {
        let seen = Seen { pid: 10, born: 500, when: 1000, reads: 0, stamp: 0, answer: Rc::new(resolve(&win(vec![p(STEAM, None)]), &known(vec![]), &product)) };
        assert!(seen.usable(10, 500, 0, 1000 + 3000));
        assert!(!seen.usable(10, 500, 0, 1000 + 4000), "old");
        assert!(!seen.usable(11, 500, 0, 1000), "another process under the window's handle");
        assert!(!seen.usable(10, 777, 0, 1000), "the same number, started later: a reused process id");
        assert!(!seen.usable(10, 500, 9, 1000), "the properties arrived since");
    }

    /// Read-only: every top-level window of this machine, with the app it resolves to.
    #[test]
    #[ignore = "reads this machine's windows"]
    fn live_every_window_and_its_app() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            apps::load();
            let k = known_now();
            println!("{} start menu shortcuts, {} store apps", k.links.len(), k.store.len());
            let mut wins: Vec<HWND> = Vec::new();
            EnumWindows(Some(collect), &mut wins as *mut _ as LPARAM);
            let mut lines = Vec::new();
            for w in wins {
                let aumid = win_aumid(w);
                let f = window_facts(w, &aumid, true, relaunch_of(w));
                let r = resolve(&f, &k, &ident_of);
                let own = f.chain.first().map(|c| c.exe.as_str()).unwrap_or("?");
                let parents: Vec<&str> = f.chain.iter().skip(1).map(|c| file_of(&c.exe)).collect();
                let how = match &r.launch {
                    Launch::Lnk(p) => format!("lnk {p}"),
                    Launch::Aumid(i) => format!("aumid {i}"),
                    Launch::Steam(i) => format!("steam game {i}"),
                    Launch::Exe { exe, args } => format!("exe {exe} args [{args}]"),
                };
                lines.push(format!("{own} (parents {parents:?}; aumid {aumid:?}; relaunch {}) -> {:?} | {:?} | {how} | target {} args [{}]", f.relaunch.is_some(), r.name, r.via, r.exe, r.args));
            }
            lines.sort();
            for l in &lines {
                println!("{l}");
            }
        }
    }
}
