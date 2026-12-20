//! topbar: the pinned apps: the shortcuts Windows keeps for the taskbar read and kept in order, pinning and unpinning, and a
//! pinned button dragged to another place (split out of main.rs; shares its items through `super::*`).
use super::*;

/// A pinned app button held with the left button: dragging it over another pinned button moves it there (#73). The click is
/// done when the button comes up without a drag.
pub(crate) struct ButtonDrag {
    pub(crate) pin: usize, // the pin's place in PINS now (it changes as the button moves)
    pub(crate) win: HWND,  // the first window of the button that was taken (null: none): which of the pin's buttons is carried
    pub(crate) start: (i32, i32),
    pub(crate) moved: bool,
    /// The bar it is dragged on, where the pointer is now (client pixels) and how far along the bar the pointer was from
    /// the middle of the button when it took it: the button is drawn under the pointer as it was taken.
    pub(crate) hwnd: HWND,
    pub(crate) at: (i32, i32),
    pub(crate) grip: i32,
}

impl ButtonDrag {
    /// The middle of the carried button, in client pixels of its bar.
    pub(crate) fn carried(&self, vert: bool) -> (i32, i32) {
        if vert { (self.at.0, self.at.1 - self.grip) } else { (self.at.0 - self.grip, self.at.1) }
    }
}

/// The pinned button being carried along `bar`, for its painter: the key of the slot it holds now and where its middle is
/// along the bar (window-local DIPs). Nothing until the press has become a drag.
pub(crate) fn carried_button(bar: &bars::BarCx) -> Option<(i32, f32)> {
    let (pin, win, at) = BUTTON_DRAG.with_borrow(|d| d.as_ref().filter(|d| d.moved && d.hwnd == bar.hwnd).map(|d| (d.pin, d.win, d.carried(vert()))))?;
    // the pin's button of the window that was taken, when its windows have a button each; else the pin's (only) button
    let of_pin = |b: &bars::BarBtn| BTNS.with_borrow(|v| v.get(b.idx).and_then(|x| x.pin)) == Some(pin);
    let shown = bar.btns.borrow();
    let slot = shown.iter().position(|b| of_pin(b) && b.wins.first() == Some(&win)).or_else(|| shown.iter().position(of_pin))?;
    Some((slot as i32 + 1, (if vert() { at.1 } else { at.0 }) as f32 / bar.scale.get()))
}

thread_local! {
    pub(crate) static BUTTON_DRAG: RefCell<Option<ButtonDrag>> = const { RefCell::new(None) };
}

/// Where `from` goes when it is moved to `to`: the others shift by one. false when nothing moves.
fn move_item<T>(items: &mut [T], from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() || from == to {
        return false;
    }
    if from < to { items[from..=to].rotate_left(1) } else { items[to..=from].rotate_right(1) }
    true
}

/// The pin behind app button `key` of the bar being served, if it is a pinned one.
pub(crate) fn pin_of_key(key: i32) -> Option<usize> {
    btn_at(key).and_then(|b| b.0)
}

/// Moves pin `from` to the place of pin `to`, keeps the order and lays the buttons out again.
pub(crate) fn reorder_pins(from: usize, to: usize) -> bool {
    if !PINS.with_borrow_mut(|p| move_item(p, from, to)) {
        return false;
    }
    refresh_buttons();
    true
}

/// Target exe of a shortcut (lower-case), "" if it has none (e.g. Store apps).
pub(crate) unsafe fn lnk_target(lnk: &[u16]) -> String {
    lnk_path(lnk).to_lowercase()
}

/// Target exe of a shortcut as the link writes it, "" if it has none.
pub(crate) unsafe fn lnk_path(lnk: &[u16]) -> String {
    (|| -> Option<String> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
        let mut b = [0u16; 520];
        sl.GetPath(&mut b, null_mut(), 0).ok()?;
        let path = String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0)?]);
        if !path.is_empty() {
            return Some(path);
        }
        // shell links without a file target (the File Explorer pin) usually take their icon from the app's exe:
        // "%windir%\explorer.exe,0" -> match the app's windows by that exe
        let mut idx = 0;
        sl.GetIconLocation(&mut b, &mut idx).ok()?;
        let icon = String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0)?]);
        let icon = expand_env(&icon);
        icon.to_lowercase().ends_with(".exe").then_some(icon)
    })()
    .unwrap_or_default()
}

/// "c:\program files\windowsapps\claude_5.1.0.0_x64__pzs8\app\claude.exe" -> ("claude_pzs8", "app\claude.exe"):
/// the package family (name + publisher id, the same across versions) and the path inside the package folder.
pub(crate) fn msix_family(target: &str) -> Option<(String, String)> {
    let l = target.to_lowercase();
    let (_, tail) = l.split_once(r"\windowsapps\")?;
    let (folder, rest) = tail.split_once('\\')?;
    let parts: Vec<&str> = folder.split('_').collect(); // name_version_arch_resourceid_publisherid
    (parts.len() == 5).then(|| (format!("{}_{}", parts[0], parts[4]), rest.to_string()))
}

/// A pin of a Store (MSIX) app points into its versioned package folder, which is gone after every app update
/// ("Windows cannot find ...\Claude_5.11492.5.0_x64__...\claude.exe"). Re-points the .lnk to the installed version.
/// Returns the new target (lower-case), None if the target exists or is not in a package.
pub(crate) unsafe fn fix_msix_pin(lnk: &[u16], target: &str) -> Option<String> {
    use windows_sys::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
    if target.is_empty() || std::path::Path::new(target).exists() {
        return None;
    }
    let (family, rest) = msix_family(target)?;
    let fam = wide(&family);
    let (mut count, mut len) = (0u32, 0u32);
    GetPackagesByPackageFamily(fam.as_ptr(), &mut count, null_mut(), &mut len, null_mut()); // sizes only
    if count == 0 {
        return None; // the app was uninstalled
    }
    let (mut names, mut buf) = (vec![null_mut::<u16>(); count as usize], vec![0u16; len as usize]);
    if GetPackagesByPackageFamily(fam.as_ptr(), &mut count, names.as_mut_ptr(), &mut len, buf.as_mut_ptr()) != 0 {
        return None;
    }
    let mut path = [0u16; 520];
    let mut plen = path.len() as u32;
    if GetPackagePathByFullName(names[0], &mut plen, path.as_mut_ptr()) != 0 {
        return None;
    }
    let new = std::path::Path::new(&wstr_of(&path)).join(&rest);
    if !new.exists() {
        return None;
    }
    let new = new.to_string_lossy().to_lowercase();
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let pf = sl.cast::<IPersistFile>().ok()?;
    pf.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
    sl.SetPath(PCWSTR(wide(&new).as_ptr())).ok()?;
    pf.Save(PCWSTR(lnk.as_ptr()), true).ok()?;
    Some(new)
}

fn pin_order_file() -> PathBuf {
    appdata_file("topbar-pin-order.txt")
}

/// The pins' current order, as the .lnk file names, one per line.
pub(crate) unsafe fn save_pin_order() {
    let text: String = PINS.with_borrow(|p| p.iter().map(|x| format!("{}
", std::path::Path::new(&wstr_of(&x.lnk)).file_name().unwrap_or_default().to_string_lossy())).collect());
    let _ = std::fs::write(pin_order_file(), text);
}

/// What makes two pins the same app: the target exe and its arguments, or the app id of a Store app (no file target).
/// ("", "") when neither is known.
unsafe fn pin_key(lnk: &[u16]) -> (String, String) {
    let target = lnk_target(lnk);
    if !target.is_empty() {
        return (target, lnk_args(lnk).to_lowercase());
    }
    let id = lnk_aumid(lnk).to_lowercase();
    (if id.is_empty() { id } else { format!("aumid:{id}") }, String::new())
}

/// The AppUserModelID a shortcut carries (Store and web app pins), "" if none.
pub(crate) unsafe fn lnk_aumid(lnk: &[u16]) -> String {
    use windows::{core::GUID, Win32::{Foundation::PROPERTYKEY, System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc}, UI::Shell::PropertiesSystem::IPropertyStore}};
    (|| -> Option<String> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
        let ps: IPropertyStore = sl.cast().ok()?;
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }; // PKEY_AppUserModel_ID
        let v = ps.GetValue(&key).ok()?;
        let p = PropVariantToStringAlloc(&v).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    })()
    .unwrap_or_default()
}

/// The AppUserModelID a window carries (Store apps, installed web apps), "" if none.
pub(crate) unsafe fn win_aumid(h: HWND) -> String {
    if IsHungAppWindow(h) != 0 {
        return String::new(); // a hung window does not answer: the bar's thread does not wait for it
    }
    use windows::{core::GUID, Win32::{Foundation::{HWND as WHWND, PROPERTYKEY}, System::Com::{CoTaskMemFree, StructuredStorage::PropVariantToStringAlloc}, UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}}};
    (|| -> Option<String> {
        let ps: IPropertyStore = SHGetPropertyStoreForWindow(WHWND(h)).ok()?;
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }; // PKEY_AppUserModel_ID
        let p = PropVariantToStringAlloc(&ps.GetValue(&key).ok()?).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    })()
    .unwrap_or_default()
    .to_lowercase()
}

