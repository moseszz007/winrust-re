//! Battery levels of wireless devices, read from BatteryHub's history file
//! (%LOCALAPPDATA%\WirelessBattery\battery_history.tsv: unix time, device id as UTF-32LE hex, percent, charging).
//!
//! BatteryHub keeps one line per poll; the last line of each device is its current level. Names come from the id:
//! `hsc:<vid>:<pid>` is a headsetcontrol device (the model is read from headsetcontrol once in a while), anything else is
//! named by its vendor part ("kysona:373B:1085" → "Kysona"). The panel (`ui::wireless_panel`) draws what this module
//! reads; the module itself is headless so the parsers can be tested without BatteryHub.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Headset,
    Mouse,
    Keyboard,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dev {
    pub name: String,
    pub kind: Kind,
    pub pct: i32,
    pub charging: bool,
}

impl Dev {
    /// A gamepad reports as a generic HID device: it is recognised by its name and gets the controller glyph.
    pub fn gamepad(&self) -> bool {
        let low = self.name.to_lowercase();
        ["gamepad", "game pad", "controller", "gamesir", "xbox", "dualsense", "dualshock", "8bitdo", "joy-con", "joycon", "steam deck", "геймпад", "джойстик"].iter().any(|k| low.contains(k))
    }
}

static CACHE: Mutex<Option<(u64, Vec<Dev>)>> = Mutex::new(None);
static HEADSET: Mutex<Option<(u64, String)>> = Mutex::new(None);
/// id → kind and model name, once looked up.
static TYPES: Mutex<Vec<(String, Kind, String)>> = Mutex::new(Vec::new());
/// id → kind, name from BatteryHub.
static META: Mutex<Option<(u64, HashMap<String, (Kind, String)>)>> = Mutex::new(None);
static META_BUSY: AtomicBool = AtomicBool::new(false);
static WAKE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static WAKE_BUSY: AtomicBool = AtomicBool::new(false);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn history() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join(r"WirelessBattery\battery_history.tsv"))
}

fn snapshot() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join(r"WirelessBattery\status.json"))
}

/// BatteryHub's exe, where its installer puts it.
fn battery_hub() -> Option<std::path::PathBuf> {
    std::env::var_os("ProgramFiles").map(|p| std::path::PathBuf::from(p).join(r"Wireless Battery\BatteryHub.exe")).filter(|p| p.is_file())
}

/// BatteryHub is where these levels come from, and it starts with Windows. Under our shell that does not always happen
/// (after a reboot the chips simply disappeared), so when it is not running, start it with the desktop user's own token.
/// Only in the first minutes after the bar starts: an app the user closes during the session stays closed. A worker
/// thread: the bar's paint never waits for a process enumeration.
pub fn ensure_running() {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    if START.get_or_init(std::time::Instant::now).elapsed().as_secs() > 180 {
        return;
    }
    let t = now();
    if t.saturating_sub(WAKE.load(Ordering::Relaxed)) < 30 || WAKE_BUSY.swap(true, Ordering::Relaxed) {
        return;
    }
    WAKE.store(t, Ordering::Relaxed);
    std::thread::spawn(|| {
        if winrust_common::proc::pids("BatteryHub.exe").is_empty()
            && let Some(exe) = battery_hub()
        {
            winrust_common::launch::program(&exe.to_string_lossy());
        }
        WAKE_BUSY.store(false, Ordering::Relaxed);
    });
}

/// How long a device that stopped reporting is still shown (it was switched off, not 0 %).
const STALE: u64 = 3 * 3600;

pub fn devices() -> Vec<Dev> {
    if cfg!(test) {
        return Vec::new(); // unit tests must not depend on the machine's BatteryHub history
    }
    let t = now();
    {
        let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, list)) = c.as_ref().filter(|(at, _)| t.saturating_sub(*at) < 5) {
            return list.clone();
        }
    }
    let list = read(t);
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((t, list.clone()));
    list
}

fn read(t: u64) -> Vec<Dev> {
    let Some(path) = history() else { return vec![] };
    let Some(text) = read_tail(&path, 512 * 1024) else { return vec![] };
    let meta = metadata();
    read_history(&text, t, &meta)
}

