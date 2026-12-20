//! Only the file-system part of Explorer's commands belongs to the file manager that replaces it (after upstream #380).
use std::path::Path;

/// What an Explorer command line asks for, as far as a file manager can do it.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Default,
    Directory(String),
    Select(String),
}

impl Target {
    /// An existing folder (the path may be quoted or relative).
    #[must_use]
    pub fn directory(path: &str) -> Option<Self> {
        let path = path.trim().trim_matches('"');
        let path = std::path::absolute(path).ok()?;
        path.is_dir().then(|| Self::Directory(path.to_string_lossy().into_owned()))
    }

    /// The arguments of an `explorer.exe` command line: nothing, a folder, `/e,folder`, `/n,folder` or `/select,file`. A shell address
    /// (`shell:...`, `::{GUID}`, `ms-settings:`) or a folder that is not there is not a file manager's: None.
    #[must_use]
    pub fn explorer_args(args: &str) -> Option<Self> {
        let args = args.trim();
        if args.is_empty() {
            return Some(Self::Default);
        }
        if let Some((verb, target)) = args.split_once(',') {
            if verb.eq_ignore_ascii_case("/select") {
                let path = std::path::absolute(target.trim().trim_matches('"')).ok()?;
                return path.is_file().then(|| Self::Select(path.to_string_lossy().into_owned()));
            }
            if verb.eq_ignore_ascii_case("/e") || verb.eq_ignore_ascii_case("/n") {
                return Self::directory(target);
            }
        }
        Self::directory(args)
    }

    /// The command line of the file manager for it.
    #[must_use]
    pub fn args(&self) -> Vec<String> {
        match self {
            Self::Default => Vec::new(),
            Self::Directory(path) => vec![path.clone()],
            Self::Select(path) => vec!["--select".into(), path.clone()],
        }
    }

    /// Starts `exe` for it with the desktop user's normal token (as [`crate::reveal`] does); false when nothing was started.
    /// RustyFiles takes a folder (no `/select`: it shows a file's own folder instead).
    pub fn launch(&self, exe: &Path) -> bool {
        let args = if crate::is_rustyfiles(exe) {
            match self {
                Self::Select(p) => Path::new(p).parent().map(|d| vec![d.to_string_lossy().into_owned()]).unwrap_or_default(),
                other => other.args(),
            }
        } else {
            self.args()
        };
        if crate::proc::spawn_as_user(exe, &args).is_ok() {
            return true;
        }
        let quoted: String = args.iter().map(|a| format!(" \"{a}\"")).collect();
        !args.iter().any(|a| a.contains('"')) && crate::launch::start_as_session_user(&format!("\"{}\"{quoted}", exe.display()))
    }
}

/// `exe` names Windows' own Explorer: the bare name, or `explorer.exe` in the Windows folder.
#[must_use]
pub fn windows_explorer(exe: &str) -> bool {
    exe.eq_ignore_ascii_case("explorer")
        || exe.eq_ignore_ascii_case("explorer.exe")
        || std::env::var("windir").is_ok_and(|dir| exe.eq_ignore_ascii_case(&format!(r"{dir}\explorer.exe")))
}

#[cfg(test)]
mod tests {
    use super::Target;

    #[test]
    fn a_real_file_and_folder_are_the_file_managers_but_shell_addresses_stay_in_windows() {
        let dir = std::env::current_dir().unwrap();
        let file = dir.join("Cargo.toml");
        assert_eq!(Target::explorer_args(&format!("/select,\"{}\"", file.display())), Some(Target::Select(file.to_string_lossy().into())));
        assert_eq!(Target::explorer_args(&format!("/e,\"{}\"", dir.display())), Some(Target::Directory(dir.to_string_lossy().into())));
        assert_eq!(Target::explorer_args(""), Some(Target::Default));
        for address in ["shell:MyComputerFolder", "shell:ControlPanelFolder", "ms-settings:", "/factory,{1234} -Embedding", r"C:\no\such\folder"] {
            assert_eq!(Target::explorer_args(address), None, "{address}");
        }
        assert_eq!(Target::Select("C:\\a b\\c.txt".into()).args(), ["--select", "C:\\a b\\c.txt"]);
    }
}
