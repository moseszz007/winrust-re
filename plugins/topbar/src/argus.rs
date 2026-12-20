//! Argus (https://github.com/Ray-lea/Argus) as the task manager: when the user has it installed, every Task Manager entry point
//! of the bar (Win+X, the right click menu, the load card's Performance page, Start's search and the Run box) opens Argus instead
//! of Windows' Task Manager. Without it nothing changes: taskmgr.exe still goes to the stock one (or to rtaskmgr-win32 when the
//! installer set its IFEO redirect).
//!
//! Argus' own Task Manager replacement (its privileged service writing the IFEO Debugger) keeps working besides this: either way
//! Argus opens. We never write Argus' files or settings.
use super::*;

/// The installed Argus executable: the all-users installer's `Program Files\Argus`, a per-user copy under
/// `%LOCALAPPDATA%\Programs\Argus`, an App Paths registration, or the target of its Start menu shortcut (a portable copy keeps
/// its own next to where the shortcut points).
pub(crate) fn exe() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    for base in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(base) {
            c.push(PathBuf::from(pf).join(r"Argus\argus.exe"));
        }
    }
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        c.push(PathBuf::from(la).join(r"Programs\Argus\argus.exe"));
    }
    for key in [
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\argus.exe",
        r"HKLM\Software\Microsoft\Windows\CurrentVersion\App Paths\argus.exe",
    ] {
        if let Some(p) = winrust_common::reg::get_text(key, "") {
            c.push(PathBuf::from(p.trim().trim_matches('"')));
        }
    }
    for (base, sub) in [
        ("APPDATA", r"Microsoft\Windows\Start Menu\Programs"),
        ("ProgramData", r"Microsoft\Windows\Start Menu\Programs"),
    ] {
        let Some(b) = std::env::var_os(base) else { continue };
        for name in ["Argus.lnk", r"Argus\Argus.lnk"] {
            let lnk = PathBuf::from(&b).join(sub).join(name);
            if lnk.is_file() {
                // SAFETY: the shortcut path is a live, NUL-terminated string.
                let target = expand_env(&unsafe { pins::lnk_target(&wide(&lnk.to_string_lossy())) });
                if target.to_lowercase().ends_with(r"\argus.exe") {
                    c.push(PathBuf::from(target));
                }
            }
        }
    }
    c.into_iter().find(|p| p.is_file() && p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("argus.exe")))
}

/// Opens Argus; false when it is not installed (the caller falls back to taskmgr.exe).
pub(crate) unsafe fn open() -> bool {
    let Some(exe) = exe() else { return false };
    super::open(&wide(&exe.to_string_lossy()));
    true
}

/// Opens the task manager: Argus when installed, else Windows' taskmgr.exe (a full path because explorer.exe does not search
/// PATH, and through `open` it runs with a normal token or the IFEO redirect).
pub(crate) unsafe fn open_task_manager() {
    if !open() {
        super::open(&wide(&format!(r"{}\System32\taskmgr.exe", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))));
    }
}
