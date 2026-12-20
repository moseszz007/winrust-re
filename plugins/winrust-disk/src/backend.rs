//! What WinRust Disk asks of the machine: which drives there are, whether it may read a raw volume, the scans, the deletion, a
//! folder shown in the file manager, the UAC prompt. The window talks to a [`Backend`], so a render, a benchmark and a test run it
//! on a fake that touches nothing; only [`Real`] ever reads a drive or deletes a file.
use std::{
    collections::HashMap,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::FileSystem::{GetCompressedFileSizeW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW},
    UI::{
        Shell::{IsUserAnAdmin, ShellExecuteW},
        WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_SHOWNORMAL},
    },
};
use winrust_common::mft::{self, Rec, ROOT};
use winrust_common::t;

use crate::delete::{self, How};
use crate::model::{build, DiskData};

/// A drive in the title bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveInfo {
    pub letter: char,
    /// "Local Disk", "Data", "USB Drive": the volume's name, or a name for what it is.
    pub label: String,
    /// "NTFS", "exFAT", ..
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
}

impl DriveInfo {
    #[must_use]
    pub fn ntfs(&self) -> bool {
        self.fs.eq_ignore_ascii_case("NTFS")
    }
}

pub trait Backend: Send + Sync {
    fn drives(&self) -> Vec<DriveInfo>;
    /// Whether the program may open a raw volume (the file table).
    fn is_admin(&self) -> bool;
    /// Reads a whole drive. `slow` walks the folders instead of reading the NTFS file table. `progress(done, of)`. Blocks: call it
    /// from a worker.
    fn scan(&self, drive: char, slow: bool, progress: &mut dyn FnMut(u64, u64)) -> Result<DiskData, String>;
    /// See [`delete::delete`]; blocks too. `owner` is the window the shell's own questions are modal to.
    fn delete(&self, paths: &[PathBuf], how: How, confirmed: bool, owner: isize) -> Result<(), String>;
    /// Shows `path` in the file manager.
    fn reveal(&self, path: &str);
    /// Starts this program again with administrator rights (the UAC prompt) for `drive`; whether the user agreed.
    fn restart_elevated(&self, drive: char) -> bool;
    /// Runs `job` on a thread of its own (a test backend runs it on the spot, so that it can look at the outcome).
    fn spawn(&self, job: Box<dyn FnOnce() + Send>);
}

use winrust_common::wide;

use winrust_common::from_wide;

/// The token's elevation type: 3 is the split token Explorer gives, which a UAC request raises. Anything else without admin
/// rights cannot be raised from here: a standard user (1), or the "basic user" token `runas /trustlevel` derives from an
/// elevated one (WinRust starts the bar, the search and what they open with it), which still says 2 (full). From that one
/// a UAC request quietly starts another copy without rights.
fn elevation() -> i32 {
    use windows_sys::Win32::{Security::{GetTokenInformation, TokenElevationType, TOKEN_QUERY}, System::Threading::{GetCurrentProcess, OpenProcessToken}};
    let (mut token, mut kind, mut len) = (null_mut(), 0i32, 0u32);
    // SAFETY: plain queries; the out-parameters are locals, the handle is closed.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return 1;
        }
        let ok = GetTokenInformation(token, TokenElevationType, (&mut kind as *mut i32).cast(), 4, &mut len) != 0;
        CloseHandle(token);
        if ok { kind } else { 1 }
    }
}

/// Explorer is the shell (not WinRust's file manager): it can start a program with its own token.
fn explorer_is_shell() -> bool {
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain queries; the buffer is as long as is said, the handle is closed.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let (mut buf, mut len) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(process);
        ok && from_wide(&buf[..len as usize]).to_lowercase().ends_with(r"\explorer.exe")
    }
}

/// Explorer starts programs without arguments: the copy it starts finds them here (written a moment before).
fn note_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join(r"WinRust\disk-start.txt"))
}

/// The arguments the copy started through Explorer was meant to get: only a note written within the last 30 s counts.
pub fn take_note() -> Option<Vec<String>> {
    let path = note_path()?;
    let fresh = path.metadata().ok()?.modified().ok()?.elapsed().is_ok_and(|e| e.as_secs() < 30);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    fresh.then(|| text.split_whitespace().map(String::from).collect())
}

/// The machine.
pub struct Real;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