/// Taskbar pins the user removed from our bar: Windows still lists them in `FavoritesResolve`, they must not come back.
fn unpinned_file() -> PathBuf {
    appdata_file(r"topbar-taskband\unpinned.txt")
}

fn key_line(k: &(String, String)) -> String {
    format!("{}|{}", k.0, k.1)
}

/// Windows keeps every taskbar pin, in order, as serialized shortcuts in `Taskband\FavoritesResolve` (also those with no
/// .lnk in the TaskBar folder: Steam, Chrome app shortcuts, #93). Each one is written out as a .lnk of our own, named by
/// target and arguments so the name stays the same between runs. Returns (key = target + args, file) in the taskbar's order.
unsafe fn taskband_links() -> Vec<((String, String), PathBuf)> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    let mut n = 0u32;
    let (key, val) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband"), wide("FavoritesResolve"));
    if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_BINARY, null_mut(), null_mut(), &mut n) != 0 || n == 0 {
        return vec![];
    }
    let mut blob = vec![0u8; n as usize];
    if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_BINARY, null_mut(), blob.as_mut_ptr().cast(), &mut n) != 0 {
        return vec![];
    }
    // every entry starts with the ShellLink header (size 0x4C + the shell link CLSID)
    const HEAD: [u8; 20] = [0x4C, 0, 0, 0, 0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let starts: Vec<usize> = (0..blob.len().saturating_sub(HEAD.len())).filter(|&i| blob[i..i + HEAD.len()] == HEAD).collect();
    let dir = appdata_file("topbar-taskband");
    let _ = std::fs::create_dir_all(&dir);
    // copies from an earlier run: a pin removed in Windows since must not linger
    std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))).for_each(|e| {
        let _ = std::fs::remove_file(e.path());
    });
    let tmp = dir.join("tmp.lnk");
    let gone: Vec<String> = std::fs::read_to_string(unpinned_file()).unwrap_or_default().lines().map(str::to_string).collect();
    let mut out = vec![];
    for (k, &a) in starts.iter().enumerate() {
        let b = starts.get(k + 1).copied().unwrap_or(blob.len());
        if std::fs::write(&tmp, &blob[a..b]).is_err() {
            continue;
        }
        let key = pin_key(&wide(&tmp.to_string_lossy()));
        if key.0.is_empty() || gone.contains(&key_line(&key)) {
            continue;
        }
        // most entries point at a .lnk (the pin's own in the TaskBar folder, or one in ImplicitAppShortcuts for a browser
        // profile): that file is the pin; one whose file is gone (File Explorer replaced by rust-explorer) is no pin at all.
        // The unpinned list holds the resolved key (unpin() reads it from that same file), so it is checked after resolving.
        if key.0.ends_with(".lnk") {
            let real = PathBuf::from(&key.0);
            let rk = pin_key(&wide(&real.to_string_lossy()));
            if real.is_file() && !rk.0.is_empty() && !gone.contains(&key_line(&rk)) {
                out.push((rk, real));
            }
            continue;
        }
        // a readable, stable file name: the exe's name (or the app id's) plus a hash of the whole key
        let base = key.0.strip_prefix("aumid:").unwrap_or_else(|| std::path::Path::new(&key.0).file_stem().and_then(|s| s.to_str()).unwrap_or(""));
        let stem: String = base.chars().map(|c| if c.is_alphanumeric() || "._-".contains(c) { c } else { '_' }).take(40).collect();
        let h = key_line(&key).bytes().fold(5381u32, |h, c| h.wrapping_mul(33) ^ c as u32);
        let file = dir.join(format!("{stem}-{h:08x}.lnk"));
        if std::fs::copy(&tmp, &file).is_ok() {
            out.push((key, file));
        }
    }
    let _ = std::fs::remove_file(tmp);
    out
}

