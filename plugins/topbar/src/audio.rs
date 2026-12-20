//! topbar: the sound devices of the quick settings (Core Audio): the active playback and recording devices with a name, a line
//! about each (the adapter and how it is connected) and a kind, and the switch of the default one. Every call asks Windows
//! again; all of them come from the bar's UI thread, where COM is initialized.
#![allow(non_snake_case)] // the method names of the COM interface below
use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        Media::Audio::{
            AudioSessionStateExpired, DEVICE_STATE_ACTIVE, EDataFlow, IAudioSessionControl2, IAudioSessionManager2, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
            eCapture, eCommunications, eConsole, eMultimedia, eRender,
        },
        System::Com::{
            CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ,
            StructuredStorage::{PropVariantToStringAlloc, PropVariantToUInt32WithDefault},
        },
    },
    core::{GUID, HRESULT, Interface, PCWSTR},
};

use crate::ui::quick_popup::{Audio, Device, Kind};

const fn key(fmtid: u128, pid: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: GUID::from_u128(fmtid), pid }
}

/// `PKEY_Device_DeviceDesc`: "Speakers", the endpoint's own name (its friendly name adds the adapter in brackets).
const DEVICE_DESC: PROPERTYKEY = key(0xa45c254e_df1c_4efd_8020_67d146a850e0, 2);
const DEVICE_FRIENDLY_NAME: PROPERTYKEY = key(0xa45c254e_df1c_4efd_8020_67d146a850e0, 14);
/// `PKEY_DeviceInterface_FriendlyName`: the adapter, "Realtek(R) Audio".
const ADAPTER_NAME: PROPERTYKEY = key(0x026e516e_b814_414b_83cd_856d6fef4822, 2);
/// `PKEY_AudioEndpoint_FormFactor`: 1 speakers, 3 headphones, 4 microphone, 5 headset, 9 a display's speakers, ...
const FORM_FACTOR: PROPERTYKEY = key(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e, 0);

fn enumerator() -> Option<IMMDeviceEnumerator> {
    // SAFETY: creates the system's enumerator; COM is up on the bar's thread.
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() }
}

pub(crate) fn id_of(d: &IMMDevice) -> Option<String> {
    // SAFETY: `GetId` hands out a string we free.
    unsafe {
        let p = d.GetId().ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

/// The Class of Device the Bluetooth stack keeps for a paired device (`BTHPORT\Parameters\Devices\<address>\COD`, readable with
/// normal rights): the endpoint's connector id carries the address as a run of 12 hex digits.
fn bt_class(connector: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    hex12_runs(connector).find_map(|mac| {
        let key = wide(&format!(r"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices\{mac}"));
        let (mut v, mut n) = (0u32, 4u32);
        // SAFETY: a DWORD read into a local of that size.
        let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), wide("COD").as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut v).cast(), &mut n) } == 0;
        ok.then_some(v)
    })
}

/// The runs of exactly 12 hex digits in `s` (Bluetooth addresses in a device id).
fn hex12_runs(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_hexdigit()).filter(|r| r.len() == 12)
}

/// A Bluetooth audio device by its class: a speaker (loudspeaker, portable or car audio, hi-fi) or something worn (headset,
/// hands-free, headphones). None for what the class does not say (the device is then taken for headphones, as before).
fn bt_kind(cod: u32) -> Option<Kind> {
    if (cod >> 8) & 0x1f != 4 {
        return None; // not Audio/Video
    }
    match (cod >> 2) & 0x3f {
        5 | 7 | 8 | 10 => Some(Kind::Speakers),
        1 | 2 | 6 => Some(Kind::Headphones),
        _ => None,
    }
}

