//! Two optional programs from their own authors, pulled in by the installer when the module is chosen: RustyFiles
//! (github.com/gelenmedya/rustyfiles, MIT) and Argus (github.com/Ray-lea/Argus, AGPL-3.0 — a separate program installed from its
//! official release, its source is never bundled here). Both keep self-updating; the installer only downloads the current
//! official setup, checks it against the SHA-256 GitHub publishes for the release asset and runs it silently.
use crate::*;
use std::time::{Duration, Instant};

const RUSTYFILES_REPO: &str = "gelenmedya/rustyfiles";
const ARGUS_REPO: &str = "Ray-lea/Argus";

fn curl() -> String {
    PathBuf::from(env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join(r"System32\curl.exe").display().to_string()
}

#[derive(Debug, Clone)]
struct Asset {
    name: String,
    url: String,
    sha256: String,
}

/// The value of a JSON string field in `s`, after `"key":"`.
fn field_after(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let i = s.rfind(&pat)? + pat.len();
    let rest = &s[i..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// The first asset of a GitHub release whose file name `pick` accepts, with its download URL and published SHA-256 digest.
/// The release JSON is flat enough to scan: every asset starts after the previous one's `browser_download_url` and carries its
/// `name` and `digest` just before it.
fn asset_of(release_json: &str, pick: impl Fn(&str) -> bool) -> Option<Asset> {
    let tag = "\"browser_download_url\":\"";
    let mut from = 0;
    while let Some(rel) = release_json[from..].find(tag) {
        let at = from + rel;
        let url_start = at + tag.len();
        let url_end = release_json[url_start..].find('"')? + url_start;
        let url = &release_json[url_start..url_end];
        let before = &release_json[from..at];
        let name = field_after(before, "name");
        if let Some(name) = name.filter(|n| pick(n)) {
            let sha256 = field_after(before, "digest").unwrap_or_default().strip_prefix("sha256:").unwrap_or_default().to_string();
            return Some(Asset { name, url: url.to_string(), sha256 });
        }
        from = url_end;
    }
    None
}

/// The release asset `pick` accepts as `{ name, url, sha256 }`, or an error when the repository has no such release asset.
fn latest_asset(repo: &str, pick: impl Fn(&str) -> bool) -> Result<Asset, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let json = out(
        &curl(),
        &["-fsSL", "--retry", "3", "--retry-delay", "2", "--retry-all-errors", "--connect-timeout", "20", "--speed-time", "20", "--speed-limit", "1024", "--max-time", "60", "-H", "Accept: application/vnd.github+json", "-A", "WinRust-Installer", &url],
    )?;
    asset_of(&json, pick).ok_or_else(|| format!("{repo}: no matching asset in the latest release"))
}

/// Downloads `asset` into `dir` and checks its SHA-256 against the digest GitHub published for it.
fn download(asset: &Asset, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let dst = dir.join(&asset.name);
    run(
        &curl(),
        &["-fsSL", "--retry", "4", "--retry-delay", "2", "--retry-all-errors", "--connect-timeout", "20", "--speed-time", "20", "--speed-limit", "1024", "--max-time", "1800", "-o", &dst.display().to_string(), &asset.url],
    )?;
    let got = update::sha256_hex(&fs::read(&dst).map_err(|e| format!("{}: {e}", dst.display()))?);
    if asset.sha256.len() != 64 || got != asset.sha256 {
        let _ = fs::remove_file(&dst);
        return Err(format!("{}: SHA-256 does not match the release digest", asset.name));
    }
    Ok(dst)
}

/// Runs an installer silently and waits for it (killed after `timeout` seconds).
fn run_setup(exe: &Path, args: &[&str], timeout: u64) -> Result<(), String> {
    let name = exe.display().to_string();
    let mut child = Command::new(exe).args(args).spawn().map_err(|e| format!("{name}: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => return Err(format!("{name}: installer exited with {s}")),
            Ok(None) if start.elapsed() < Duration::from_secs(timeout) => thread::sleep(Duration::from_millis(200)),
            Ok(None) => {
                let _ = child.kill();
                return Err(format!("{name}: installer did not finish in {timeout} s"));
            }
            Err(e) => return Err(format!("{name}: {e}")),
        }
    }
}

/// Waits up to `secs` seconds for the installed program `detect` to show up (a setup may finish in a child process).
fn wait_installed(detect: fn() -> bool, secs: u64) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if detect() {
            return true;
        }
        thread::sleep(Duration::from_millis(300));
    }
    detect()
}

fn temp_dir(tag: &str) -> PathBuf {
    env::temp_dir().join(format!("winrust-extras-{tag}"))
}

/// The Argus executable in its usual places (the same list the bar's `argus.rs` checks).
pub(crate) fn argus_exe() -> Option<PathBuf> {
    let pf = env::var_os("ProgramFiles").map(PathBuf::from);
    let mut c: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(p) = env::var_os(var) {
            c.push(PathBuf::from(p).join(r"Argus\argus.exe"));
        }
    }
    if let Some(la) = env::var_os("LOCALAPPDATA") {
        c.push(PathBuf::from(la).join(r"Programs\Argus\argus.exe"));
    }
    let _ = pf;
    c.into_iter().find(|p| p.is_file())
}

pub(crate) fn rf_installed() -> bool {
    winrust_common::rustyfiles().is_some()
}

pub(crate) fn argus_installed() -> bool {
    argus_exe().is_some()
}