/// The last record of every device in the history's tail, without the ones that stopped reporting more than 3 hours ago.
fn read_history(text: &str, t: u64, meta: &HashMap<String, (Kind, String)>) -> Vec<Dev> {
    let mut last: HashMap<String, (u64, i32, bool)> = HashMap::new();
    for line in text.lines() {
        let mut f = line.split('\t');
        let (Some(ts), Some(hex), Some(pct), Some(charge)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
        let (Ok(ts), Ok(pct)) = (ts.trim().parse::<u64>(), pct.trim().parse::<i32>()) else { continue };
        let id = decode(hex);
        if id.is_empty() {
            continue;
        }
        last.insert(id, (ts, pct.clamp(0, 100), charge.trim() != "0"));
    }
    let mut v: Vec<Dev> = last
        .into_iter()
        .filter(|(_, (ts, _, _))| t.saturating_sub(*ts) < STALE)
        .map(|(id, (_, pct, charging))| {
            let (kind, mut name) = meta.get(&id.to_lowercase()).map(|(k, n)| (*k, n.clone())).unwrap_or_else(|| kind_of(&id));
            // BatteryHub sometimes reports the generic dongle name ("Wireless mouse -1k dongle") for the Kysona mouse;
            // the short vendor name fits the widget chip cleanly
            if name.to_lowercase().contains("wireless mouse") {
                name = "Kysona".to_string();
            }
            Dev { name, kind, pct, charging }
        })
        .collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

/// The device id is stored as UTF-32LE code points, each written as 8 hex digits: "kysona:373B:1085".
fn decode(hex: &str) -> String {
    let h = hex.trim();
    let mut s = String::new();
    for chunk in h.as_bytes().chunks(8) {
        if chunk.len() != 8 {
            break;
        }
        let Ok(txt) = std::str::from_utf8(chunk) else { break };
        let Ok(cp) = u32::from_str_radix(txt, 16) else { break };
        if let Some(c) = char::from_u32(cp) {
            s.push(c);
        }
    }
    s
}

/// The kind and the display name of a device: a headsetcontrol id is a headset; anything else is looked up among the
/// present Windows devices by its VID/PID (Mouse, Keyboard, MEDIA…), otherwise the vendor part names it.
fn kind_of(id: &str) -> (Kind, String) {
    if let Some(hit) = TYPES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _, _)| k == id) {
        return (hit.1, hit.2.clone());
    }
    let parts: Vec<&str> = id.split(':').collect();
    let (kind, name) = if parts.first().is_some_and(|v| v.eq_ignore_ascii_case("hsc")) {
        (Kind::Headset, headset_name(id).unwrap_or_else(|| t!("Наушники", "Headset", ja: "ヘッドセット", pt: "Fones", zh: "耳机").into()))
    } else if parts.len() >= 3 {
        let (vid, pid) = (parts[1], parts[2]);
        match pnp_info(vid, pid) {
            Some((class, friendly)) => {
                let kind = match class.to_lowercase().as_str() {
                    "mouse" => Kind::Mouse,
                    "keyboard" => Kind::Keyboard,
                    "media" | "audioendpoint" => Kind::Headset,
                    _ if friendly.to_lowercase().contains("mouse") || friendly.contains("мышь") => Kind::Mouse,
                    _ if friendly.to_lowercase().contains("keyboard") || friendly.contains("клавиатур") => Kind::Keyboard,
                    _ => Kind::Other,
                };
                (kind, vendor_name(parts[0], &friendly))
            }
            None => (Kind::Other, vendor_name(parts[0], "")),
        }
    } else {
        (Kind::Other, id.to_string())
    };
    TYPES.lock().unwrap_or_else(|e| e.into_inner()).push((id.to_string(), kind, name.clone()));
    (kind, name)
}

fn vendor_name(vendor: &str, friendly: &str) -> String {
    let v = {
        let mut c = vendor.chars();
        match c.next() {
            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
            None => String::new(),
        }
    };
    if v.is_empty() { friendly.to_string() } else { v }
}

