//! pecofence: the PecoFence desktop fences app (Apache-2.0, https://github.com/DayuanJiang/PecoFence), a whole folder of
//! files copied from the embedded payload into Program Files\PecoFence with a Start menu shortcut and a Start panel app entry.
//! The user's layout in %APPDATA%\PecoFence is never touched.
use crate::*;

pub(crate) fn pc_dir() -> PathBuf {
    program_files().join("PecoFence")
}

/// PecoFence returns the Windows desktop icons to the desktop when it exits on its own; /f skips that, so ask first and only
/// force what is still there.
pub(crate) fn pc_running() -> bool {
    out("tasklist", &["/fi", "imagename eq pecofence.exe", "/nh"]).unwrap_or_default().to_lowercase().contains("pecofence.exe")
}

/// Puts PecoFence down the polite way: the app itself restores the Windows desktop icons when it exits on its own, so it gets
/// a close request first. The watchdog may bring the app back (it restarts it after a crash), so it goes next; /f is only the
/// last resort for whatever ignored the request, and it is applied to the watchdog before the app.
pub(crate) fn pc_stop() {
    let close = |n: &str| {
        let _ = run("taskkill", &["/im", n]);
    };
    let kill = |n: &str| {
        let _ = run("taskkill", &["/f", "/im", n]);
    };
    for n in ["pecofence.exe", "pecofence-shell.exe"] {
        close(n);
    }
    for _ in 0..16 {
        if !pc_running() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(250));
    }
    close("pecofence-watchdog.exe");
    thread::sleep(std::time::Duration::from_millis(400));
    if pc_running() {
        kill("pecofence-watchdog.exe");
        for n in ["pecofence.exe", "pecofence-shell.exe"] {
            kill(n);
        }
    }
}

/// The payload names of the files the plugin installs, under the same names in `Program Files\PecoFence`.
pub(crate) const PC_FILES: [&str; 7] = [
    "pecofence.exe",
    "pecofence-shell.exe",
    "pecofence-watchdog.exe",
    "pecofence-cli.exe",
    "WebView2Loader.dll",
    "PecoFence-LICENSE.txt",
    "PecoFence-THIRD-PARTY-LICENSES.txt",
];

/// The user's autostart value for PecoFence (the app writes it itself when "autostart" is on in its settings; a copy that
/// lived somewhere else — a portable folder — leaves it pointing at that old exe).
pub(crate) const PC_RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub(crate) const PC_RUN_VALUE: &str = "PecoFence";

/// Moves an existing PecoFence autostart entry onto the installed copy, and leaves it alone when there is none (then the app's
/// own setting decides). Returns true when the value was changed.
fn pc_autostart_ours() -> bool {
    let Some(old) = reg_str(PC_RUN_KEY, PC_RUN_VALUE) else { return false };
    let exe = pc_dir().join("pecofence.exe");
    let want = format!("\"{}\"", exe.display());
    if old.trim().eq_ignore_ascii_case(&want) {
        return false;
    }
    let old_low = old.to_lowercase();
    if old_low.contains("pecofence") {
        soft(
            t!("автозапуск PecoFence не перенесён на установленную копию", "PecoFence autostart was not moved to the installed copy", ja: "PecoFence の自動起動をインストール済みコピーに移行できませんでした", pt: "a inicializacao automatica do PecoFence nao foi movida para a copia instalada", zh: "未能将 PecoFence 的自动启动项指向已安装的副本"),
            run("reg", &["add", PC_RUN_KEY, "/v", PC_RUN_VALUE, "/t", "REG_SZ", "/d", &want, "/f"]),
        );
        return true;
    }
    false
}

pub(crate) fn pc_install() -> Result<(), String> {
    let exe = pc_dir().join("pecofence.exe");
    with_payload(&PC_FILES, |d| {
        pc_stop();
        fs::create_dir_all(pc_dir()).map_err(|e| format!("{}: {e}", pc_dir().display()))?;
        for n in PC_FILES {
            put(&d.join(n), &pc_dir().join(n))?;
        }
        start_shortcut("PecoFence", &exe);
        pc_autostart_ours();
        // start it in the user's session right away (the installer is elevated: the desktop user's token is borrowed)
        if !winrust_common::launch::program(&exe.to_string_lossy()) {
            soft(t!("PecoFence установлен, но не запущен", "PecoFence was installed but not started", ja: "PecoFence はインストールされましたが起動しませんでした", pt: "O PecoFence foi instalado, mas nao iniciado", zh: "PecoFence 已安装但未能启动"), Err("launch".into()));
        }
        log(&format!("pecofence: installed to {}", pc_dir().display()));
        Ok(())
    })
}

pub(crate) fn pc_uninstall() -> Result<(), String> {
    let _ = fs::remove_file(start_lnk("PecoFence"));
    pc_stop();
    // the autostart entry goes only when it points into our folder; a user's own entry elsewhere stays
    if let Some(v) = reg_str(PC_RUN_KEY, PC_RUN_VALUE)
        && v.to_lowercase().contains(&pc_dir().to_string_lossy().to_lowercase())
    {
        let _ = run("reg", &["delete", PC_RUN_KEY, "/v", PC_RUN_VALUE, "/f"]);
    }
    // the app is stopped (it restores the desktop icons on that clean exit); the user's layout stays in %APPDATA%\PecoFence
    if pc_dir().exists() {
        fs::remove_dir_all(pc_dir()).map_err(|e| format!("{}: {e}", pc_dir().display()))?;
    }
    log("pecofence: uninstalled");
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_pecofence_payload_file_is_listed_for_install() {
        for n in super::PC_FILES {
            assert!(crate::PAYLOAD.iter().any(|(m, _)| *m == n), "{n} is missing from payload.txt");
        }
        assert_eq!(super::PC_FILES.len(), 7);
    }
}
