//! The weather: Open-Meteo forecast for the place in `%ProgramData%\WinRust\weather.txt` (two coordinates, or a city name
//! resolved through Open-Meteo's geocoding). Without that file the place is found once by IP (freeipapi → ipwho.is → ipinfo.io)
//! and saved there as coordinates, because Open-Meteo has no IP lookup. Nothing else leaves the machine.
//!
//! The module is headless: a background thread refreshes the current conditions and the five-day forecast now, then every 30
//! minutes; a failed fetch (network not ready right after logon / shell restart, timeout, ...) is retried every 20 seconds
//! instead of leaving the chip on "loading" for half an hour. `ui::weather_panel` draws it and the bar chip shows the
//! temperature. All `t!` strings carry all five languages.
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::Mutex;

static TEMP: AtomicI32 = AtomicI32::new(i32::MIN); // °C; MIN = not fetched yet
static CODE: AtomicI32 = AtomicI32::new(-1); // WMO weather code
static DAYK: AtomicI32 = AtomicI32::new(1); // 1 = day, 0 = night
static ONCE: AtomicBool = AtomicBool::new(false);
static PLACE: Mutex<String> = Mutex::new(String::new()); // display name of the place
static DAYS: Mutex<Vec<Day>> = Mutex::new(Vec::new());
static NOTE: Mutex<String> = Mutex::new(String::new()); // "not found" and the like
static GEN: AtomicU64 = AtomicU64::new(0); // bumped on every successful fetch
static PLACE_GEN: AtomicU64 = AtomicU64::new(0); // bumped when the place is being changed / became known

/// One day of the forecast.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    /// YYYY-MM-DD
    pub date: String,
    pub code: i32,
    pub min: i32,
    pub max: i32,
}

pub fn days() -> Vec<Day> {
    DAYS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn place_name() -> String {
    PLACE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn note() -> String {
    NOTE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn night() -> bool {
    DAYK.load(Relaxed) == 0
}

/// (temperature, WMO code) once a forecast arrived.
pub fn value() -> Option<(i32, i32)> {
    let t = TEMP.load(Relaxed);
    (t != i32::MIN).then(|| (t, CODE.load(Relaxed)))
}

/// A change worth a repaint.
#[allow(dead_code)]
pub fn sig() -> u64 {
    let g = GEN.load(Relaxed);
    (g << 32) | ((TEMP.load(Relaxed) as u32 as u64 & 0xFFFF) << 16) | (CODE.load(Relaxed) as u32 as u64 & 0xFFFF)
}

/// A change of the place name or the note.
#[allow(dead_code)]
pub fn place_sig() -> u64 {
    PLACE_GEN.load(Relaxed)
}

/// Asks the bar and an open panel to repaint after the data changed.
fn changed() {
    // SAFETY: invalidating our own bar windows from a background thread.
    unsafe { crate::bars::invalidate_all() };
    crate::ui::panel::refresh();
}

/// Starts the background fetch once: now, then every 30 minutes. A failed fetch is retried every 20 seconds.
pub fn refresh() {
    if ONCE.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        loop {
            let ok = fetch();
            if ok {
                changed();
                std::thread::sleep(std::time::Duration::from_secs(1800));
            } else {
                std::thread::sleep(std::time::Duration::from_secs(20));
            }
        }
    });
}

fn curl(url: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("curl.exe").args(["-s", "-L", "--max-time", "8", url]).creation_flags(0x0800_0000).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    (!s.trim().is_empty()).then_some(s)
}

/// A number value of a JSON field (the payloads here are small and flat).
fn num(s: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\":");
    let i = s.find(&pat)? + pat.len();
    let rest = s[i..].trim_start();
    let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
    rest[..end].trim().trim_matches('"').parse().ok()
}

/// The value of a JSON string field.
fn str_field(s: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let i = s.find(&pat)? + pat.len();
    let rest = &s[i..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// The array after `"key":[`.
fn arr<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\":[");
    let i = s.find(&pat)? + pat.len();
    let end = s[i..].find(']')?;
    Some(&s[i..i + end])
}

fn nums(a: &str) -> Vec<f64> {
    a.split(',').filter_map(|x| x.trim().trim_matches('"').parse().ok()).collect()
}