/// Pinned apps (the .lnk files Windows keeps for the taskbar) with their icons and target exe.
pub(crate) unsafe fn load_pins() {
    let Some(appdata) = std::env::var_os("APPDATA") else { return };
    let replacement = winrust_common::replacement_file_manager();
    file_manager::INSTALLED.set(replacement.clone());
    let dir = PathBuf::from(appdata).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut files: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))).collect();
    files.sort();
    files.sort_by_key(|f| std::cmp::Reverse(lnk_uses(f))); // most used first (stable: ties stay alphabetical)
    // the Windows taskbar's own order (#90) and the pins that have no file in the folder (#93)
    let fav = taskband_links();
    let key_of = |f: &PathBuf| pin_key(&wide(&f.to_string_lossy()));
    let mut keys: Vec<_> = files.iter().map(key_of).collect();
    for (k, f) in &fav {
        if !keys.contains(k) {
            keys.push(k.clone());
            files.push(f.clone());
        }
    }
    let at: HashMap<PathBuf, usize> = files.iter().cloned().zip(&keys).map(|(f, k)| (f, fav.iter().position(|(fk, _)| fk == k).unwrap_or(usize::MAX))).collect();
    files.sort_by_key(|f| at[f]); // stable: pins the taskbar does not list keep the most-used order, after the listed ones
    // an order the user set (Move left / right) wins; pins not in it keep the order above, after the listed ones
    let order: Vec<String> = std::fs::read_to_string(pin_order_file()).unwrap_or_default().lines().map(|l| l.to_lowercase()).collect();
    files.sort_by_key(|f| order.iter().position(|n| *n == f.file_name().unwrap_or_default().to_string_lossy().to_lowercase()).unwrap_or(usize::MAX));
    let suppressed = std::fs::read_to_string(unpinned_file()).unwrap_or_default().lines().any(|l| l == file_manager::UNPINNED);
    let pins = load_pin_files(files, replacement.as_deref(), suppressed);
    PINS.with_borrow_mut(|p| p.extend(pins));
    // once: a File Explorer button for the installed file manager (the marker keeps an unpinned one gone), unless the user's own
    // File Explorer pin is already that button
    let marker = appdata_file("topbar-explorer-pin.txt");
    let pin_target = replacement.clone().or_else(|| winrust_common::installed(r"rust-explorer\rust-explorer.exe"));
    if let Some(rx) = pin_target.filter(|_| !marker.exists()) {
        if !suppressed && !PINS.with_borrow(|p| p.iter().any(|p| p.file_manager)) {
            pin_exe(&rx.to_string_lossy(), "");
        }
        let _ = std::fs::write(marker, "1");
    }
}

/// The pins of the shortcuts `files`, in their order. While rust-explorer replaces Explorer (`replacement`), Explorer's File Explorer
/// pin and rust-explorer's own are one pin, the first of them: it stands for the file manager (its target is rust-explorer, so its
/// windows find it) and the other shortcuts stay as they are, for Windows. `manager_seen`: the user took that button off (none shows).
/// A taskbar pin of a Store app, a packaged app or an installed web app (PWA): Windows writes `explorer.exe` as its target and
/// `shell:AppsFolder\<id>` as its arguments. Returns the app id — the AppUserModelID its windows carry. Without this the pin
/// would be taken for an Explorer shortcut: the folder icon and the wrong name.
pub(crate) fn appsfolder_pin_id(target: &str, args: &str) -> Option<String> {
    let t = args.trim().trim_matches('"');
    let explorer = target.is_empty() || target.replace('/', "\\").to_lowercase().ends_with(r"\explorer.exe");
    if !explorer {
        return None;
    }
    let low = t.to_lowercase();
    let tag = "shell:appsfolder\\";
    let at = low.find(tag)?;
    let id = t[at + tag.len()..].split_whitespace().next().unwrap_or("").trim_matches('"');
    (!id.is_empty()).then(|| id.to_string())
}

pub(crate) unsafe fn load_pin_files(files: Vec<PathBuf>, replacement: Option<&std::path::Path>, mut manager_seen: bool) -> Vec<Pin> {
    let mut pins = Vec::new();
    for f in files {
        let lnk = wide(&f.to_string_lossy());
        let target = lnk_target(&lnk);
        let args = lnk_args(&lnk);
        // a Store / web app pin: its own AppUserModelID and the AppsFolder icon (not explorer.exe's folder)
        let store = appsfolder_pin_id(&target, &args);
        let aumid = store.as_ref().map_or_else(|| lnk_aumid(&lnk).to_lowercase(), |id| id.to_lowercase());
        if let Some(rx) = replacement.filter(|rx| file_manager::is_alias(Some(&lnk), &target, &args, &aumid, rx)) {
            if !manager_seen {
                let target = rx.to_string_lossy().to_lowercase();
                let icon = lnk_icon(&wide(&target), &target, bar_icon_px());
                pins.push(Pin { lnk, target, args, aumid, icon, file_manager: true });
                manager_seen = true;
            }
        } else {
            let target = fix_msix_pin(&lnk, &target).unwrap_or(target);
            let icon = match &store {
                Some(id) => item_icon(&format!(r"shell:AppsFolder\{id}"), bar_icon_px()),
                None => null_mut(),
            };
            let icon = if icon.is_null() { lnk_icon(&lnk, &target, bar_icon_px()) } else { icon };
            pins.push(Pin { lnk, target, args, aumid, icon, file_manager: false });
        }
    }
    pins
}

/// Remembers that the user took the file manager's button off the bar (`unpin`), or forgets it (`!unpin`: pinned again). False when
/// the file could not be written.
fn set_manager_unpinned(unpin: bool) -> bool {
    let text = std::fs::read_to_string(unpinned_file()).unwrap_or_default();
    if text.lines().any(|l| l == file_manager::UNPINNED) == unpin {
        return true;
    }
    let mut text: String = text.lines().filter(|l| *l != file_manager::UNPINNED).map(|l| format!("{l}\n")).collect();
    if unpin {
        text.push_str(file_manager::UNPINNED);
        text.push('\n');
    }
    std::fs::create_dir_all(appdata_file("topbar-taskband")).is_ok() && std::fs::write(unpinned_file(), text).is_ok()
}

/// The exe the File Explorer pin stands for (lower-case): its icon location, "%windir%\explorer.exe".
pub(crate) fn file_explorer_exe() -> String {
    expand_env(r"%windir%\explorer.exe").to_lowercase()
}

/// The windows of WinRust's file manager belong to the File Explorer pin when there is one: that pin is what the user clicks
/// to open "Explorer" here, and only windows of explorer.exe matched it, so its button never showed them (a minimized
/// window looked gone and the click started a second one). Without such a pin they keep their own exe's button. (The rule for
/// an install that keeps Explorer; where rust-explorer replaces it the two pins are one, see `file_manager`.)
pub(crate) fn as_pinned_exe(exe: &str, explorer: &str, explorer_pinned: bool) -> String {
    if explorer_pinned && exe.ends_with(r"\rust-explorer\rust-explorer.exe") { explorer.to_string() } else { exe.to_string() }
}

/// `...\app-1.0.9001\discord.exe` without the version folder: Squirrel apps (Discord, Slack...) move on every update.
fn unversioned(exe: &str) -> String {
    exe.split('\\').filter(|p| !p.strip_prefix("app-").is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))).collect::<Vec<_>>().join("\\")
}