/// Class and friendly name of the present device with this VID/PID, through SetupAPI.
fn pnp_info(vid: &str, pid: &str) -> Option<(String, String)> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    let needle = format!("vid_{}&pid_{}", vid.to_lowercase(), pid.to_lowercase());
    // SAFETY: the device information set is destroyed before returning; every buffer is ours.
    unsafe {
        let set = SetupDiGetClassDevsW(std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES);
        if set == -1 {
            return None;
        }
        let mut i = 0u32;
        let mut best: Option<(u8, String, String)> = None;
        let mut info: SP_DEVINFO_DATA = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
        while SetupDiEnumDeviceInfo(set, i, &mut info) != 0 {
            if let Some(hw) = prop_multi(set, &info, SPDRP_HARDWAREID)
                && hw.iter().any(|h| h.to_lowercase().contains(&needle))
            {
                let class = prop_str(set, &info, SPDRP_CLASS).unwrap_or_default();
                let friendly = prop_str(set, &info, SPDRP_FRIENDLYNAME).unwrap_or_default();
                let prio = match class.to_lowercase().as_str() {
                    "mouse" => 4,
                    "keyboard" => 3,
                    "media" | "audioendpoint" => 2,
                    _ => 1,
                };
                if best.as_ref().is_none_or(|b| prio > b.0) {
                    best = Some((prio, class, friendly));
                }
                if prio == 4 {
                    break; // a mouse node is the most specific one there is
                }
            }
            i += 1;
        }
        SetupDiDestroyDeviceInfoList(set);
        best.map(|(_, class, friendly)| (class, friendly))
    }
}

unsafe fn prop_bytes(set: isize, info: &windows_sys::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA, prop: u32) -> Option<Vec<u8>> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::*;
    let mut buf = vec![0u8; 2048];
    let mut ty = 0u32;
    let ok = SetupDiGetDeviceRegistryPropertyW(set, info, prop, &mut ty, buf.as_mut_ptr(), buf.len() as u32, std::ptr::null_mut());
    if ok == 0 {
        return None;
    }
    Some(buf)
}

fn prop_multi(set: isize, info: &windows_sys::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA, prop: u32) -> Option<Vec<String>> {
    let b = unsafe { prop_bytes(set, info, prop)? };
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let mut out = Vec::new();
    let mut start = 0;
    for i in 0..w.len() {
        if w[i] == 0 {
            if i > start {
                out.push(String::from_utf16_lossy(&w[start..i]));
            }
            start = i + 1;
            if start < w.len() && w[start] == 0 {
                break;
            }
        }
    }
    Some(out)
}

fn prop_str(set: isize, info: &windows_sys::Win32::Devices::DeviceAndDriverInstallation::SP_DEVINFO_DATA, prop: u32) -> Option<String> {
    let b = unsafe { prop_bytes(set, info, prop)? };
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&w))
}

/// BatteryHub's own device list: `%LOCALAPPDATA%\WirelessBattery\status.json` when the running app writes it, else the
/// `--json` output (the installed 1.1.0 has that). It carries the exact kind and the model name. Read in the background:
/// the CLI polls the hardware, which must never block the bar's paint.
fn metadata() -> HashMap<String, (Kind, String)> {
    if cfg!(test) {
        return HashMap::new();
    }
    let t = now();
    {
        let m = META.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, list)) = m.as_ref().filter(|(at, _)| t.saturating_sub(*at) < 600) {
            return list.clone();
        }
    }
    if !META_BUSY.swap(true, Ordering::Relaxed) {
        std::thread::spawn(|| {
            let list = load_meta();
            *META.lock().unwrap_or_else(|e| e.into_inner()) = Some((now(), list));
            META_BUSY.store(false, Ordering::Relaxed);
        });
    }
    META.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, l)| l.clone()).unwrap_or_default()
}

/// The last `max` bytes of a text file, without a partial first line: the history grows forever and only its tail matters.
fn read_tail(path: &std::path::Path, max: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(max);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.take(max + 1).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf).to_string();
    Some(if start > 0 { text.split_once('\n').map_or(String::new(), |(_, rest)| rest.to_string()) } else { text })
}