/// Where the device hangs: Bluetooth, USB, or the machine's own audio chip, from the device it is connected to; and that device's id.
fn link_of(d: &IMMDevice) -> (&'static str, String) {
    // SAFETY: the topology of an endpoint has one connector; the id it names is freed.
    let id = unsafe {
        (|| {
            let topo: IDeviceTopology = d.Activate(CLSCTX_ALL, None).ok()?;
            let p = topo.GetConnector(0).ok()?.GetDeviceIdConnectedTo().ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        })()
    };
    let id = id.unwrap_or_default().to_lowercase();
    let link = if id.contains("bth") {
        "bluetooth"
    } else if id.contains("usb") {
        "usb"
    } else if id.contains("hdaudio") || id.contains("hdaudbus") || id.contains("intelaudio") || id.contains("acp") {
        "builtin"
    } else {
        ""
    };
    (link, id)
}

fn device(d: &IMMDevice, capture: bool, current: Option<&str>) -> Option<Device> {
    let id = id_of(d)?;
    // SAFETY: reads properties of the device; every string is freed.
    let (name, adapter, form) = unsafe {
        let store = d.OpenPropertyStore(STGM_READ).ok()?;
        let text = |k: &PROPERTYKEY| {
            let v = store.GetValue(k).ok()?;
            let p = PropVariantToStringAlloc(&v).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.filter(|s| !s.is_empty())
        };
        let form = store.GetValue(&FORM_FACTOR).ok().map_or(10, |v| PropVariantToUInt32WithDefault(&v, 10));
        (text(&DEVICE_DESC).or_else(|| text(&DEVICE_FRIENDLY_NAME)).unwrap_or_else(|| id.clone()), text(&ADAPTER_NAME).unwrap_or_default().replace("(R)", "").replace("(TM)", ""), form)
    };
    let (link, connector) = link_of(d);
    let bt = if link == "bluetooth" { bt_class(&connector).and_then(bt_kind) } else { None };
    let kind = match (capture, form, link) {
        (true, 5 | 6, _) | (true, _, "bluetooth") => Kind::Headphones,
        (true, ..) => Kind::Microphone,
        (false, _, "bluetooth") => bt.unwrap_or(Kind::Headphones),
        (false, 3 | 5, _) => Kind::Headphones,
        (false, 9, _) => Kind::Monitor,
        _ => Kind::Speakers,
    };
    let adapter = adapter.trim().to_string();
    // a Bluetooth device goes by its own name ("Yandex Station", "AirPods Pro"), not by "Speakers" / "Headphones" (the design's list)
    let name = if link == "bluetooth" && !adapter.is_empty() { adapter.clone() } else { name };
    let sub = match (link, kind) {
        ("bluetooth", Kind::Headphones) if capture => t!("Bluetooth-гарнитура", "Bluetooth headset", ja: "Bluetooth ヘッドセット", pt: "Headset Bluetooth", zh: "蓝牙耳机").to_string(),
        ("bluetooth", _) => "Bluetooth".to_string(),
        (_, Kind::Monitor) => format!("{} \u{b7} {}", t!("Динамики монитора", "Monitor speakers", ja: "モニターのスピーカー", pt: "Alto-falantes do monitor", zh: "显示器扬声器"), adapter).trim_end_matches(" \u{b7} ").to_string(),
        ("usb", _) => format!("{adapter} \u{b7} USB"),
        ("builtin", _) => format!("{adapter} \u{b7} {}", t!("встроенный", "built-in", ja: "内蔵", pt: "integrado", zh: "内置")),
        _ => adapter,
    };
    Some(Device { current: current == Some(id.as_str()), id, name, sub: sub.trim_start_matches(" \u{b7} ").to_string(), kind })
}

fn devices(e: &IMMDeviceEnumerator, capture: bool) -> Vec<Device> {
    let flow: EDataFlow = if capture { eCapture } else { eRender };
    // SAFETY: plain enumeration calls.
    unsafe {
        let cur = e.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| id_of(&d));
        let Ok(col) = e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return Vec::new() };
        (0..col.GetCount().unwrap_or(0)).filter_map(|i| col.Item(i).ok()).filter_map(|d| device(&d, capture, cur.as_deref())).collect()
    }
}

/// The active playback and recording devices, the default of each flagged.
pub(crate) fn read() -> Audio {
    enumerator().map(|e| Audio { outputs: devices(&e, false), inputs: devices(&e, true) }).unwrap_or_default()
}