impl Backend for Real {
    fn drives(&self) -> Vec<DriveInfo> {
        // SAFETY: plain queries with buffers of our own.
        let mask = unsafe { GetLogicalDrives() };
        ('A'..='Z')
            .filter(|c| mask & (1 << (*c as u8 - b'A')) != 0)
            .filter_map(|c| {
                let root = wide(&format!("{c}:\\"));
                let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
                if kind != DRIVE_FIXED && !(kind == DRIVE_REMOVABLE && c > 'B') {
                    return None;
                }
                let (mut free, mut total, mut any) = (0u64, 0u64, 0u64);
                // SAFETY: out-parameters are locals.
                if unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, &mut any) } == 0 || total == 0 {
                    return None; // an empty card reader
                }
                let (mut name, mut fs) = ([0u16; 261], [0u16; 64]);
                // SAFETY: the buffers are as long as is said.
                unsafe { GetVolumeInformationW(root.as_ptr(), name.as_mut_ptr(), 261, null_mut(), null_mut(), null_mut(), fs.as_mut_ptr(), 64) };
                let label = from_wide(&name);
                let removable = kind == DRIVE_REMOVABLE;
                Some(DriveInfo {
                    letter: c,
                    label: if label.is_empty() {
                        if removable {
                            t!("USB-диск", "USB Drive", ja: "USB ドライブ", pt: "Disco USB", zh: "USB 驱动器").into()
                        } else {
                            t!("Локальный диск", "Local Disk", ja: "ローカル ディスク", pt: "Disco local", zh: "本地磁盘").into()
                        }
                    } else {
                        label
                    },
                    fs: from_wide(&fs),
                    total,
                    free,
                    removable,
                })
            })
            .collect()
    }

    fn is_admin(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { IsUserAnAdmin() != 0 }
    }

    fn scan(&self, drive: char, slow: bool, progress: &mut dyn FnMut(u64, u64)) -> Result<DiskData, String> {
        let recs = if slow {
            let used = self.drives().into_iter().find(|d| d.letter == drive).map_or(0, |d| d.total.saturating_sub(d.free));
            walk(Path::new(&format!("{drive}:\\")), used, progress)
        } else {
            mft::scan_with(drive, progress)?
        };
        Ok(DiskData::read(build(recs), drive))
    }

    fn delete(&self, paths: &[PathBuf], how: How, confirmed: bool, owner: isize) -> Result<(), String> {
        delete::delete(paths, how, confirmed, owner)
    }

    fn reveal(&self, path: &str) {
        winrust_common::reveal(path);
    }

    fn restart_elevated(&self, drive: char) -> bool {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let via_shell = std::env::args().any(|a| a == "--via-shell");
        if elevation() != 3 && !via_shell && explorer_is_shell() && let Some(note) = note_path() {
            // a token UAC cannot raise: Explorer starts a copy with its own, and that one asks
            let _ = note.parent().map(std::fs::create_dir_all);
            if std::fs::write(&note, format!("{drive}: --via-shell")).is_ok() && std::process::Command::new("explorer.exe").arg(&exe).spawn().is_ok() {
                return true;
            }
        }
        // the copy it starts is told it is the elevated one, so that it never asks again (see `main`)
        // SAFETY: NUL-terminated strings that live for the call.
        let r = unsafe { ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe).as_ptr(), wide(&format!("{drive}: --elevated")).as_ptr(), null(), SW_SHOWNORMAL) };
        r as usize > 32
    }

    fn spawn(&self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }
}

/// What a file takes on the disk. A compressed or a sparse file occupies less than its length (a sparse one can be a hundred times
/// less), and the length would make the map claim space that is free: for those the file system is asked how many clusters are in
/// use. Any other file is its length rounded up to a cluster (one of 4 KB for every drive, as the slow scan has always done).
fn on_disk(path: &Path, meta: &std::fs::Metadata) -> u64 {
    const SPARSE: u32 = 0x200;
    const COMPRESSED: u32 = 0x800;
    if meta.file_attributes() & (SPARSE | COMPRESSED) != 0 {
        let (mut high, p) = (0u32, wide(&path.to_string_lossy()));
        // SAFETY: `p` is NUL-terminated and lives for the call; `high` is a local out-parameter.
        let low = unsafe { GetCompressedFileSizeW(p.as_ptr(), &mut high) };
        // u32::MAX is also a valid low half: only with an error set is it a failure (the file is then counted by its length)
        if low != u32::MAX || std::io::Error::last_os_error().raw_os_error() == Some(0) {
            return u64::from(high) << 32 | u64::from(low);
        }
    }
    meta.len().div_ceil(4096) * 4096
}

