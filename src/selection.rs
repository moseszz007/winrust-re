//! Default component selection for the installer window and `install all`.

pub(crate) const RUST_EXPLORER: &str = "rust-explorer";
/// The file manager alone, as an ordinary app next to the Windows taskbar (`install::tools::files_install`).
pub(crate) const EXPLORER_APP: &str = "rust-explorer-app";

/// The plugin a command-line name stands for: the disk map was called `wiztree` before it became `winrust-disk`, and scripts and
/// habits that still say `plugin-launcher update wiztree` keep working. The terminal's crate (and folder in plugins\) is `rust-term`
/// while its exe and plugin are `rs-term`: both names find it, and so do `winrust-terminal` and `terminal`, the names of the Warp-based
/// terminal the plugin installs now. Any other name is returned as it is.
pub(crate) fn canonical_name(n: &str) -> &str {
    if n.eq_ignore_ascii_case(winrust_common::disk::OLD_NAME) {
        winrust_common::disk::NAME
    } else if ["rust-term", winrust_common::terminal::DIR, "terminal"].iter().any(|a| n.eq_ignore_ascii_case(a)) {
        "rs-term"
    } else { n }
}

/// The programs that open in place of Windows' own (install/standin.rs): never chosen for the user, and never in the safe set.
pub(crate) const WINDOWS_TOOLS: [&str; 6] = ["rs-notepad", "rs-calc", "rs-regedit", "rs-events", "rs-devices", "rs-diskmgmt"];

pub(crate) fn selected_by_default(name: &str, installed: bool) -> bool {
    (name != RUST_EXPLORER && name != EXPLORER_APP && !WINDOWS_TOOLS.contains(&name)) || installed
}

/// Explicit names and `all` as table indices, in install order whatever the order of the arguments (topbar before rust-explorer); `Err` is the first unknown name.
pub(crate) fn install_order<'a, I: Iterator<Item = usize>>(names: &[&'a str], defaults: impl Fn() -> I, find: impl Fn(&str) -> Option<usize>) -> Result<Vec<usize>, &'a str> {
    let mut indices = Vec::new();
    for &name in names {
        if name == "all" {
            indices.extend(defaults());
        } else {
            indices.push(find(name).ok_or(name)?);
        }
    }
    indices.sort_unstable();
    indices.dedup();
    Ok(indices)
}

/// The "Express" choice of the window: the recommended components (not the Explorer replacement, never the extras), and
/// everything already installed stays (express never removes anything).
pub(crate) fn express_pick(name: &str, bulk: bool, installed: bool) -> bool {
    installed || (bulk && selected_by_default(name, false))
}

/// The modules whose install step (src/install/) takes nothing over from Windows: no part of the shell, no hot key, no default program,
/// no service. Each copies its files into Program Files and adds a Start menu shortcut; the two viewers also add themselves to "Open
/// with", which leaves the default the user's. PecoFence (the desktop fences app from the payload, a folder in Program Files and a
/// shortcut) is the same: it manages the desktop icons itself, nothing of Windows is replaced or disabled. The others: rust-search
/// disables the WSearch service and blocks SearchHost.exe, rtaskmgr-win32 is started in place of taskmgr.exe, topbar hides the
/// taskbar and takes the desktop's hot keys, rust-explorer becomes the shell and changes services, debloat disables services and
/// sets policies, purge removes apps for good.
pub(crate) fn replaces_nothing(name: &str) -> bool {
    matches!(name, "winrust-disk" | "photoview" | "videoview" | "rust-settings" | "rs-term" | "pecofence" | EXPLORER_APP)
}

/// The "Safe set" choice of the window: exactly the modules that replace nothing, and everything already installed stays (the choice
/// never removes anything).
pub(crate) fn safe_pick(name: &str, installed: bool) -> bool {
    installed || replaces_nothing(name)
}

/// What the window's button does with the switches: (to remove, to install). A switch says "I want this installed", so
/// only the difference is touched. `rows` is in install order; removal runs backwards (rust-explorer before topbar).
pub(crate) fn plan(rows: &[usize], installed: impl Fn(usize) -> bool, wanted: impl Fn(usize) -> bool) -> (Vec<usize>, Vec<usize>) {
    let remove = rows.iter().rev().copied().filter(|&i| installed(i) && !wanted(i)).collect();
    let install = rows.iter().copied().filter(|&i| !installed(i) && wanted(i)).collect();
    (remove, install)
}