/// One application on the default output. Several WASAPI sessions of the same process are one row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AppSession {
    pub pid: u32,
    pub exe: String,
    pub name: String,
    /// 0..1.
    pub volume: f32,
    pub muted: bool,
}

thread_local! {
    /// The controls of the last [`sessions`] call, by process, for [`set_app_volume`] and [`set_app_mute`].
    static SESS: std::cell::RefCell<Vec<(u32, ISimpleAudioVolume)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The full path of a process, "" when it cannot be opened.
fn process_exe(pid: u32) -> String {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    // SAFETY: the handle is closed here; the buffer is ours and its length is given in UTF-16 units.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..len as usize]) }
    }
}

/// The row name of a process: its exe's file stem, or "PID 1234" when the path is not known.
pub(crate) fn app_name(exe: &str, pid: u32) -> String {
    std::path::Path::new(exe).file_stem().map(|s| s.to_string_lossy().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("PID {pid}"))
}

/// Active sessions of the default output, one row per process, sorted by name. Also refreshes the per-process controls used
/// by [`set_app_volume`] and [`set_app_mute`].
pub(crate) fn sessions() -> Vec<AppSession> {
    let mut out: std::collections::HashMap<u32, AppSession> = std::collections::HashMap::new();
    let mut cache: Vec<(u32, ISimpleAudioVolume)> = Vec::new();
    // SAFETY: COM is up on the bar's thread; the interfaces live in the locals and the cache.
    unsafe {
        if let Some(e) = enumerator()
            && let Ok(dev) = e.GetDefaultAudioEndpoint(eRender, eConsole)
            && let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)
            && let Ok(list) = mgr.GetSessionEnumerator()
            && let Ok(n) = list.GetCount()
        {
            for i in 0..n {
                let Ok(ctrl) = list.GetSession(i) else { continue };
                if let Ok(state) = ctrl.GetState()
                    && state == AudioSessionStateExpired
                {
                    continue;
                }
                let Ok(c2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
                let pid = c2.GetProcessId().unwrap_or(0);
                if pid == 0 {
                    continue; // system sounds have no process: not a mixer row
                }
                let Ok(vol) = ctrl.cast::<ISimpleAudioVolume>() else { continue };
                let volume = vol.GetMasterVolume().unwrap_or(1.0);
                let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                cache.push((pid, vol));
                out.entry(pid).or_insert_with(|| {
                    let exe = process_exe(pid);
                    let name = app_name(&exe, pid);
                    AppSession { pid, exe, name, volume, muted }
                });
            }
        }
    }
    SESS.with_borrow_mut(|c| *c = cache);
    let mut v: Vec<AppSession> = out.into_values().collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

/// Sets the volume (0..1) of every session of `pid`.
pub(crate) fn set_app_volume(pid: u32, v: f32) {
    let v = v.clamp(0.0, 1.0);
    SESS.with_borrow(|c| {
        for (p, vol) in c {
            if *p == pid {
                // SAFETY: the control came from the audio engine; a closed session just refuses.
                let _ = unsafe { vol.SetMasterVolume(v, std::ptr::null()) };
            }
        }
    });
}

/// Mutes or unmutes every session of `pid`.
pub(crate) fn set_app_mute(pid: u32, muted: bool) {
    SESS.with_borrow(|c| {
        for (p, vol) in c {
            if *p == pid {
                // SAFETY: as in `set_app_volume`.
                let _ = unsafe { vol.SetMute(muted, std::ptr::null()) };
            }
        }
    });
}

// The system's own switch of the default device. It has no documented API: this is the COM class Windows' sound panel and every
// sound switcher use (PolicyConfigClient); only the one method SetDefaultEndpoint is called, the rest are placeholders that
// keep the vtable in place.
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows::core::IUnknown {
    fn GetMixFormat(&self, dev: PCWSTR, fmt: *mut *mut c_void) -> HRESULT;
    fn GetDeviceFormat(&self, dev: PCWSTR, default: i32, fmt: *mut *mut c_void) -> HRESULT;
    fn ResetDeviceFormat(&self, dev: PCWSTR) -> HRESULT;
    fn SetDeviceFormat(&self, dev: PCWSTR, a: *mut c_void, b: *mut c_void) -> HRESULT;
    fn GetProcessingPeriod(&self, dev: PCWSTR, default: i32, a: *mut i64, b: *mut i64) -> HRESULT;
    fn SetProcessingPeriod(&self, dev: PCWSTR, a: *mut i64) -> HRESULT;
    fn GetShareMode(&self, dev: PCWSTR, m: *mut c_void) -> HRESULT;
    fn SetShareMode(&self, dev: PCWSTR, m: *mut c_void) -> HRESULT;
    fn GetPropertyValue(&self, dev: PCWSTR, fx: i32, key: *const c_void, v: *mut c_void) -> HRESULT;
    fn SetPropertyValue(&self, dev: PCWSTR, fx: i32, key: *const c_void, v: *mut c_void) -> HRESULT;
    fn SetDefaultEndpoint(&self, dev: PCWSTR, role: i32) -> HRESULT;
    fn SetEndpointVisibility(&self, dev: PCWSTR, visible: i32) -> HRESULT;
}

const POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Makes device `id` the default one of its kind: for apps (the console role) and for media always, and for calls only if the
/// calls used the very device that apps did (a separate headset for calls stays what the user set).
pub(crate) fn set_default(id: &str, capture: bool) -> bool {
    let Some(e) = enumerator() else { return false };
    let flow: EDataFlow = if capture { eCapture } else { eRender };
    // SAFETY: the system's policy class, asked for the one method it is used for; the id is NUL-terminated.
    unsafe {
        let same_calls = {
            let of = |role| e.GetDefaultAudioEndpoint(flow, role).ok().and_then(|d| id_of(&d));
            let calls = of(eCommunications);
            calls.is_none() || calls == of(eConsole)
        };
        let Ok(pc) = CoCreateInstance::<_, IPolicyConfig>(&POLICY_CONFIG_CLIENT, None, CLSCTX_ALL) else { return false };
        let w: Vec<u16> = id.encode_utf16().chain([0]).collect();
        let roles = [eConsole, eMultimedia].into_iter().chain(same_calls.then_some(eCommunications));
        // every role is set (no short circuit), and the call is a success if each one was
        let done: Vec<bool> = roles.map(|r| pc.SetDefaultEndpoint(PCWSTR(w.as_ptr()), r.0).is_ok()).collect();
        done.into_iter().all(|ok| ok)
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    /// Reads the machine's own devices (none on a box without sound): at most one is the default of its kind.
    #[test]
    fn the_machines_devices_have_at_most_one_default_each() {
        // SAFETY: COM for this test's thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let a = super::read();
        for list in [&a.outputs, &a.inputs] {
            assert!(list.iter().filter(|d| d.current).count() <= 1);
            assert!(list.iter().all(|d| !d.id.is_empty() && !d.name.is_empty()));
        }
        for d in a.outputs.iter().chain(&a.inputs) {
            eprintln!("{:?} | {} | {} | current={}", d.kind, d.name, d.sub, d.current);
        }
    }

    /// The Yandex Station (Audio/Video, loudspeaker) showed as "Speakers" with a headphones icon.
    #[test]
    fn a_bluetooth_device_is_a_speaker_or_headphones_by_its_class() {
        use crate::ui::quick_popup::Kind;
        assert_eq!(super::bt_kind(0x4C0414), Some(Kind::Speakers)); // Yandex Station
        assert_eq!(super::bt_kind(0x240418), Some(Kind::Headphones)); // AirPods Pro
        assert_eq!(super::bt_kind(0x200404), Some(Kind::Headphones)); // a wearable headset
        assert_eq!(super::bt_kind(0x5A020C), None); // a phone: not Audio/Video
        let id = r"{2}.\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}_vid&00021d6b_pid&0246#7&2bd3f4c&0&3c0b4f89b9ff_c00000000#{6994ad04}";
        assert!(super::hex12_runs(id).any(|r| r == "3c0b4f89b9ff"));
    }
}