/// Runs BatteryHub's `--json` with a deadline: a hung poll must not leave the metadata worker busy forever.
fn run_json(exe: &std::path::Path) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::Instant;
    let mut child = Command::new(exe).arg("--json").stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

fn load_meta() -> HashMap<String, (Kind, String)> {
    if let Some(path) = snapshot().filter(|p| p.is_file())
        && let Ok(text) = std::fs::read_to_string(path)
    {
        let m = parse_meta(&text);
        if !m.is_empty() {
            return m;
        }
    }
    let exe = std::env::var_os("ProgramFiles").map(|p| std::path::PathBuf::from(p).join(r"Wireless Battery\BatteryHub.exe"));
    let Some(exe) = exe.filter(|p| p.is_file()) else { return HashMap::new() };
    match run_json(&exe) {
        Some(out) => parse_meta(&out),
        None => HashMap::new(),
    }
}

fn parse_meta(text: &str) -> HashMap<String, (Kind, String)> {
    let mut m = HashMap::new();
    for obj in json_objects(text) {
        let (Some(key), Some(name)) = (json_field(obj, "key"), json_field(obj, "name")) else { continue };
        let kind = match json_field(obj, "kind").unwrap_or_default().to_lowercase().as_str() {
            "mouse" => Kind::Mouse,
            "headset" => Kind::Headset,
            "keyboard" => Kind::Keyboard,
            _ => Kind::Other,
        };
        m.insert(key.to_lowercase(), (kind, name));
    }
    m
}

/// Every `{...}` of a JSON document, strings respected (device objects are flat).
fn json_objects(s: &str) -> Vec<&str> {
    let (bytes, mut out) = (s.as_bytes(), Vec::new());
    let (mut depth, mut start, mut in_str, mut esc) = (0i32, 0usize, false, false);
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => {
                if depth == 0 {
                    start = i;
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 && i >= start {
                    out.push(&s[start..=i]);
                }
            }
            _ => {}
        }
    }
    out
}

