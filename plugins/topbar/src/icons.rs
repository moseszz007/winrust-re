//! topbar: icons: of files, shortcuts, shell items and windows, as the shell draws them, and the colour of a window indicator
//! taken from one (split out of main.rs; shares its items through `super::*`).
use super::*;

/// The icon file a shortcut names (`IconLocation`, without its index), when it has one.
unsafe fn lnk_icon_location(lnk: &[u16]) -> Option<String> {
    use windows::Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM},
        UI::Shell::{IShellLinkW, ShellLink},
    };
    let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    let pf: IPersistFile = sl.cast().ok()?;
    pf.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
    let mut b = [0u16; 520];
    let mut idx = 0i32;
    sl.GetIconLocation(&mut b, &mut idx).ok()?;
    let s = wstr_of(&b);
    let icon = s.rsplit_once(',').map_or(s.as_str(), |(p, _)| p).trim().trim_matches('"').to_string();
    (!icon.is_empty()).then_some(icon)
}

/// The target's own icon: SHGetFileInfo on the .lnk adds the shortcut arrow, so that is only the fallback.
pub(crate) unsafe fn lnk_icon(lnk: &[u16], target: &str, px: i32) -> HICON {
    // an installed web app (Chromium PWA): the shortcut names the app's own .ico; the browser exe or Apps folder gives the
    // browser's icon
    let id = lnk_aumid(lnk).to_lowercase();
    let args = lnk_args(lnk).to_lowercase();
    let pwa = id.starts_with("pwa:") || id.contains("_crx_") || args.split_whitespace().any(|a| a == "--app-id" || a.starts_with("--app-id="));
    if pwa && let Some(file) = lnk_icon_location(lnk) {
        let ic = item_icon(&file, px);
        if !ic.is_null() {
            return ic;
        }
    }
    let ic = item_icon(&resolve_cmd(&wstr_of(lnk)), px);
    if !ic.is_null() {
        return ic;
    }
    let mut icon: HICON = null_mut();
    if !target.is_empty() {
        ExtractIconExW(wide(target).as_ptr(), 0, null_mut(), &mut icon, 1);
    }
    if icon.is_null() {
        let mut sfi: SHFILEINFOW = zeroed();
        SHGetFileInfoW(lnk.as_ptr(), 0, &mut sfi, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_SMALLICON);
        icon = sfi.hIcon;
    }
    icon
}

/// Size the bar's app icons are loaded at: the design draws them up to 40 dip, and 1.24 times that when they lift on hover.
/// A size chosen in the "App icons" row is loaded as it is drawn at rest, so the shell hands out its picture for that size.
pub(crate) fn bar_icon_px() -> i32 {
    icon_load_px(i18n::style::app_icon(), SCALE.get())
}

/// `bar_icon_px` for the row's `choice` (dips, 0: Auto) on a screen at `scale`.
pub(crate) fn icon_load_px(choice: u8, scale: f32) -> i32 {
    (f32::from(if choice == 0 { 64 } else { choice }) * scale) as i32
}

thread_local! {
    static LOADED_PX: Cell<i32> = const { Cell::new(0) }; // what the pins' icons were loaded at (0: not noted yet)
}

/// The "App icons" row changed the size: the pins' icons and the running apps' are loaded again at it, in place of stretching
/// what there is. The old icons are left alone (the renderer may hold pictures made of them, and a size is picked a few times
/// in a bar's life). Called at start, to note the size, and on every relook.
pub(crate) unsafe fn reload_resized() {
    let px = bar_icon_px();
    let was = LOADED_PX.replace(px);
    if was == 0 || was == px {
        return;
    }
    EXE_ICONS.with_borrow_mut(|m| m.clear());
    forget_meta();
    PINS.with_borrow_mut(|pins| {
        for p in pins.iter_mut() {
            let ic = if p.file_manager { lnk_icon(&wide(&p.target), &p.target, px) } else { lnk_icon(&p.lnk, &p.target, px) };
            if !ic.is_null() {
                p.icon = ic; // none at this size: the one it has, stretched
            }
        }
    });
}

/// Icon of a file, shortcut (its target's icon, no arrow) or shell item ("shell:AppsFolder\<app id>") rendered by the
/// shell at exactly `px` pixels, the way Explorer gets its icons. Null if the shell has none.
pub(crate) unsafe fn item_icon(path: &str, px: i32) -> HICON {
    use windows::Win32::{
        Foundation::SIZE,
        UI::Shell::{IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY},
    };
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(path).as_ptr()), None) else { return null_mut() };
    let Ok(f) = item.cast::<IShellItemImageFactory>() else { return null_mut() };
    let Ok(bmp) = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_ICONONLY) else { return null_mut() };
    let color = bmp.0 as HBITMAP;
    // an old icon (transparent only through its mask) or one framed as a tile: the system image list has it clean
    let (alpha, framed) = bitmap_pixels(color).map_or((true, false), |(p, w, h)| (has_alpha(&p), shell_framed(&p, w, h)));
    if !alpha || framed {
        let ic = sysimage_icon(path);
        if !alpha || !ic.is_null() {
            DeleteObject(color);
            return ic;
        }
    }
    let mask = CreateBitmap(px, px, 1, 1, null()); // ignored: the 32-bit colour bitmap carries the alpha
    let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let ic = CreateIconIndirect(&ii);
    DeleteObject(mask);
    DeleteObject(color);
    ic
}

