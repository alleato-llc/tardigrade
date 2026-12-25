//! The one setting that outlives a run: which UPX to use, when the user
//! chose one rather than letting tardigrade find it.
//!
//! The file is lines of `name = value`; `#` starts a comment. Unknown names
//! are an error rather than ignored, so a typo does not silently leave a
//! setting at its default. The window passes the path (usually
//! [`default_path`]), as rime's theme persistence does.

use std::path::{Path, PathBuf};

/// The variable that names the settings file, for tests and for people who
/// keep it elsewhere.
pub const SETTINGS_ENV: &str = "TARDIGRADE_SETTINGS";

/// Every setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// The UPX program; none to search for it.
    pub upx: Option<PathBuf>,
}

/// Where the settings live: `TARDIGRADE_SETTINGS`, else
/// `$XDG_CONFIG_HOME/tardigrade/settings`, else
/// `~/.config/tardigrade/settings`.
pub fn default_path() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(SETTINGS_ENV) {
        return Some(PathBuf::from(path));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("tardigrade").join("settings"))
}

/// The settings in `path`; the defaults when there is no file.
pub fn load(path: &Path) -> Result<Settings, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let mut settings = Settings::default();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = |why: String| format!("{} line {}: {why}", path.display(), n + 1);
        let (name, value) = line
            .split_once('=')
            .ok_or_else(|| bad(format!("{line:?} is not name = value")))?;
        match name.trim() {
            "upx" => {
                let value = value.trim();
                settings.upx = (!value.is_empty()).then(|| PathBuf::from(value));
            }
            other => return Err(bad(format!("{other:?} is not a setting"))),
        }
    }
    Ok(settings)
}

/// Write `settings` to `path`, creating its folder.
pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let upx = settings
        .upx
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let text = format!(
        "# tardigrade settings\n# upx: the UPX program to run; empty to find it on PATH\nupx = {upx}\n"
    );
    std::fs::write(path, text).map_err(fail)
}