fn strs(a: &str) -> Vec<String> {
    a.split(',').map(|x| x.trim().trim_matches('"').to_string()).filter(|x| !x.is_empty()).collect()
}

fn place_file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("ProgramData")?).join(r"WinRust\weather.txt"))
}

/// Coordinates from the settings file, else from one IP lookup (saved to the file so it is asked once). The file may hold two
/// numbers, or a city name that Open-Meteo's geocoder resolves.
fn place() -> Option<(f64, f64)> {
    let file = place_file();
    if let Some(p) = &file {
        if let Ok(s) = std::fs::read_to_string(p) {
            let toks: Vec<&str> = s.split_whitespace().collect();
            if toks.len() >= 2 {
                if let (Ok(lat), Ok(lon)) = (toks[0].parse::<f64>(), toks[1].parse::<f64>()) {
                    let rest = toks[2..].join(" ");
                    if !rest.is_empty() {
                        *PLACE.lock().unwrap_or_else(|e| e.into_inner()) = rest;
                        PLACE_GEN.fetch_add(1, Relaxed);
                    }
                    return Some((lat, lon));
                }
            }
            let city = s.trim();
            if !city.is_empty() {
                if let Some((lat, lon)) = geocode(city, true) {
                    *PLACE.lock().unwrap_or_else(|e| e.into_inner()) = city.to_string();
                    PLACE_GEN.fetch_add(1, Relaxed);
                    return Some((lat, lon));
                }
            }
        }
    }
    let mut found: Option<(f64, f64, String)> = None;
    if let Some(s) = curl("https://freeipapi.com/api/json") {
        found = num(&s, "latitude").zip(num(&s, "longitude")).map(|(a, b)| (a, b, str_field(&s, "city").unwrap_or_default()));
    }
    if found.is_none() {
        if let Some(s) = curl("https://ipwho.is/") {
            found = num(&s, "latitude").zip(num(&s, "longitude")).map(|(a, b)| (a, b, str_field(&s, "city").unwrap_or_default()));
        }
    }
    if found.is_none() {
        if let Some(s) = curl("https://ipinfo.io/json") {
            if let Some(i) = s.find("\"loc\":\"") {
                let rest = &s[i + 7..];
                let end = rest.find('"').unwrap_or(rest.len());
                let n: Vec<f64> = rest[..end].split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if n.len() == 2 {
                    found = Some((n[0], n[1], str_field(&s, "city").unwrap_or_default()));
                }
            }
        }
    }
    let (lat, lon, city) = found?;
    if !city.is_empty() {
        *PLACE.lock().unwrap_or_else(|e| e.into_inner()) = city.clone();
        PLACE_GEN.fetch_add(1, Relaxed);
    }
    if let Some(p) = &file {
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, format!("{lat} {lon} {city}").trim_end());
    }
    Some((lat, lon))
}

/// A city name through Open-Meteo's geocoding API.
fn geocode(city: &str, ru: bool) -> Option<(f64, f64)> {
    let lang = if ru { "ru" } else { "en" };
    let s = curl(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language={lang}&format=json", encode(city)))?;
    num(&s, "latitude").zip(num(&s, "longitude"))
}

/// Percent-encoding for a query value (city names are UTF-8, often Cyrillic).
fn encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(*b as char),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// Fetches current conditions and the daily forecast; returns true when fresh data was stored.
fn fetch() -> bool {
    let Some((lat, lon)) = place() else { return false };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,weather_code,is_day&daily=temperature_2m_max,temperature_2m_min,weather_code&forecast_days=5&timezone=auto"
    );
    let Some(s) = curl(&url) else { return false };
    let mut ok = store_forecast(&s);
    if ok {
        GEN.fetch_add(1, Relaxed);
    } else {
        // `ok` unused mutation guard for clippy
        ok = false;
    }
    ok
}