/// The picture of an image file as the shell has it cached (the thumbnail Explorer shows), at about `px` pixels, as an icon to draw
/// covering a box. Null when the shell has none made: the caller falls back to the file's icon, never waiting for one to be made.
pub(crate) unsafe fn item_thumb(path: &str, px: i32) -> HICON {
    use windows::Win32::{
        Foundation::SIZE,
        UI::Shell::{IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_INCACHEONLY, SIIGBF_THUMBNAILONLY},
    };
    let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide(path).as_ptr()), None) else { return null_mut() };
    let Ok(f) = item.cast::<IShellItemImageFactory>() else { return null_mut() };
    let Ok(bmp) = f.GetImage(SIZE { cx: px, cy: px }, SIIGBF_THUMBNAILONLY | SIIGBF_INCACHEONLY | SIIGBF_BIGGERSIZEOK) else { return null_mut() };
    let color = bmp.0 as HBITMAP;
    let mut bm: BITMAP = zeroed();
    if GetObjectW(color, size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
        DeleteObject(color);
        return null_mut();
    }
    let mask = CreateBitmap(bm.bmWidth, bm.bmHeight, 1, 1, null());
    let ii = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let ic = CreateIconIndirect(&ii);
    DeleteObject(mask);
    DeleteObject(color);
    ic
}

/// The pixels of a bitmap as 32-bit BGRA, top row first, with its width and height. None if it cannot be read.
unsafe fn bitmap_pixels(bmp: HBITMAP) -> Option<(Vec<u32>, usize, usize)> {
    let mut bm: BITMAP = zeroed();
    if GetObjectW(bmp, size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _) == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
        return None;
    }
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    let mut px = vec![0u32; (w * h) as usize];
    let mut bi: BITMAPINFO = zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..zeroed() };
    let dc = GetDC(null_mut());
    let rows = GetDIBits(dc, bmp, 0, h as u32, px.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(null_mut(), dc);
    (rows != 0).then_some((px, w as usize, h as usize))
}

/// Whether a bitmap from `IShellItemImageFactory` carries any alpha. Old icons keep their transparency only in the AND
/// mask, which the factory drops: every alpha byte is 0, and an icon built from such a bitmap would be opaque with a black
/// background.
fn has_alpha(px: &[u32]) -> bool {
    px.iter().any(|p| p >> 24 != 0)
}

/// Whether the factory framed the icon as a tile: asked for more pixels than the icon has (an old app with 48 px at most),
/// it centres the icon at its own size and outlines the whole square with two faint lines, as Explorer shows such icons
/// in its biggest views. Drawn in the bar that outline is a light square around the icon. The tile is told by its two
/// outer rings being faint and not clear, and the ring inside them clear.
fn shell_framed(px: &[u32], w: usize, h: usize) -> bool {
    if w < 8 || h < 8 || px.len() < w * h {
        return false;
    }
    let ring = |k: usize| (k..w - k).flat_map(move |x| [(x, k), (x, h - 1 - k)]).chain((k..h - k).flat_map(move |y| [(k, y), (w - 1 - k, y)]));
    let alpha = |(x, y): (usize, usize)| px[y * w + x] >> 24;
    ring(0).chain(ring(1)).all(|p| (1..=0x40).contains(&alpha(p))) && ring(2).all(|p| alpha(p) == 0)
}

/// The icon of `path` from the system image list (48 px, `SHIL_EXTRALARGE`), where the mask of an old icon is kept and
/// `ILD_TRANSPARENT` turns it into real transparency. Used when the shell item's bitmap has no alpha at all. Null if there is none.
unsafe fn sysimage_icon(path: &str) -> HICON {
    use windows_sys::{Win32::UI::Controls::{HIMAGELIST, ILD_TRANSPARENT, ImageList_GetIcon}, core::GUID};
    let mut sfi: SHFILEINFOW = zeroed();
    if SHGetFileInfoW(wide(path).as_ptr(), 0, &mut sfi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX) == 0 {
        return null_mut();
    }
    const IID_IIMAGELIST: GUID = GUID { data1: 0x46EB5926, data2: 0x582E, data3: 0x4017, data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50] };
    let mut list: *mut core::ffi::c_void = null_mut();
    if SHGetImageList(SHIL_EXTRALARGE as i32, &IID_IIMAGELIST, &mut list) < 0 || list.is_null() {
        return null_mut();
    }
    let ic = ImageList_GetIcon(list as HIMAGELIST, sfi.iIcon, ILD_TRANSPARENT);
    // SAFETY: `list` is a COM object; slot 2 of its vtable is IUnknown::Release, dropping the reference SHGetImageList added.
    let release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 = std::mem::transmute(*(*list.cast::<*const usize>()).add(2));
    release(list);
    ic
}