/// A window of `exe` (with AppUserModelID `id`) belongs to a pin of another exe (#198): the same AppUserModelID, a pin of
/// Squirrel's launcher (`Update.exe --processStart App.exe`) or of an older version folder. All lower-case but `args`.
pub(crate) fn pin_of_other_exe(target: &str, args: &str, aumid: &str, exe: &str, id: &str) -> bool {
    if !aumid.is_empty() && aumid == id {
        return true;
    }
    let args = args.to_lowercase();
    if let (Some(dir), Some(at)) = (target.strip_suffix("\\update.exe"), args.find("--processstart")) {
        let name = args[at + "--processstart".len()..].trim_start_matches(['=', ' ', '"']).split(['"', ' ']).next().unwrap_or("");
        return !name.is_empty() && exe.strip_prefix(dir).is_some_and(|r| r.starts_with('\\') && r.rsplit('\\').next() == Some(name));
    }
    !exe.is_empty() && unversioned(target) == unversioned(exe)
}

fn pin_dir() -> PathBuf {
    appdata_file(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
}

pub(crate) unsafe fn unpin(i: usize) {
    let Some(p) = PINS.with_borrow_mut(|p| (i < p.len()).then(|| p.remove(i))) else { return };
    if p.file_manager {
        // only the button goes: the shortcuts stay as they are, Windows' own and usable again where Explorer is not replaced
        if set_manager_unpinned(true) {
            destroy_icon(p.icon);
        } else {
            PINS.with_borrow_mut(|pins| pins.insert(i, p));
        }
        return;
    }
    let n = p.lnk.iter().position(|&c| c == 0).unwrap_or(p.lnk.len());
    // remembered, or the next start would bring it back from the Windows taskbar's list
    let key = pin_key(&p.lnk);
    if !key.0.is_empty() {
        let mut t = std::fs::read_to_string(unpinned_file()).unwrap_or_default();
        t.push_str(&key_line(&key));
        t.push('\n');
        let _ = std::fs::create_dir_all(appdata_file("topbar-taskband"));
        let _ = std::fs::write(unpinned_file(), t);
    }
    // only a file that is the pin itself: one from ImplicitAppShortcuts (a browser profile's) belongs to the browser
    let file = PathBuf::from(String::from_utf16_lossy(&p.lnk[..n]));
    if pin_file_is_ours(&file, &[pin_dir(), appdata_file("topbar-taskband")]) {
        let _ = std::fs::remove_file(file);
    }
    destroy_icon(p.icon);
}

/// `file` sits directly in one of the folders that hold the bar's pins (the TaskBar folder, our copies of Taskband entries).
fn pin_file_is_ours(file: &std::path::Path, dirs: &[PathBuf]) -> bool {
    file.parent().is_some_and(|d| dirs.iter().any(|o| d.as_os_str().eq_ignore_ascii_case(o.as_os_str())))
}

/// Arguments of a shortcut ("" if none).
pub(crate) unsafe fn lnk_args(lnk: &[u16]) -> String {
    (|| -> Option<String> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
        let mut b = [0u16; 2048];
        sl.GetArguments(&mut b).ok()?;
        Some(wstr_of(&b))
    })()
    .unwrap_or_default()
}

/// What a running process was started with, minus the exe (e.g. `--profile-directory="Profile 2"`).
pub(crate) fn proc_args(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    // the PEB first (microseconds); WMI only for a process that cannot be opened for reading
    let cl = winrust_common::proc::cmdline(pid).or_else(|| wmi::string(r"root\cimv2", &format!("SELECT CommandLine FROM Win32_Process WHERE ProcessId={pid}"), "CommandLine"));
    args_of_cmdline(&cl.unwrap_or_default())
}

/// A command line without its exe: `"C:\a b\x.exe" --flag` -> `--flag`.
pub(crate) fn args_of_cmdline(cl: &str) -> String {
    let cl = cl.trim();
    let rest = match cl.strip_prefix('"') {
        Some(r) => r.split_once('"').map_or("", |x| x.1),
        None => cl.split_once(' ').map_or("", |x| x.1),
    };
    rest.trim().to_string()
}

/// The glyph of "Pin to the bar" (the pin) and of "Unpin from the bar" (the same, struck through): the bar's own menus and the
/// launcher's draw them alike.
pub(crate) const G_PIN_BAR: &str = "M12 17v5M9 4h6l-1 5 3 3v2H7v-2l3-3z";
pub(crate) const G_UNPIN_BAR: &str = "M12 17v5M9 4h6l-1 5 3 3v2H7v-2l3-3zM3 3l18 18";

/// The words of the row that pins an app to the bar, or takes it off.
pub(crate) fn pin_bar_label(pinned: bool) -> &'static str {
    if pinned {
        t!("Открепить от панели", "Unpin from the bar", ja: "バーから固定を外す", pt: "Desafixar da barra", zh: "从任务栏取消固定")
    } else {
        t!("Закрепить на панели", "Pin to the bar", ja: "バーに固定する", pt: "Fixar na barra", zh: "固定到任务栏")
    }
}

use appid::same_args;

/// The pin that stands for an app, among `pins` as (target, args, app id), all lower-case but the args: by target and arguments, or
/// when the app has no exe (a Store app) by its app id, which also finds an older pin of the same package's exe.
pub(crate) fn pin_index(pins: &[(&str, &str, &str)], target: &str, args: &str, aumid: &str) -> Option<usize> {
    if !target.is_empty() {
        return pins.iter().position(|p| p.0 == target && same_args(p.1, args));
    }
    if aumid.is_empty() {
        return None;
    }
    let family = aumid.split('!').next().unwrap_or(aumid);
    pins.iter().position(|p| p.2 == aumid || (!p.0.is_empty() && msix_family(p.0).is_some_and(|f| f.0 == family)))
}

/// What the app id of a Steam game's pin begins with.
pub(crate) const STEAM_PIN: &str = "steam.app.";

/// The app id a pin of a Steam game carries (and so its windows are found by): `steam.app.<appid>`.
pub(crate) fn steam_pin_id(appid: u32) -> String {
    format!("{STEAM_PIN}{appid}")
}

/// The game a pin file is the pin of: only a shortcut of the bar's own pin folder, and only one that carries [`steam_pin_id`].
pub(crate) unsafe fn steam_pin_game(lnk: &str) -> Option<u32> {
    steam_pin_game_in(lnk, &pin_dir())
}

/// [`steam_pin_game`] for the pins kept in `dir`.
unsafe fn steam_pin_game_in(lnk: &str, dir: &std::path::Path) -> Option<u32> {
    let low = lnk.to_lowercase();
    if !low.ends_with(".lnk") || !low.starts_with(&dir.to_string_lossy().to_lowercase()) {
        return None;
    }
    lnk_aumid(&wide(lnk)).to_lowercase().strip_prefix(STEAM_PIN)?.parse().ok()
}

