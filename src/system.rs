//! Where vWatch lives on disk and how it plugs into Windows.
//!
//! vWatch is one folder: the executables, `data\` with the database and `skill\vwatch\`
//! with the Skill for agents. `VWATCH_HOME` moves the data folder elsewhere.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// OS Display messages follow the Windows language. Keep diagnostics in English
/// while retaining the numeric code needed to investigate platform failures.
pub(crate) fn io_message(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(code) => format!("{} (OS error {code})", error.kind()),
        None => error.kind().to_string(),
    }
}

/// The Skill for agents, embedded so the exe always carries the matching version.
const SKILL_FILES: &[(&str, &str)] = &[
    ("SKILL.md", include_str!("../skill/vwatch/SKILL.md")),
    (
        "references/cli.md",
        include_str!("../skill/vwatch/references/cli.md"),
    ),
    (
        "references/card-guide.md",
        include_str!("../skill/vwatch/references/card-guide.md"),
    ),
    (
        "references/portfolio-guide.md",
        include_str!("../skill/vwatch/references/portfolio-guide.md"),
    ),
    (
        "references/idea-guide.md",
        include_str!("../skill/vwatch/references/idea-guide.md"),
    ),
    (
        "references/practice-review.md",
        include_str!("../skill/vwatch/references/practice-review.md"),
    ),
];

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("vWatch.exe"))
}

pub fn app_dir() -> PathBuf {
    exe_path()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn gui_exe_path() -> PathBuf {
    app_dir().join(format!("vWatch-UI{}", std::env::consts::EXE_SUFFIX))
}

/// Resolve the data folder without creating it (help and usage must be read-only).
pub fn data_path() -> PathBuf {
    std::env::var_os("VWATCH_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| app_dir().join("data"))
}

pub fn data_dir() -> PathBuf {
    let dir = data_path();
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn db_path(data_dir: &Path) -> PathBuf {
    data_dir.join("vwatch.db")
}

pub fn skill_dir() -> PathBuf {
    app_dir().join("skill").join("vwatch")
}

/// Write the embedded Skill next to the exe, touching only files whose content differs.
pub fn export_skill() -> std::io::Result<PathBuf> {
    let dir = skill_dir();
    export_skill_to(&dir)?;
    Ok(dir)
}

fn export_skill_to(dir: &Path) -> std::io::Result<()> {
    for (rel, content) in SKILL_FILES {
        let path = dir.join(rel);
        if std::fs::read_to_string(&path).is_ok_and(|current| current == *content) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)?;
    }
    Ok(())
}

/// What the settings panel shows.
pub fn settings() -> Value {
    let skill = skill_dir();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "exe": exe_path().to_string_lossy(),
        "app_dir": app_dir().to_string_lossy(),
        "data_dir": data_dir().to_string_lossy(),
        "skill_dir": skill.to_string_lossy(),
        "vbot_install": format!("vbot skill install \"{}\" --scope own", skill.to_string_lossy()),
        "autostart": autostart_enabled(),
        "agent_access": agent_access_enabled(),
    })
}

#[cfg(windows)]
mod win {
    use std::path::Path;

    use winreg::enums::{RegType, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::{RegKey, RegValue};

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE: &str = "vWatch";

    pub fn autostart_enabled() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
            .is_ok()
    }

    pub fn set_autostart(on: bool, exe: &Path) -> std::io::Result<()> {
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
        if on {
            key.set_value(RUN_VALUE, &format!("\"{}\"", exe.display()))
        } else {
            match key.delete_value(RUN_VALUE) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        }
    }

    fn norm(p: &str) -> String {
        p.trim().trim_end_matches(['\\', '/']).to_lowercase()
    }