thread_local! {
    static EXE_ICONS: RefCell<HashMap<String, HICON>> = RefCell::new(HashMap::new()); // crisp icons of running apps, by exe
}

/// Icon of a running window for its bar button: its exe's icon at the exact size (cached), else what the window reports.
/// Apps run by a generic host (Store apps in ApplicationFrameHost, Java games in javaw, scripts in python...) would all
/// get the host's icon: those keep the window's own icon.
pub(crate) unsafe fn win_icon(w: HWND, aumid: &str) -> HICON {
    let exe = exe_of(w);
    // a window of a helper (steamwebhelper.exe) wears its app's icon: the shortcut's, the ancestor's, the one it relaunches by
    let app = appid::of(w, aumid);
    if (app.named_icon || matches!(app.via, appid::Via::Shortcut | appid::Via::Ancestor | appid::Via::Relaunch)) && !app.icon_from.is_empty() {
        let ic = EXE_ICONS.with_borrow_mut(|m| *m.entry(app.icon_from.clone()).or_insert_with(|| item_icon(&app.icon_from, bar_icon_px())));
        if !ic.is_null() {
            return ic;
        }
    }
    let own = |w| {
        let i = icon_of(w);
        if i.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { i } // never a blank button (#91)
    };
    if exe.is_empty() || is_host(&exe) {
        // a Store app lives in ApplicationFrameHost: the shell draws the icon of the app id of the frame's CoreWindow
        if exe.ends_with("applicationframehost.exe") {
            let ic = store_icon(w);
            if !ic.is_null() {
                return ic;
            }
        }
        return own(w);
    }
    let ic = EXE_ICONS.with_borrow_mut(|m| *m.entry(exe.clone()).or_insert_with(|| item_icon(&exe, bar_icon_px())));
    if ic.is_null() { own(w) } else { ic }
}

pub(crate) fn is_host(exe: &str) -> bool {
    const HOSTS: [&str; 8] = ["applicationframehost.exe", "javaw.exe", "java.exe", "pythonw.exe", "python.exe", "mmc.exe", "rundll32.exe", "dllhost.exe"];
    HOSTS.iter().any(|h| exe.rsplit('\\').next() == Some(*h))
}