/// Parses an Open-Meteo `forecast` payload into the statics. Pure, so the tests exercise it without the network.
fn store_forecast(s: &str) -> bool {
    let cur = s.find("\"current\":{").map_or(s, |i| &s[i..]);
    let mut ok = false;
    if let Some(t) = num(cur, "temperature_2m") {
        TEMP.store(t.round() as i32, Relaxed);
        ok = true;
    }
    if let Some(c) = num(cur, "weather_code") {
        CODE.store(c as i32, Relaxed);
    }
    if let Some(d) = num(cur, "is_day") {
        DAYK.store(d as i32, Relaxed);
    }
    let d = s.find("\"daily\":{").map_or("", |i| &s[i..]);
    if let (Some(times), Some(max), Some(min), Some(codes)) = (arr(d, "time"), arr(d, "temperature_2m_max"), arr(d, "temperature_2m_min"), arr(d, "weather_code")) {
        let (times, max, min, codes) = (strs(times), nums(max), nums(min), nums(codes));
        let days: Vec<Day> = times
            .iter()
            .enumerate()
            .filter_map(|(i, date)| Some(Day { date: date.clone(), code: *codes.get(i)? as i32, min: min.get(i)?.round() as i32, max: max.get(i)?.round() as i32 }))
            .collect();
        if !days.is_empty() {
            *DAYS.lock().unwrap_or_else(|e| e.into_inner()) = days;
            ok = true;
        }
    }
    ok
}

/// The city in the weather panel's field: resolved through Open-Meteo's geocoding, saved to the place file.
pub fn set_city(name: &str) {
    let name = name.trim().to_string();
    if name.is_empty() {
        return;
    }
    NOTE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PLACE_GEN.fetch_add(1, Relaxed);
    PLACE.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&name);
    changed();
    std::thread::spawn(move || {
        let Some((lat, lon)) = geocode(&name, true) else {
            *NOTE.lock().unwrap_or_else(|e| e.into_inner()) = t!("Город не найден", "City not found", ja: "都市が見つかりません", pt: "Cidade não encontrada", zh: "未找到城市").to_string();
            // the old place stays in the file: show its name again
            let _ = reload_place_name();
            PLACE_GEN.fetch_add(1, Relaxed);
            changed();
            return;
        };
        if let Some(p) = place_file() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, format!("{lat} {lon} {name}"));
        }
        *NOTE.lock().unwrap_or_else(|e| e.into_inner()) = String::new();
        if fetch() {
            GEN.fetch_add(1, Relaxed);
        }
        PLACE_GEN.fetch_add(1, Relaxed);
        changed();
    });
}

fn reload_place_name() -> Option<()> {
    let s = std::fs::read_to_string(place_file()?).ok()?;
    let toks: Vec<&str> = s.split_whitespace().collect();
    let rest = toks.get(2..)?.join(" ");
    if !rest.is_empty() {
        *PLACE.lock().unwrap_or_else(|e| e.into_inner()) = rest;
    }
    Some(())
}

/// Opens the weather: the Windows Weather app when it is installed, else the forecast page in the browser.
pub fn open_app() {
    use std::os::windows::process::CommandExt;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    std::thread::spawn(|| {
        // SAFETY: COM is set up for this thread alone, and the activation manager starts the Store app by its id.
        let started = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let ok = crate::launch::activate_app("Microsoft.BingWeather_8wekyb3d8bbwe!App");
            if com {
                CoUninitialize();
            }
            ok
        };
        if !started {
            let _ = Command::new("cmd.exe").args(["/c", "start", "", "https://www.msn.com/ru-ru/weather"]).creation_flags(0x0800_0000).spawn();
        }
    });
}

/// The chip's tooltip: the sky in words and the temperature.
#[allow(dead_code)]
pub fn tooltip() -> String {
    match value() {
        Some((t, c)) => format!("{} · {t}°", condition(c)),
        None => t!("Погода", "Weather", ja: "天気", pt: "Clima", zh: "天气").to_string(),
    }
}

/// The bar chip's tooltip: the place, the sky in words, the temperature and that a click opens the forecast.
pub fn bar_tooltip() -> String {
    let place = place_name();
    let base = tooltip();
    let hint = if place.is_empty() { base } else { format!("{place} · {base}") };
    tf!(
        "{hint} · нажмите, чтобы открыть прогноз",
        "{hint} · click to open the forecast",
        ja: "{hint} · クリックで予報を開く",
        pt: "{hint} · clique para abrir a previsão",
        zh: "{hint} · 单击打开天气预报"
    )
}