    fn user_path() -> std::io::Result<(RegKey, String)> {
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)?;
        let path = key.get_value::<String, _>("Path").unwrap_or_default();
        Ok((key, path))
    }

    pub fn path_contains(dir: &Path) -> bool {
        let want = norm(&dir.to_string_lossy());
        user_path().is_ok_and(|(_, path)| path.split(';').any(|p| norm(p) == want))
    }

    pub fn set_path_entry(on: bool, dir: &Path) -> std::io::Result<()> {
        let (key, path) = user_path()?;
        let dir = dir.to_string_lossy().into_owned();
        let want = norm(&dir);
        let mut parts: Vec<&str> = path
            .split(';')
            .filter(|p| !p.trim().is_empty() && norm(p) != want)
            .collect();
        if on {
            parts.push(&dir);
        }
        let joined = parts.join(";");
        let bytes: Vec<u8> = joined
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        // REG_EXPAND_SZ keeps entries such as %USERPROFILE%\bin working.
        key.set_raw_value(
            "Path",
            &RegValue {
                vtype: RegType::REG_EXPAND_SZ,
                bytes,
            },
        )?;
        broadcast_environment_change();
        Ok(())
    }

    fn broadcast_environment_change() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
        };
        let name: Vec<u16> = "Environment".encode_utf16().chain([0]).collect();
        let mut result = 0usize;
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                name.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                3000,
                &mut result,
            );
        }
    }
}

pub fn autostart_enabled() -> bool {
    #[cfg(windows)]
    return win::autostart_enabled();
    #[cfg(not(windows))]
    false
}

/// Open vWatch when the owner signs in to Windows.
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    return win::set_autostart(on, &gui_exe_path());
    #[cfg(not(windows))]
    {
        let _ = on;
        Err(std::io::Error::other(
            "autostart is only available on Windows",
        ))
    }
}

/// Whether `vwatch` is on the owner's PATH, so agents can call it by name.
pub fn agent_access_enabled() -> bool {
    #[cfg(windows)]
    return win::path_contains(&app_dir());
    #[cfg(not(windows))]
    false
}

pub fn set_agent_access(on: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    return win::set_path_entry(on, &app_dir());
    #[cfg(not(windows))]
    {
        let _ = on;
        Err(std::io::Error::other(
            "PATH changes are only available on Windows",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_skill_export_is_exact_idempotent_and_separate_from_data_home() {
        let scratch = tempfile::tempdir().unwrap();
        let exported = scratch.path().join("program/skill/vwatch");
        // Every file of the source Skill is embedded; a new reference cannot be left out.
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("skill/vwatch");
        let mut on_disk = vec!["SKILL.md".to_owned()];
        for entry in std::fs::read_dir(source.join("references")).unwrap() {
            on_disk.push(format!(
                "references/{}",
                entry.unwrap().file_name().to_string_lossy()
            ));
        }
        let mut embedded: Vec<String> = SKILL_FILES
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect();
        on_disk.sort();
        embedded.sort();
        assert_eq!(embedded, on_disk);
        export_skill_to(&exported).unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        for (relative, content) in SKILL_FILES {
            let path = exported.join(relative);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), *content);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let custom = exported.join("owner-notes.txt");
        std::fs::write(&custom, "Keep private installation notes").unwrap();
        export_skill_to(&exported).unwrap();
        for (relative, _) in SKILL_FILES {
            assert_eq!(
                std::fs::metadata(exported.join(relative))
                    .unwrap()
                    .modified()
                    .unwrap(),
                old
            );
        }
        std::fs::write(exported.join("references/cli.md"), "stale export").unwrap();
        export_skill_to(&exported).unwrap();
        assert_eq!(
            std::fs::read_to_string(exported.join("references/cli.md")).unwrap(),
            SKILL_FILES[1].1
        );
        assert_eq!(
            std::fs::read_to_string(custom).unwrap(),
            "Keep private installation notes"
        );

        // No export or OS integration is performed against the real executable.
        // The override selects data only; resolving it must not create folders.
        let original = std::env::var_os("VWATCH_HOME");
        struct RestoreHome(Option<std::ffi::OsString>);
        impl Drop for RestoreHome {
            fn drop(&mut self) {
                if let Some(value) = &self.0 {
                    std::env::set_var("VWATCH_HOME", value);
                } else {
                    std::env::remove_var("VWATCH_HOME");
                }
            }
        }
        let _restore = RestoreHome(original);
        let data = scratch.path().join("data-only");
        let installed_skill = skill_dir();
        std::env::set_var("VWATCH_HOME", &data);
        assert_eq!(data_path(), data);
        assert!(!data.exists());
        assert_eq!(skill_dir(), installed_skill);
        assert_eq!(skill_dir(), app_dir().join("skill/vwatch"));
        assert_eq!(data_dir(), data);
        assert!(data.is_dir());
        assert!(!data.join("skill").exists());
    }
}