/// A switch that drags another along: rust-explorer needs topbar (on pulls topbar on, topbar off pulls rust-explorer off).
pub(crate) fn linked(name: &str, on: bool) -> Option<(&'static str, bool)> {
    match (name, on) {
        (RUST_EXPLORER, true) => Some(("topbar", true)),
        ("topbar", false) => Some((RUST_EXPLORER, false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_order_expands_defaults_and_deduplicates_in_table_order() {
        let plugins = ["rust-search", "topbar", RUST_EXPLORER, "purge"];
        let defaults = || [0, 1].into_iter();
        let find = |name: &str| plugins.iter().position(|&plugin| plugin == name);
        assert_eq!(install_order(&[RUST_EXPLORER, "all", "topbar"], defaults, find), Ok(vec![0, 1, 2]));
        assert_eq!(install_order(&["purge", "unknown"], defaults, find), Err("unknown"));
    }

    #[test]
    fn plan_touches_only_the_difference() {
        // 0 installed+wanted, 1 installed+unwanted, 2 new+wanted, 3 new+unwanted, 4 installed+unwanted
        let inst = [true, true, false, false, true];
        let want = [true, false, true, false, false];
        let (rm, add) = plan(&[0, 1, 2, 3, 4], |i| inst[i], |i| want[i]);
        assert_eq!(rm, vec![4, 1]); // backwards
        assert_eq!(add, vec![2]);
    }

    #[test]
    fn the_old_name_of_the_disk_map_is_an_alias() {
        assert_eq!(canonical_name("wiztree"), "winrust-disk");
        assert_eq!(canonical_name("WizTree"), "winrust-disk");
        assert_eq!(canonical_name("winrust-disk"), "winrust-disk");
        assert_eq!(canonical_name("photoview"), "photoview");
    }

    #[test]
    fn the_terminal_answers_to_its_crate_name_too() {
        assert_eq!(canonical_name("rust-term"), "rs-term");
        assert_eq!(canonical_name("rs-term"), "rs-term");
        assert_eq!(canonical_name("winrust-terminal"), "rs-term");
        assert_eq!(canonical_name("Terminal"), "rs-term");
    }

    #[test]
    fn explorer_and_topbar_go_together() {
        assert_eq!(linked(RUST_EXPLORER, true), Some(("topbar", true)));
        assert_eq!(linked("topbar", false), Some((RUST_EXPLORER, false)));
        assert_eq!(linked("topbar", true), None);
    }

    #[test]
    fn fresh_install_does_not_replace_explorer_by_default() {
        assert!(!selected_by_default(RUST_EXPLORER, false));
        assert!(selected_by_default("topbar", false));
        assert!(selected_by_default("rust-search", false));
    }

    #[test]
    fn express_installs_the_safe_set_and_keeps_what_is_there() {
        assert!(express_pick("topbar", true, false));
        assert!(!express_pick(RUST_EXPLORER, true, false), "Explorer is replaced only on request");
        assert!(express_pick(RUST_EXPLORER, true, true), "an installed one is not removed");
        assert!(!express_pick(EXPLORER_APP, true, false), "the file manager alone is only ever its own choice");
        assert!(express_pick(EXPLORER_APP, true, true));
        assert!(!express_pick("purge", false, false) && !express_pick("debloat", false, false), "extras never by default");
        assert!(express_pick("debloat", false, true));
    }

    #[test]
    fn the_windows_tools_are_never_chosen_for_the_user_and_never_safe() {
        for t in WINDOWS_TOOLS {
            assert!(!selected_by_default(t, false) && !express_pick(t, true, false) && !replaces_nothing(t) && !safe_pick(t, false), "{t}");
            assert!(selected_by_default(t, true) && safe_pick(t, true), "{t}: an installed one stays");
        }
    }

    #[test]
    fn pecofence_comes_with_the_installer_by_default() {
        assert!(selected_by_default("pecofence", false));
        assert!(express_pick("pecofence", true, false));
        assert!(safe_pick("pecofence", false));
    }

    #[test]
    fn existing_rust_explorer_is_selected_for_gui_updates() {
        assert!(selected_by_default(RUST_EXPLORER, true));
    }
}