pub fn condition(code: i32) -> &'static str {
    match code {
        0 | 1 => t!("Ясно", "Clear", ja: "晴れ", pt: "Céu limpo", zh: "晴"),
        2 => t!("Малооблачно", "Partly cloudy", ja: "晴れ時々曇り", pt: "Parcialmente nublado", zh: "少云"),
        3 => t!("Облачно", "Cloudy", ja: "曇り", pt: "Nublado", zh: "多云"),
        45 | 48 => t!("Туман", "Fog", ja: "霧", pt: "Neblina", zh: "雾"),
        51..=57 => t!("Морось", "Drizzle", ja: "霧雨", pt: "Garoa", zh: "毛毛雨"),
        61..=67 | 80..=82 => t!("Дождь", "Rain", ja: "雨", pt: "Chuva", zh: "雨"),
        71..=77 | 85..=86 => t!("Снег", "Snow", ja: "雪", pt: "Neve", zh: "雪"),
        95..=99 => t!("Гроза", "Thunderstorm", ja: "雷雨", pt: "Trovoada", zh: "雷暴"),
        _ => t!("Погода", "Weather", ja: "天気", pt: "Clima", zh: "天气"),
    }
}

/// What the sky looks like, for the drawings: clear, partly cloudy, overcast, fog, rain, snow, thunder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    Snow,
    Thunder,
}

pub fn sky(code: i32, night: bool) -> Sky {
    match code {
        0 | 1 => {
            if night {
                Sky::Clear
            } else {
                Sky::Clear
            }
        }
        2 => Sky::Partly,
        3 => Sky::Cloudy,
        45 | 48 => Sky::Fog,
        51..=57 | 61..=67 | 80..=82 => Sky::Rain,
        71..=77 | 85..=86 => Sky::Snow,
        95..=99 => Sky::Thunder,
        _ => Sky::Cloudy,
    }
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The weekday of a `YYYY-MM-DD` date: 0 = Monday .. 6 = Sunday.
pub fn weekday(date: &str) -> Option<usize> {
    let mut it = date.split('-');
    let y: i32 = it.next()?.parse().ok()?;
    let m: u32 = it.next()?.parse().ok()?;
    let d: u32 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // 1970-01-01 was a Thursday (3)
    Some((days_from_civil(y, m, d) + 3).rem_euclid(7) as usize)
}

/// The civil date of a count of days since 1970-01-01 (Howard Hinnant's algorithm, the inverse of [`days_from_civil`]).
fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    ((y + i64::from(m <= 2)) as i32, m as u32, d as u32)
}

/// The forecast shown by `--render-panel weather` (and available to the tests): a made-up Russian December, no network, no
/// saved place touched. The days start today, so the first labels read "Сегодня" and "Завтра".
pub fn demo() {
    TEMP.store(-4, Relaxed);
    CODE.store(71, Relaxed);
    DAYK.store(1, Relaxed);
    *PLACE.lock().unwrap_or_else(|e| e.into_inner()) = "Москва".into();
    NOTE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    let today = local_date();
    let base = today.split('-').filter_map(|x| x.parse::<i64>().ok()).collect::<Vec<_>>();
    let start = if base.len() == 3 { days_from_civil(base[0] as i32, base[1] as u32, base[2] as u32) } else { 0 };
    let shapes = [(71, -9, -2), (3, -5, 1), (0, -4, 2), (61, 0, 4), (2, -2, 3)];
    let days: Vec<Day> = shapes
        .iter()
        .enumerate()
        .map(|(i, &(code, min, max))| {
            let (y, m, d) = civil_from_days(start + i as i64);
            Day { date: format!("{y:04}-{m:02}-{d:02}"), code, min, max }
        })
        .collect();
    *DAYS.lock().unwrap_or_else(|e| e.into_inner()) = days;
    GEN.fetch_add(1, Relaxed);
    PLACE_GEN.fetch_add(1, Relaxed);
}

/// Today's local date as YYYY-MM-DD.
pub fn local_date() -> String {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: a plain local-time read into a stack struct.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}