/// RustyFiles from its official release: the Velopack per-user setup, silent. Its launcher keeps the app updated by itself.
pub(crate) fn rf_install() -> Result<(), String> {
    if rf_installed() {
        return Ok(());
    }
    let asset = latest_asset(RUSTYFILES_REPO, |n| n.eq_ignore_ascii_case("rustyfiles-win-Setup.exe"))?;
    let dir = temp_dir("rustyfiles");
    let _ = fs::remove_dir_all(&dir);
    let r = (|| {
        log(&format!("rustyfiles: downloading {} ({})", asset.name, asset.url));
        let setup = download(&asset, &dir)?;
        run_setup(&setup, &["--silent"], 300)?;
        if wait_installed(rf_installed, 60) {
            log("rustyfiles: installed");
            Ok(())
        } else {
            Err("rustyfiles: the installer finished but rustyfiles.exe was not found".to_string())
        }
    })();
    let _ = fs::remove_dir_all(&dir);
    r
}

pub(crate) fn rf_uninstall() -> Result<(), String> {
    if !rf_installed() {
        return Ok(());
    }
    // Velopack's updater knows how to remove the app cleanly: `<install dir>\Update.exe --uninstall`
    let mut updaters: Vec<PathBuf> = Vec::new();
    if let Some(la) = env::var_os("LOCALAPPDATA") {
        let la = PathBuf::from(la);
        updaters.push(la.join(r"rustyfiles\Update.exe"));
        updaters.push(la.join(r"Programs\rustyfiles\Update.exe"));
    }
    if let Some(up) = updaters.into_iter().find(|p| p.is_file()) {
        run_setup(&up, &["--uninstall"], 180)?;
        let _ = wait_until_gone(rf_installed, 20);
        log("rustyfiles: uninstalled");
        Ok(())
    } else {
        Err(t!("RustyFiles установлен без Update.exe: удалите его через «Установленные приложения»", "RustyFiles has no Update.exe: remove it from Installed apps", ja: "RustyFiles に Update.exe がありません: 「インストールされているアプリ」から削除してください", pt: "O RustyFiles nao tem Update.exe: remova-o em Aplicativos instalados", zh: "RustyFiles 没有 Update.exe：请从“已安装的应用”中卸载").to_string())
    }
}

fn wait_until_gone(detect: fn() -> bool, secs: u64) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if !detect() {
            return true;
        }
        thread::sleep(Duration::from_millis(300));
    }
    !detect()
}

/// Argus from its official release (AGPL-3.0, a separate program): the NSIS x64 setup, silent. The bar uses it as its task
/// manager once it is installed.
pub(crate) fn argus_install() -> Result<(), String> {
    if argus_installed() {
        return Ok(());
    }
    let asset = latest_asset(ARGUS_REPO, |n| n.ends_with("_x64-setup.exe"))?;
    let dir = temp_dir("argus");
    let _ = fs::remove_dir_all(&dir);
    let r = (|| {
        log(&format!("argus: downloading {} ({})", asset.name, asset.url));
        let setup = download(&asset, &dir)?;
        run_setup(&setup, &["/S"], 300)?;
        if wait_installed(argus_installed, 60) {
            log("argus: installed");
            Ok(())
        } else {
            Err("argus: the installer finished but argus.exe was not found".to_string())
        }
    })();
    let _ = fs::remove_dir_all(&dir);
    r
}

pub(crate) fn argus_uninstall() -> Result<(), String> {
    let Some(exe) = argus_exe() else { return Ok(()) };
    let un = exe.with_file_name("uninstall.exe");
    if un.is_file() {
        run_setup(&un, &["/S"], 180)?;
        let _ = wait_until_gone(argus_installed, 20);
        log("argus: uninstalled");
        Ok(())
    } else {
        Err(t!("У Argus нет uninstall.exe: удалите его через «Установленные приложения»", "Argus has no uninstall.exe: remove it from Installed apps", ja: "Argus に uninstall.exe がありません: 「インストールされているアプリ」から削除してください", pt: "O Argus nao tem uninstall.exe: remova-o em Aplicativos instalados", zh: "Argus 没有 uninstall.exe：请从“已安装的应用”中卸载").to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asset_scanner_takes_the_name_url_and_digest_of_the_same_asset() {
        let json = r#"{"assets":[{"name":"other.zip","digest":"sha256:aaaa","browser_download_url":"https://x/other.zip"},{"name":"Argus_0.9.1_x64-setup.exe","size":1,"digest":"sha256:8c77e69b","browser_download_url":"https://x/setup.exe"},{"name":"Argus_0.9.1_arm64.exe","digest":"sha256:bbbb","browser_download_url":"https://x/arm.exe"}]}"#;
        let a = asset_of(json, |n| n.ends_with("_x64-setup.exe")).expect("the x64 setup");
        assert_eq!((a.name.as_str(), a.url.as_str(), a.sha256.as_str()), ("Argus_0.9.1_x64-setup.exe", "https://x/setup.exe", "8c77e69b"));
        assert!(asset_of(json, |n| n.starts_with("nope")).is_none());
        let rf = r#"{"assets":[{"name":"rustyfiles-win-Portable.zip","digest":"sha256:1111","browser_download_url":"https://x/p.zip"},{"name":"rustyfiles-win-Setup.exe","digest":"sha256:f4afef","browser_download_url":"https://x/s.exe"}]}"#;
        let a = asset_of(rf, |n| n == "rustyfiles-win-Setup.exe").unwrap();
        assert_eq!((a.url.as_str(), a.sha256.as_str()), ("https://x/s.exe", "f4afef"));
    }
}