/// Icon of the Store app behind an ApplicationFrameHost window (cached by app id), null if it cannot be found.
unsafe fn store_icon(frame: HWND) -> HICON {
    use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
    let core = FindWindowExW(frame, null_mut(), wide("Windows.UI.Core.CoreWindow").as_ptr(), null());
    if core.is_null() {
        return null_mut();
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(core, &mut pid);
    let p = OpenProcess(windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p.is_null() {
        return null_mut();
    }
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    let ok = GetApplicationUserModelId(p, &mut len, buf.as_mut_ptr()) == 0;
    CloseHandle(p);
    if !ok {
        return null_mut();
    }
    let id = format!(r"shell:AppsFolder\{}", wstr_of(&buf));
    EXE_ICONS.with_borrow_mut(|m| *m.entry(id.clone()).or_insert_with(|| item_icon(&id, bar_icon_px())))
}

pub(crate) unsafe fn icon_of(h: HWND) -> HICON {
    for which in [1usize, 2] {
        // ICON_BIG, ICON_SMALL2
        let mut r = 0usize;
        SendMessageTimeoutW(h, WM_GETICON, which, 0, SMTO_ABORTIFHUNG, 40, &mut r);
        if r != 0 {
            return r as HICON;
        }
    }
    let c = GetClassLongPtrW(h, GCLP_HICON);
    (if c != 0 { c } else { GetClassLongPtrW(h, GCLP_HICONSM) }) as HICON
}

/// The dominant saturated colour of an icon (what its window indicator is painted in), `None` for grey ones.
unsafe fn dominant(ic: HICON) -> Option<ui::gfx::Rgba> {
    let mut ii: ICONINFO = zeroed();
    if GetIconInfo(ic, &mut ii) == 0 {
        return None;
    }
    if !ii.hbmMask.is_null() {
        DeleteObject(ii.hbmMask);
    }
    let color = ii.hbmColor;
    if color.is_null() {
        return None;
    }
    let mut bm: BITMAP = zeroed();
    GetObjectW(color, size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _);
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    let mut px = vec![0u32; (w.max(0) * h.max(0)) as usize];
    if !px.is_empty() {
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..zeroed() };
        let dc = GetDC(null_mut());
        GetDIBits(dc, color, 0, h as u32, px.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(null_mut(), dc);
    }
    DeleteObject(color);
    let alpha_used = px.iter().any(|p| p >> 24 != 0);
    // 12 hue buckets, each pixel weighing saturation x brightness: the loudest hue wins over big grey areas
    let mut bucket = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 12];
    for &p in &px {
        if alpha_used && p >> 24 < 128 {
            continue;
        }
        let (r, g, b) = (((p >> 16) & 255) as f32 / 255.0, ((p >> 8) & 255) as f32 / 255.0, (p & 255) as f32 / 255.0);
        let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
        let (sat, d) = (if mx > 0.0 { (mx - mn) / mx } else { 0.0 }, mx - mn);
        if sat < 0.35 || mx < 0.35 {
            continue;
        }
        let hue = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
        let k = (hue * 2.0) as usize % 12;
        let wt = sat * mx;
        let e = &mut bucket[k];
        *e = (e.0 + wt, e.1 + r * wt, e.2 + g * wt, e.3 + b * wt);
    }
    let best = bucket.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    if best.0 < (w * h) as f32 * 0.02 {
        return None;
    }
    let c = ui::gfx::Rgba::new(best.1 / best.0, best.2 / best.0, best.3 / best.0, 1.0);
    Some(c.mix(ui::gfx::Rgba::pure_white(1.0), 0.12))
}

thread_local! {
    static ICON_COLOR: RefCell<HashMap<usize, Option<ui::gfx::Rgba>>> = RefCell::new(HashMap::new());
}

/// The window indicator colour of an icon: its dominant hue, worked out once per icon; the accent for grey ones.
pub(crate) unsafe fn icon_color(ic: HICON) -> ui::gfx::Rgba {
    let c = ICON_COLOR.with_borrow_mut(|m| {
        if m.len() > 256 {
            m.clear();
        }
        *m.entry(ic as usize).or_insert_with(|| if ic.is_null() { None } else { dominant(ic) })
    });
    c.unwrap_or_else(|| ui::gfx::Rgba::colorref(pal().accent))
}

/// `DestroyIcon` for an icon the renderer may have drawn: its cached bitmaps go first (the handle value will be reused).
pub(crate) unsafe fn destroy_icon(ic: HICON) {
    ui::gfx::retire_icon(wicon(ic));
    DestroyIcon(ic);
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_bitmap_without_alpha_is_told_from_one_with_it() {
        let make = |px: [u32; 4]| unsafe { super::CreateBitmap(2, 2, 1, 32, px.as_ptr().cast()) };
        // SAFETY: bitmaps made and freed here.
        unsafe {
            let (clear, lit) = (make([0x0012_3456; 4]), make([0x0012_3456, 0, 0, 0x8012_3456]));
            let alpha = |b| super::has_alpha(&super::bitmap_pixels(b).unwrap().0);
            assert!(!alpha(clear), "an old icon: all alpha bytes are 0");
            assert!(alpha(lit));
            super::DeleteObject(clear);
            super::DeleteObject(lit);
        }
    }

    /// A 64 px tile as the shell makes it of an icon that has 48 px at most (the values it really writes): two faint
    /// outer rings around a clear square with the icon in it.
    fn tile() -> Vec<u32> {
        let n = 64;
        let mut px = vec![0u32; n * n];
        for y in 0..n {
            for x in 0..n {
                let edge = x.min(y).min(n - 1 - x).min(n - 1 - y);
                px[y * n + x] = match edge {
                    0 => 0x33a0_a0a0,
                    1 => 0x0cff_ffff,
                    _ if (8..56).contains(&x) && (8..56).contains(&y) => 0xff44_8e3a,
                    _ => 0,
                };
            }
        }
        px
    }

    #[test]
    fn the_frame_the_shell_puts_around_a_small_icon_is_seen() {
        assert!(super::shell_framed(&tile(), 64, 64));
        // an icon that fills its square, opaque or soft at the edge, is no tile
        assert!(!super::shell_framed(&vec![0xff44_8e3a; 64 * 64], 64, 64));
        let mut soft = tile();
        for y in 8..56 {
            for x in 2..62 {
                soft[y * 64 + x] = 0x2044_8e3a; // a faint glow reaching into the third ring
            }
        }
        assert!(!super::shell_framed(&soft, 64, 64));
        // a modern icon: clear all round
        let mut clear = tile();
        for p in clear.iter_mut().filter(|p| **p >> 24 < 0x40) {
            *p = 0;
        }
        assert!(!super::shell_framed(&clear, 64, 64));
    }
}