/// The bar's pin of the app at `path`: a shortcut (by its target and arguments, or its app id when it has no target), an exe,
/// `shell:AppsFolder\<app id>` (a Store app) or a Steam game's address (by the app id its pin carries).
pub(crate) unsafe fn bar_pin_of(path: &str) -> Option<usize> {
    if let Some(id) = winrust_common::steam::appid_of_uri(path) {
        let key = steam_pin_id(id);
        return PINS.with_borrow(|p| p.iter().position(|p| p.aumid == key));
    }
    let lower = path.to_lowercase();
    let (target, args, aumid) = if let Some(id) = lower.strip_prefix(r"shell:appsfolder\") {
        (String::new(), String::new(), id.to_string())
    } else if lower.ends_with(".lnk") {
        let t = lnk_target(&wide(path));
        if t.is_empty() { (t, String::new(), lnk_aumid(&wide(path)).to_lowercase()) } else { (t, lnk_args(&wide(path)), String::new()) }
    } else {
        (lower, String::new(), String::new())
    };
    PINS.with_borrow(|p| {
        let keys: Vec<(&str, &str, &str)> = p.iter().map(|p| (p.target.as_str(), p.args.as_str(), p.aumid.as_str())).collect();
        pin_index(&keys, &target, &args, &aumid)
    })
}

/// Pins the app at `path` (as `bar_pin_of` reads it), or takes its pin off when it has one; the bar shows it at once.
pub(crate) unsafe fn bar_toggle(path: &str, name: &str) {
    match bar_pin_of(path) {
        Some(i) => unpin(i),
        None => pin_path(path, name),
    }
    refresh_buttons();
    bars::invalidate_all();
}

/// The launcher's "Pin to the bar" rows: is the app on the bar, and pin it / take it off.
pub(crate) fn launcher_pinned(app: &apps::App) -> bool {
    // SAFETY: reads shortcuts through COM on the bar's thread, which opens the launcher.
    unsafe { bar_pin_of(&wstr_of(&app.path)).is_some() }
}

pub(crate) fn launcher_toggle(app: &apps::App) {
    // SAFETY: as above; the pin list is the bar thread's.
    unsafe { bar_toggle(&wstr_of(&app.path), &app.name) }
}

/// Pins the app at `path`: a Store app by its app id, a shortcut as a copy of it (its target, arguments and icon stay), an exe.
pub(crate) unsafe fn pin_path(path: &str, name: &str) {
    if let Some(id) = winrust_common::steam::appid_of_uri(path) {
        return pin_steam(id, name, "");
    }
    let lower = path.to_lowercase();
    if lower.starts_with(r"shell:appsfolder\") {
        return pin_aumid(&path[r"shell:appsfolder\".len()..], name);
    }
    if lower.ends_with(".lnk") && lnk_target(&wide(path)).is_empty() {
        // a shortcut with no exe of its own (a Store app's) is started by its app id
        let id = lnk_aumid(&wide(path));
        if !id.is_empty() {
            pin_aumid(&id, name);
        }
        return;
    }
    pin_exe_named(path, "", None);
}

/// Pins what [`appid::resolve`] found for a window or a Start menu entry.
pub(crate) unsafe fn pin_app(a: &appid::Resolved) {
    match &a.launch {
        appid::Launch::Lnk(p) => pin_path(p, &a.name),
        appid::Launch::Aumid(id) => pin_aumid(id, &a.name),
        appid::Launch::Steam(id) => pin_steam(*id, &a.name, &a.exe),
        appid::Launch::Exe { exe, args } => pin_exe_named(exe, args, Some(&a.name)),
    }
}

/// A file name for a pin in the folder Windows keeps taskbar pins in: `name.lnk`, or `name (2).lnk`: two pins of one exe with different
/// arguments (two browser profiles) must not overwrite each other.
fn free_pin_file(name: &str) -> Option<PathBuf> {
    let clean: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let name = clean.trim().trim_end_matches('.');
    if name.is_empty() {
        return None;
    }
    let _ = std::fs::create_dir_all(pin_dir());
    (1..).map(|n| pin_dir().join(if n == 1 { format!("{name}.lnk") } else { format!("{name} ({n}).lnk") })).find(|p| !p.exists())
}

/// A pin made again leaves the list of the ones the user removed (the line is `target|arguments`, or `aumid:<id>|`).
fn forget_unpinned(key: &(String, String)) {
    let line = key_line(key);
    if let Ok(t) = std::fs::read_to_string(unpinned_file()) {
        let _ = std::fs::write(unpinned_file(), t.lines().filter(|l| *l != line).map(|l| format!("{l}\n")).collect::<String>());
    }
}

/// The shortcut file of a Store app: its target is the app's entry of the Apps folder, and the app id is a property of it.
unsafe fn write_aumid_lnk(lnk: &[u16], id: &str) -> Option<()> {
    use windows::{
        core::GUID,
        Win32::{
            Foundation::PROPERTYKEY,
            System::Com::{CoTaskMemFree, StructuredStorage::PROPVARIANT},
            UI::Shell::{IShellItem, PropertiesSystem::IPropertyStore, SHCreateItemFromParsingName, SHGetIDListFromObject},
        },
    };
    let shell_item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide(&format!(r"shell:AppsFolder\{id}")).as_ptr()), None).ok()?;
    let pidl = SHGetIDListFromObject(&shell_item).ok()?;
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let set = sl.SetIDList(pidl);
    CoTaskMemFree(Some(pidl as *const _));
    set.ok()?;
    let ps: IPropertyStore = sl.cast().ok()?;
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }; // PKEY_AppUserModel_ID
    ps.SetValue(&key, &PROPVARIANT::from(id)).ok()?;
    ps.Commit().ok()?;
    sl.cast::<IPersistFile>().ok()?.Save(PCWSTR(lnk.as_ptr()), true).ok()
}

/// The shortcut file of an exe with its arguments (what a pin always was).
unsafe fn write_exe_lnk(lnk: &[u16], exe: &str, args: &str) -> Option<()> {
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    sl.SetPath(PCWSTR(wide(exe).as_ptr())).ok()?;
    if !args.is_empty() {
        sl.SetArguments(PCWSTR(wide(args).as_ptr())).ok()?;
    }
    sl.cast::<IPersistFile>().ok()?.Save(PCWSTR(lnk.as_ptr()), true).ok()
}