/// "today", "tomorrow" or the short weekday of a date relative to `today`.
pub fn day_label(date: &str, today: &str) -> String {
    if date == today {
        return t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天").to_string();
    }
    let wd = weekday(date);
    let delta = match (weekday(today), wd) {
        (Some(a), Some(b)) => (b as i32 - a as i32).rem_euclid(7),
        _ => 0,
    };
    if delta == 1 {
        return t!("Завтра", "Tomorrow", ja: "明日", pt: "Amanhã", zh: "明天").to_string();
    }
    match wd {
        Some(0) => t!("Пн", "Mon", ja: "月", pt: "Seg", zh: "周一").to_string(),
        Some(1) => t!("Вт", "Tue", ja: "火", pt: "Ter", zh: "周二").to_string(),
        Some(2) => t!("Ср", "Wed", ja: "水", pt: "Qua", zh: "周三").to_string(),
        Some(3) => t!("Чт", "Thu", ja: "木", pt: "Qui", zh: "周四").to_string(),
        Some(4) => t!("Пт", "Fri", ja: "金", pt: "Sex", zh: "周五").to_string(),
        Some(5) => t!("Сб", "Sat", ja: "土", pt: "Sáb", zh: "周六").to_string(),
        Some(6) => t!("Вс", "Sun", ja: "日", pt: "Dom", zh: "周日").to_string(),
        _ => date.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"latitude":55.75,"longitude":37.62,"current":{"time":"2026-12-20T12:00","interval":900,"temperature_2m":-4.3,"weather_code":71,"is_day":1},"daily":{"time":["2026-12-20","2026-12-21","2026-12-22"],"weather_code":[71,3,0],"temperature_2m_max":[-2.1,1.4,3.0],"temperature_2m_min":[-8.6,-5.0,-4.2]}}"#;

    #[test]
    fn a_forecast_payload_fills_the_current_conditions_and_the_days() {
        assert!(store_forecast(SAMPLE));
        assert_eq!(value(), Some((-4, 71)));
        assert!(!night());
        let d = days();
        assert_eq!(d.len(), 3);
        assert_eq!(d[0], Day { date: "2026-12-20".into(), code: 71, min: -9, max: -2 });
        assert_eq!(d[1], Day { date: "2026-12-21".into(), code: 3, min: -5, max: 1 });
        assert_eq!(condition(71), t!("Снег", "Snow", ja: "雪", pt: "Neve", zh: "雪"));
    }

    #[test]
    fn weekdays_and_labels_follow_the_calendar() {
        // 2026-12-20 is a Sunday, 2026-12-19 a Saturday, 2026-12-21 a Monday
        assert_eq!(weekday("2026-12-20"), Some(6));
        assert_eq!(weekday("2026-12-19"), Some(5));
        assert_eq!(weekday("2026-12-21"), Some(0));
        assert_eq!(weekday("2026-13-01"), None);
        assert_eq!(weekday("bogus"), None);
        assert_eq!(day_label("2026-12-20", "2026-12-20"), t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天"));
        assert_eq!(day_label("2026-12-21", "2026-12-20"), t!("Завтра", "Tomorrow", ja: "明日", pt: "Amanhã", zh: "明天"));
        assert_eq!(day_label("2026-12-23", "2026-12-20"), t!("Ср", "Wed", ja: "水", pt: "Qua", zh: "周三"));
        assert_eq!(local_date().len(), 10);
    }

    #[test]
    fn the_flat_json_readers_find_fields_and_arrays() {
        assert_eq!(num(SAMPLE, "temperature_2m"), Some(-4.3));
        assert_eq!(num(SAMPLE, "missing"), None);
        assert_eq!(str_field(r#"{"city":"Москва","x":1}"#, "city").as_deref(), Some("Москва"));
        assert_eq!(nums(arr(SAMPLE, "temperature_2m_max").unwrap()), vec![-2.1, 1.4, 3.0]);
        assert_eq!(strs(arr(SAMPLE, "time").unwrap()), vec!["2026-12-20", "2026-12-21", "2026-12-22"]);
        assert_eq!(encode("Нижний Новгород"), "%D0%9D%D0%B8%D0%B6%D0%BD%D0%B8%D0%B9%20%D0%9D%D0%BE%D0%B2%D0%B3%D0%BE%D1%80%D0%BE%D0%B4");
    }

    #[test]
    fn sky_kinds_group_the_wmo_codes() {
        assert_eq!(sky(0, false), Sky::Clear);
        assert_eq!(sky(2, false), Sky::Partly);
        assert_eq!(sky(45, true), Sky::Fog);
        assert_eq!(sky(61, true), Sky::Rain);
        assert_eq!(sky(85, true), Sky::Snow);
        assert_eq!(sky(96, true), Sky::Thunder);
        assert_eq!(sky(999, true), Sky::Cloudy);
    }
}