/// The slow scan: every folder under `root` read with the ordinary calls, the way a program without administrator rights (or on a
/// drive that is not NTFS) has to. A folder it cannot open is left out. Links are not followed. `used` is how much of the drive is in
/// use, to say how far along it is: `progress(files so far, files there will be)`.
pub fn walk(root: &Path, used: u64, progress: &mut dyn FnMut(u64, u64)) -> HashMap<u32, Rec> {
    let mut recs = HashMap::new();
    recs.insert(ROOT, Rec { parent: ROOT, name: ".".into(), dir: true, alloc: 0, logical: 0 });
    // 8 is the record the MFT reader skips ($BadClus): the numbers start above the reserved ones
    let mut next = 16u32;
    let mut stack = vec![(root.to_path_buf(), ROOT)];
    let (mut files, mut bytes) = (0u64, 0u64);
    while let Some((dir, parent)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            // The entry's own attributes, not its target's: a link to a folder of any kind (symlink, junction, mount point) is not
            // walked, what it points at is somewhere else on the map and deleting the link takes the link alone. A file that is a
            // reparse point (a OneDrive placeholder, a deduplicated file) is a file like any other.
            let Ok(meta) = e.metadata() else { continue };
            if meta.file_type().is_symlink() || (meta.is_dir() && meta.file_attributes() & 0x400 != 0) {
                continue; // 0x400: FILE_ATTRIBUTE_REPARSE_POINT
            }
            let kind = meta.file_type();
            let id = next;
            next += 1;
            let name = e.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                recs.insert(id, Rec { parent, name, dir: true, alloc: 0, logical: 0 });
                stack.push((e.path(), id));
            } else {
                let len = meta.len();
                // ponytail: a 4 KB cluster for every drive; exFAT cards have bigger ones, the sizes are a little short there
                let alloc = on_disk(&e.path(), &meta);
                recs.insert(id, Rec { parent, name, dir: false, alloc, logical: len });
                (files, bytes) = (files + 1, bytes + alloc);
                if files % 2000 == 0 {
                    let of = if bytes > 0 { (files as f64 * used as f64 / bytes as f64) as u64 } else { files };
                    progress(files, of.max(files + 1));
                }
            }
        }
    }
    progress(files, files);
    recs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slow_scan_reads_a_folder_with_the_sizes_of_its_files() {
        let d = std::env::temp_dir().join(format!("winrust-disk-walk-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a").join("b")).unwrap();
        std::fs::write(d.join("one.bin"), [0u8; 5000]).unwrap();
        std::fs::write(d.join("a").join("two.bin"), [0u8; 100]).unwrap();
        std::fs::write(d.join("a").join("b").join("three.bin"), [0u8; 4096]).unwrap();
        std::fs::write(d.join("empty.txt"), b"").unwrap();
        let mut seen = Vec::new();
        let recs = walk(&d, 1_000_000, &mut |f, of| seen.push((f, of)));
        std::fs::remove_dir_all(&d).unwrap();
        let t = build(recs);
        assert_eq!(t.tot[&ROOT], 8192 + 4096 + 4096, "5000 -> two clusters, 100 -> one, 4096 -> one, nothing -> nothing");
        assert_eq!(t.kids[&ROOT].len(), 2, "the folder and the file of some size; the empty file is no tile");
        assert_eq!(seen.last(), Some(&(4, 4)), "it ends with the whole count");
        assert!(t.recs.keys().all(|&id| id == ROOT || id >= 16));
    }

    #[test]
    fn a_compressed_file_is_what_the_file_system_holds_of_it_not_its_length() {
        let d = std::env::temp_dir().join(format!("winrust-disk-compressed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("zeros.bin");
        std::fs::write(&f, vec![0u8; 8 << 20]).unwrap();
        // `compact /c` needs no rights; a volume that cannot compress (ReFS, a Dev Drive, FAT) leaves the file as it was: nothing to check
        let compressed = std::process::Command::new("compact").arg("/c").arg(&f).output().is_ok_and(|o| o.status.success()) && std::fs::metadata(&f).is_ok_and(|m| m.file_attributes() & 0x800 != 0);
        let t = build(walk(&d, 0, &mut |_, _| {}));
        std::fs::remove_dir_all(&d).unwrap();
        // (zeros compress to no cluster at all, and a folder of no size has no total)
        let used = t.tot.get(&ROOT).copied().unwrap_or(0);
        if compressed {
            assert!(used < 1 << 20, "8 MB of zeros, compressed: {used} bytes on the disk");
        } else {
            assert_eq!(used, 8 << 20, "an ordinary file is its length");
        }
    }

    #[test]
    fn a_junction_is_a_link_and_is_not_followed_like_a_symlink() {
        let d = std::env::temp_dir().join(format!("winrust-disk-junction-{}", std::process::id()));
        let (real, other) = (d.join("real"), d.join("other"));
        std::fs::create_dir_all(&real).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(real.join("big.bin"), [0u8; 9000]).unwrap();
        std::fs::write(other.join("own.bin"), [0u8; 10]).unwrap();
        // a directory junction needs no rights: `mklink /J`
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(other.join("link")).arg(&real).output().is_ok_and(|o| o.status.success());
        assert!(made, "the junction could not be made");
        let t = build(walk(&other, 0, &mut |_, _| {}));
        let removed = std::fs::remove_dir(other.join("link")); // (only the link goes, never what it points at)
        let still = real.join("big.bin").exists();
        std::fs::remove_dir_all(&d).unwrap();
        assert!(removed.is_ok() && still);
        assert_eq!(t.tot[&ROOT], 4096, "only the folder's own file: nothing of what the junction points to is under it");
        assert!(t.recs.values().all(|r| r.name != "big.bin" && r.name != "link"), "the link is not on the map at all");
    }

    #[test]
    fn a_folder_that_is_not_there_is_an_empty_scan_not_a_failure() {
        let recs = walk(Path::new("Z:\\no\\such\\folder\\winrust"), 0, &mut |_, _| {});
        assert_eq!(recs.len(), 1);
    }
}