/// Pins a Steam game: a shortcut to its exe (the running window's, else the library's best guess) that carries the app id
/// [`steam_pin_id`]. The id finds its windows whatever exe they run; `open` starts it through Steam's address, not the exe.
pub(crate) unsafe fn pin_steam(appid: u32, name: &str, running_exe: &str) {
    let key = steam_pin_id(appid);
    if PINS.with_borrow(|p| p.iter().any(|p| p.aumid == key)) {
        return;
    }
    let exe = if running_exe.is_empty() {
        // what the load thread found when it read the library (a guess at the game's program), else Steam's own exe as it knew it:
        // nothing is looked up on this thread. The pin is found by its id, so the target is only what the shell draws the icon from.
        let games = apps::games();
        let found = games.iter().find(|g| g.appid == appid).and_then(|g| g.exe.clone());
        found.or_else(apps::steam_exe).map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default()
    } else {
        running_exe.to_lowercase()
    };
    let Some(file) = free_pin_file(name).filter(|_| !exe.is_empty()) else { return };
    let lnk = wide(&file.to_string_lossy());
    if write_steam_lnk(&lnk, &exe, &key).is_some() {
        forget_unpinned(&(exe.clone(), String::new()));
        let icon = lnk_icon(&lnk, &exe, bar_icon_px());
        PINS.with_borrow_mut(|p| p.push(Pin { lnk, target: exe, args: String::new(), aumid: key, icon, file_manager: false }));
    }
}

/// The shortcut file of a Steam game's pin: its exe as the target and icon, and the app id as a property.
unsafe fn write_steam_lnk(lnk: &[u16], exe: &str, id: &str) -> Option<()> {
    use windows::{
        core::GUID,
        Win32::{Foundation::PROPERTYKEY, System::Com::StructuredStorage::PROPVARIANT, UI::Shell::PropertiesSystem::IPropertyStore},
    };
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    sl.SetPath(PCWSTR(wide(exe).as_ptr())).ok()?;
    let ps: IPropertyStore = sl.cast().ok()?;
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 }; // PKEY_AppUserModel_ID
    ps.SetValue(&key, &PROPVARIANT::from(id)).ok()?;
    ps.Commit().ok()?;
    sl.cast::<IPersistFile>().ok()?.Save(PCWSTR(lnk.as_ptr()), true).ok()
}

/// Pins a Store app by its app id: a shortcut whose target is the app's entry of the Apps folder (as Windows makes its own), with the
/// id as a property. It is started by the id (`open`), the way the launcher starts it.
pub(crate) unsafe fn pin_aumid(id: &str, name: &str) {
    let low = id.to_lowercase();
    if id.is_empty() || PINS.with_borrow(|p| p.iter().any(|p| p.target.is_empty() && p.aumid == low)) {
        return;
    }
    let Some(file) = free_pin_file(name) else { return };
    let lnk = wide(&file.to_string_lossy());
    let item = format!(r"shell:AppsFolder\{id}");
    if write_aumid_lnk(&lnk, id).is_some() {
        forget_unpinned(&(format!("aumid:{low}"), String::new()));
        let mut icon = item_icon(&item, bar_icon_px());
        if icon.is_null() {
            icon = lnk_icon(&lnk, "", bar_icon_px());
        }
        PINS.with_borrow_mut(|p| p.push(Pin { lnk, target: String::new(), args: String::new(), aumid: low, icon, file_manager: false }));
    }
}

/// Pins an app: a shortcut to its exe (with `args`) in the folder where Windows keeps taskbar pins.
/// A dropped .lnk is copied as it is, so its arguments (browser profile) and icon stay. Already pinned (same target and
/// arguments) = nothing.
pub(crate) unsafe fn pin_exe(path: &str, args: &str) {
    pin_exe_named(path, args, None);
}

/// [`pin_exe`] with a name for the pin (the shortcut's file name, which the bar shows when the app is not running); by default the
/// file's.
pub(crate) unsafe fn pin_exe_named(path: &str, args: &str, name: Option<&str>) {
    let mut is_lnk = path.to_lowercase().ends_with(".lnk");
    // targets are compared with exe_of(), which is lower-case
    let mut exe = if is_lnk { lnk_target(&wide(path)) } else { path.to_lowercase() };
    let args = if is_lnk { lnk_args(&wide(path)) } else { args.to_string() };
    // Explorer's pin or rust-explorer's, while rust-explorer replaces Explorer: the one button of the file manager (after upstream #380)
    let manager = file_manager::replacement().filter(|rx| {
        let lnk = is_lnk.then(|| wide(path));
        let aumid = lnk.as_deref().map_or_else(String::new, |l| lnk_aumid(l).to_lowercase());
        file_manager::is_alias(lnk.as_deref(), &exe, &args, &aumid, rx)
    });
    let name = if manager.is_some() { Some(file_manager::name()) } else { name };
    if let Some(rx) = &manager {
        if !set_manager_unpinned(false) || PINS.with_borrow(|p| p.iter().any(|p| p.file_manager)) {
            return;
        }
        exe = rx.to_string_lossy().to_lowercase();
        is_lnk = false;
    }
    let exe = exe.as_str();
    if exe.is_empty() || PINS.with_borrow(|p| p.iter().any(|p| p.target == exe && same_args(&p.args, &args))) {
        return;
    }
    let stem = std::path::Path::new(if is_lnk { path } else { exe }).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let name: String = name.map(str::to_string).unwrap_or_else(|| stem.chars().enumerate().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c }).collect());
    let Some(file) = free_pin_file(&name) else { return };
    let lnk = wide(&file.to_string_lossy());
    let ok = if is_lnk && std::fs::copy(path, &file).is_ok() { Some(()) } else { write_exe_lnk(&lnk, exe, &args) };
    if ok.is_some() {
        // pinned again: no longer on the unpinned list
        forget_unpinned(&(exe.to_string(), args.to_lowercase()));
        let icon = lnk_icon(&lnk, exe, bar_icon_px());
        // the shortcut's own app id from the start (as `load_pins` reads it): without it two browser profiles' pins would both take
        // the first window, an empty id matching any
        let aumid = if is_lnk { lnk_aumid(&lnk).to_lowercase() } else { String::new() };
        PINS.with_borrow_mut(|p| p.push(Pin { lnk, target: exe.to_string(), args, aumid, icon, file_manager: manager.is_some() }));
    }
}

/// Files dropped on the bar: on the Start button they are added to Start (the panel opens and the new row pulses),
/// anywhere else they are pinned to the bar.
pub(crate) unsafe fn on_drop(hwnd: HWND, hd: HDROP) {
    let mut pt: POINT = zeroed();
    DragQueryPoint(hd, &mut pt);
    let n = DragQueryFileW(hd, u32::MAX, null_mut(), 0);
    let files: Vec<String> = (0..n)
        .map(|i| {
            let len = DragQueryFileW(hd, i, null_mut(), 0) as usize;
            let mut b = vec![0u16; len + 1];
            DragQueryFileW(hd, i, b.as_mut_ptr(), b.len() as u32);
            String::from_utf16_lossy(&b[..len])
        })
        .collect();
    DragFinish(hd);
    let h = bars::of(hwnd).map_or(NONE, |b| hit(&b, pt.x, pt.y));
    press(if h == NONE { 0 } else { h });
    if h == 0 {
        apps::pin_dropped(&files);
        if !ui::panel::is_open(ui::panel::Id::Start) {
            start_toggle();
        }
    } else {
        files.iter().for_each(|f| pin_exe(f, ""));
        refresh_buttons();
    }
    bars::invalidate_all();
}