/// A string field of one flat JSON object, with the usual escapes.
fn json_field(obj: &str, name: &str) -> Option<String> {
    let pat = format!("\"{name}\"");
    let at = obj.find(&pat)? + pat.len();
    let colon = obj[at..].find(':')? + at;
    let q = obj[colon..].find('"')? + colon;
    let mut out = String::new();
    let mut esc = false;
    for c in obj[q + 1..].chars() {
        if esc {
            out.push(match c {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'b' => '\u{8}',
                'f' => '\u{c}',
                other => other,
            });
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn headset_name(id: &str) -> Option<String> {
    let t = now();
    {
        let h = HEADSET.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, name)) = h.as_ref().filter(|(at, _)| t.saturating_sub(*at) < 600) {
            return (!name.is_empty()).then(|| name.clone());
        }
    }
    let exe = std::env::var_os("ProgramFiles").map(|p| std::path::PathBuf::from(p).join(r"Wireless Battery\headsetcontrol.exe"));
    let out = exe.filter(|p| p.is_file()).and_then(|p| std::process::Command::new(p).arg("-b").output().ok()).map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    // " MCHOSE V9 Pro Wireless (MCHOSE V9 PRO) [0x291d:0x385d]"
    let name = out
        .lines()
        .find(|line| {
            let line = line.to_lowercase();
            let idl = id.to_lowercase();
            let vid = idl.splitn(3, ':').nth(1).unwrap_or("");
            !vid.is_empty() && line.contains(&format!("0x{vid}:"))
        })
        .or_else(|| out.lines().find(|l| l.contains("[0x")))
        .map(|l| {
            let name = l.trim().split(" [0x").next().unwrap_or("").trim().to_string();
            // "MCHOSE V9 Pro Wireless (MCHOSE V9 PRO)" → the model in the brackets
            match (name.rfind('('), name.ends_with(')')) {
                (Some(open), true) => name[open + 1..name.len() - 1].trim().to_string(),
                _ => name,
            }
        })
        .filter(|s| !s.is_empty());
    *HEADSET.lock().unwrap_or_else(|e| e.into_inner()) = Some((t, name.clone().unwrap_or_default()));
    name
}

/// One line for the bar chips and their tooltip: "Name 78% · Name 62% · charging" (the charging marker localized).
pub fn tooltip() -> String {
    devices()
        .iter()
        .map(|d| {
            if d.charging {
                tf!("{} {}% · зарядка", "{} {}% · charging", ja: "{} {}% · 充電中", pt: "{} {}% · carregando", zh: "{} {}% · 充电中", d.name, d.pct)
            } else {
                format!("{} {}%", d.name, d.pct)
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Seconds since BatteryHub last wrote the history (0 when the file is missing or unreadable).
pub fn age_secs() -> u64 {
    let Some(path) = history() else { return 0 };
    std::fs::metadata(path).ok().and_then(|m| m.modified().ok()).and_then(|m| m.elapsed().ok()).map_or(0, |d: Duration| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(s: &str) -> String {
        s.chars().map(|c| format!("{:08X}", c as u32)).collect()
    }

    #[test]
    fn reads_device_objects() {
        let cli = r#"[{"key":"kysona:373B:1085","name":"Wireless mouse -1k dongle","kind":"mouse","percent":70}]"#;
        let m = parse_meta(cli);
        let (kind, name) = m.get("kysona:373b:1085").unwrap();
        assert_eq!(*kind, Kind::Mouse);
        assert_eq!(name, "Wireless mouse -1k dongle");

        let snapshot = "{\n \"devices\": [{\"key\":\"hsc:291D:385D\", \"name\":\"MCHOSE \\\"V9\\\"\", \"kind\":\"headset\"}]\n}";
        let m = parse_meta(snapshot);
        let (kind, name) = m.get("hsc:291d:385d").unwrap();
        assert_eq!(*kind, Kind::Headset);
        assert_eq!(name, "MCHOSE \"V9\"");
    }

    #[test]
    fn device_ids_decode_from_utf32_hex() {
        assert_eq!(decode(&enc("kysona:373B:1085")), "kysona:373B:1085");
        assert_eq!(decode(&enc("hsc:291D:385D")), "hsc:291D:385D");
        assert_eq!(decode("zz"), "");
        assert_eq!(decode(""), "");
    }

    #[test]
    fn the_history_keeps_the_last_record_of_each_fresh_device() {
        let t = 1_700_001_000u64;
        let mouse = "kysona:373B:1085";
        let keys = "logi:046D:C31C";
        let stale = "old:0001:0002";
        let text = format!(
            "{}\t{}\t70\t0\n{}\t{}\t40\t0\n{}\t{}\t64\t1\n{}\t{}\t15\t0\n",
            t - 120,
            enc(mouse),
            t - 4 * 3600,
            enc(stale),
            t - 60,
            enc(mouse),
            t - 30,
            enc(keys),
        );
        let mut meta = HashMap::new();
        meta.insert(mouse.to_lowercase(), (Kind::Mouse, "Wireless mouse -1k dongle".to_string()));
        meta.insert(keys.to_lowercase(), (Kind::Keyboard, "MX Keys".to_string()));
        meta.insert(stale.to_lowercase(), (Kind::Other, "Old thing".to_string()));
        let v = read_history(&text, t, &meta);
        assert_eq!(v.len(), 2, "the device that stopped reporting 3 hours ago is gone");
        // sorted by name: Kysona (the dongle name is shortened), MX Keys
        assert_eq!(v[0].name, "Kysona");
        assert_eq!((v[0].kind, v[0].pct, v[0].charging), (Kind::Mouse, 64, true));
        assert_eq!(v[1].name, "MX Keys");
        assert_eq!((v[1].kind, v[1].pct, v[1].charging), (Kind::Keyboard, 15, false));
        assert!(v.iter().all(|d| d.name != "Old thing"));
    }

    #[test]
    fn gamepads_are_recognised_by_name() {
        let d = |name: &str, kind| Dev { name: name.into(), kind, pct: 50, charging: false };
        assert!(d("Xbox Wireless Controller", Kind::Other).gamepad());
        assert!(d("Геймпад DualSense", Kind::Other).gamepad());
        assert!(!d("MX Keys", Kind::Keyboard).gamepad());
    }
}