#[cfg(test)]
mod appsfolder_pin_tests {
    use super::*;

    #[test]
    fn a_store_or_web_app_pin_is_known_by_its_apps_folder_id() {
        let exe = r"c:\windows\explorer.exe";
        assert_eq!(appsfolder_pin_id(exe, r"shell:AppsFolder\web.max.ru-B67E795E_j73y7kxtkvwvj!App").as_deref(), Some("web.max.ru-B67E795E_j73y7kxtkvwvj!App"));
        assert_eq!(appsfolder_pin_id(exe, r#""shell:AppsFolder\Microsoft.Todos_8wekyb3d8bbwe!App""#).as_deref(), Some("Microsoft.Todos_8wekyb3d8bbwe!App"));
        assert_eq!(appsfolder_pin_id("", r"shell:appsfolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into()));
        // Explorer itself and a pin that opens a folder stay what they are
        assert_eq!(appsfolder_pin_id(exe, ""), None);
        assert_eq!(appsfolder_pin_id(exe, r"C:\Users\me"), None);
        assert_eq!(appsfolder_pin_id(r"c:\apps\foo.exe", r"shell:AppsFolder\x!App"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::pin_of_other_exe;

    #[test]
    fn windows_find_their_pin_across_exes() {
        let up = r"c:\users\a\appdata\local\discord\update.exe";
        let app = r"c:\users\a\appdata\local\discord\app-1.0.9002\discord.exe";
        assert!(pin_of_other_exe(up, "--processStart Discord.exe", "", app, ""));
        assert!(pin_of_other_exe(up, "--processStart=\"Discord.exe\"", "", app, ""));
        assert!(pin_of_other_exe(r"c:\users\a\appdata\local\discord\app-1.0.9001\discord.exe", "", "", app, ""));
        assert!(pin_of_other_exe(r"c:\x\launcher.exe", "", "com.app", app, "com.app"));
        assert!(!pin_of_other_exe(up, "--processStart Slack.exe", "", app, ""));
        assert!(!pin_of_other_exe(r"c:\x\launcher.exe", "", "", app, ""));
        assert!(!pin_of_other_exe("", "", "", app, ""));
    }

    #[test]
    fn the_pin_of_an_app_is_found_by_exe_and_arguments_or_by_app_id() {
        use super::pin_index;
        let pins = [(r"c:\x\steam.exe", "", ""), (r"c:\y\chrome.exe", "--profile-directory=\"Profile 2\"", ""), ("", "", "calc!app"), (r"c:\program files\windowsapps\claude_1_x64__abc\app\claude.exe", "", "")];
        assert_eq!(pin_index(&pins, r"c:\x\steam.exe", "", ""), Some(0));
        assert_eq!(pin_index(&pins, r"c:\x\steam.exe", "-silent", ""), None, "other arguments are another pin");
        assert_eq!(pin_index(&pins, r"c:\y\chrome.exe", "", ""), None);
        assert_eq!(pin_index(&pins, r"c:\y\chrome.exe", "--profile-directory=\"Profile 2\"", ""), Some(1));
        assert_eq!(pin_index(&[(r"c:\y\brave.exe", "--profile-directory=Default", "")], r"c:\y\brave.exe", "", ""), Some(0), "the default profile is no argument");
        assert_eq!(pin_index(&pins, "", "", "calc!app"), Some(2));
        assert_eq!(pin_index(&pins, "", "", "claude_abc!claude"), Some(3), "an older pin of the package's exe is the app's pin");
        assert_eq!(pin_index(&pins, "", "", "other!app"), None);
        assert_eq!(pin_index(&pins, "", "", ""), None);
    }

    #[test]
    fn pin_files_round_trip_in_the_old_and_the_new_shape() {
        // the old shape (an exe, no arguments), the same with arguments, a Store app's: written and read back as the bar reads pins
        let dir = std::env::temp_dir().join(format!("topbar-pins-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let at = |n: &str| super::wide(&dir.join(n).to_string_lossy());
        let calc = r"c:\windows\system32\calc.exe";
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let old = at("old.lnk");
            super::write_exe_lnk(&old, calc, "").expect("written");
            assert_eq!((super::lnk_target(&old).as_str(), super::lnk_args(&old).as_str(), super::lnk_aumid(&old).as_str()), (calc, "", ""));
            assert_eq!(super::pin_key(&old), (calc.to_string(), String::new()));
            let new = at("new.lnk");
            super::write_exe_lnk(&new, calc, "--profile-directory=\"Profile 2\" -x").expect("written");
            assert_eq!((super::lnk_target(&new).as_str(), super::lnk_args(&new).as_str()), (calc, "--profile-directory=\"Profile 2\" -x"));
            assert_eq!(super::pin_key(&new).1, "--profile-directory=\"profile 2\" -x");
            // a Store app: no target, the app id as a property, which is what a pin is known (and started) by
            // (any Store app of this machine will do)
            let found = crate::apps::apps_folder().into_iter().map(|a| a.1).find(|i| i.contains('!'));
            let id = found.as_deref().unwrap_or("");
            let store = at("store.lnk");
            if !id.is_empty() && super::write_aumid_lnk(&store, id).is_some() {
                assert_eq!(super::lnk_target(&store), "");
                assert_eq!(super::lnk_aumid(&store), id);
                let path = super::wstr_of(&store);
                assert_eq!(crate::launch::store_pin_id(&path).as_deref(), Some(id), "opening the pin starts the app by its id");
                assert!(!super::lnk_icon(&store, "", 64).is_null(), "the shell draws the app's icon for it");
                assert_eq!(crate::launch::store_pin_id(&super::wstr_of(&old)), None, "an exe's pin is started as it always was");
                assert_eq!(super::pin_key(&store), (format!("aumid:{}", id.to_lowercase()), String::new()));
                assert_eq!(super::bar_pin_of(&path), None, "not on this bar");
            } else {
                eprintln!("no Store app on this machine: the Store shape is not checked");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pin_of_a_game_is_known_by_its_id_after_a_restart_and_starts_through_steam() {
        let dir = std::env::temp_dir().join(format!("topbar-game-pin-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let lnk = super::wide(&dir.join("Age of Empires IV.lnk").to_string_lossy());
        let exe = r"c:\windows\system32\calc.exe";
        let id = super::steam_pin_id(1466860);
        // SAFETY: COM for this test's thread; the files are in a folder of the test's own.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            super::write_steam_lnk(&lnk, exe, &id).expect("written");
            // what `load_pins` reads back: the exe as the target, no arguments, the id the game's windows are found by
            assert_eq!((super::lnk_target(&lnk).as_str(), super::lnk_args(&lnk).as_str(), super::lnk_aumid(&lnk).as_str()), (exe, "", "steam.app.1466860"));
            assert_eq!(super::pin_key(&lnk), (exe.to_string(), String::new()));
            assert!(!super::lnk_icon(&lnk, exe, 64).is_null(), "the shell draws the game's exe icon for it");
            // and it is not taken for a Store pin (no target is what makes one)
            assert_eq!(crate::launch::store_pin_id(&super::wstr_of(&lnk)), None);
            // `open` starts a pin of the bar's own folder through Steam; a shortcut anywhere else is opened as it is
            let path = super::wstr_of(&lnk);
            assert_eq!(super::steam_pin_game_in(&path, &dir), Some(1466860));
            assert_eq!(super::steam_pin_game(&path), None, "not in the bar's pin folder: opened as it is");
            assert_eq!(super::steam_pin_game_in(&path, std::path::Path::new(r"c:\elsewhere")), None);
        }
        assert_eq!(super::steam_pin_id(5), "steam.app.5");
        assert!("steam.app.5".starts_with(super::STEAM_PIN));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unpinning_deletes_only_the_bars_own_pin_files() {
        use std::path::{Path, PathBuf};
        let dirs = [PathBuf::from(r"C:\u\TaskBar"), PathBuf::from(r"C:\u\topbar-taskband")];
        assert!(super::pin_file_is_ours(Path::new(r"c:\U\taskbar\Chrome.lnk"), &dirs));
        assert!(super::pin_file_is_ours(Path::new(r"C:\u\topbar-taskband\x-1.lnk"), &dirs));
        assert!(!super::pin_file_is_ours(Path::new(r"C:\u\TaskBar\ImplicitAppShortcuts\ab\Profile 2.lnk"), &dirs));
        assert!(!super::pin_file_is_ours(Path::new(r"C:\Users\x\Desktop\a.lnk"), &dirs));
    }

    #[test]
    fn a_dragged_pin_takes_the_place_it_is_dropped_on_and_the_others_shift() {
        let mut pins = vec!['a', 'b', 'c', 'd'];
        assert!(super::move_item(&mut pins, 0, 2));
        assert_eq!(pins, ['b', 'c', 'a', 'd']);
        assert!(super::move_item(&mut pins, 3, 0));
        assert_eq!(pins, ['d', 'b', 'c', 'a']);
        assert!(!super::move_item(&mut pins, 1, 1), "onto itself: nothing moves");
        assert!(!super::move_item(&mut pins, 1, 4), "past the end: nothing moves");
    }

    #[test]
    fn file_manager_windows_belong_to_the_file_explorer_pin() {
        use super::as_pinned_exe;
        let (rx, ex) = (r"c:\program files\rust-explorer\rust-explorer.exe", r"c:\windows\explorer.exe");
        assert_eq!(as_pinned_exe(rx, ex, true), ex); // the pin the user clicks gets the windows
        assert_eq!(as_pinned_exe(rx, ex, false), rx); // no such pin: the file manager's own pin keeps them
        assert_eq!(as_pinned_exe(r"c:\tools\other.exe", ex, true), r"c:\tools\other.exe");
    }

    #[test]
    fn explorers_pin_and_rust_explorers_are_one_button_only_while_rust_explorer_replaces_explorer() {
        let dir = std::env::temp_dir().join(format!("topbar-manager-pins-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let windows = super::expand_env(r"%windir%\explorer.exe");
        let rx = std::env::current_exe().unwrap(); // stands for the installed rust-explorer
        let folder = format!("/e,\"{}\"", dir.display());
        // SAFETY: COM for this test's thread; the files are in a folder of the test's own.
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let make = |name: &str, exe: &str, args: &str| {
                let file = dir.join(name);
                super::write_exe_lnk(&super::wide(&file.to_string_lossy()), exe, args).expect("written");
                file
            };
            let files = vec![make("File Explorer.lnk", &windows, ""), make("My Folder.lnk", &windows, &folder), make("Rust Explorer.lnk", &rx.to_string_lossy(), "")];
            let merged = super::load_pin_files(files.clone(), Some(&rx), false);
            assert_eq!(merged.len(), 2, "the two file manager pins are one");
            assert!(merged[0].file_manager && merged[0].target.eq_ignore_ascii_case(&rx.to_string_lossy()), "the first of them, now rust-explorer's");
            assert!(!merged[1].file_manager && merged[1].args == folder, "a pin of a folder is another button");
            assert_eq!(super::load_pin_files(files.clone(), Some(&rx), true).len(), 1, "taken off the bar by the user: none of them shows");
            let kept = super::load_pin_files(files, None, false);
            assert!(kept.len() == 3 && kept.iter().all(|p| !p.file_manager), "Explorer is not replaced: as before");
            for p in merged.into_iter().chain(kept) {
                super::destroy_icon(p.icon);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn msix_family_from_package_path() {
        let f = super::msix_family(r"C:\Program Files\WindowsApps\Claude_5.11492.5.0_x64__pzs8sxrjxfjjc\app\claude.exe");
        assert_eq!(f, Some(("claude_pzs8sxrjxfjjc".into(), r"app\claude.exe".into())));
        assert_eq!(super::msix_family(r"C:\Program Files\Steam\steam.exe"), None);
    }

    #[test]
    fn stale_claude_pin_resolves_to_installed_version() {
        // real system check: skipped where the Claude package is not installed (CI)
        let old = r"c:\program files\windowsapps\claude_5.11492.5.0_x64__pzs8sxrjxfjjc\app\claude.exe";
        let Some((fam, _)) = super::msix_family(old) else { panic!() };
        let mut n = 0u32;
        let mut len = 0u32;
        unsafe { windows_sys::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily(super::wide(&fam).as_ptr(), &mut n, std::ptr::null_mut(), &mut len, std::ptr::null_mut()) };
        if n == 0 {
            return;
        }
        let tmp = std::env::temp_dir().join("topbar-msix-test.lnk");
        let _ = std::fs::remove_file(&tmp);
        unsafe {
            use windows::Win32::System::Com::*;
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let sl: windows::Win32::UI::Shell::IShellLinkW = CoCreateInstance(&windows::Win32::UI::Shell::ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            sl.SetPath(windows::core::PCWSTR(super::wide(old).as_ptr())).unwrap();
            windows::core::Interface::cast::<IPersistFile>(&sl).unwrap().Save(windows::core::PCWSTR(super::wide(&tmp.to_string_lossy()).as_ptr()), true).unwrap();
            let lnk = super::wide(&tmp.to_string_lossy());
            let new = super::fix_msix_pin(&lnk, old).expect("re-pointed");
            assert!(std::path::Path::new(&new).exists() && new.ends_with(r"\app\claude.exe"), "{new}");
            assert_eq!(super::lnk_target(&lnk), new);
        }
        let _ = std::fs::remove_file(&tmp);
    }
}
