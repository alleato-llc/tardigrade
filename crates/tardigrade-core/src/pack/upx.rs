//! Finding UPX, asking its version, and running a [`Job`].
//!
//! UPX is always run directly, with an argument vector, never through a
//! shell, and without the `UPX` environment variable (which UPX reads as
//! extra options): what the window shows as the command is exactly what
//! runs.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::pack::outcome::Outcome;
use crate::pack::plan::Job;

/// The program's file name on this platform.
pub const PROGRAM: &str = if cfg!(windows) { "upx.exe" } else { "upx" };

/// Folders searched after `PATH`. An app started from the macOS Finder or
/// a desktop launcher gets a minimal `PATH` that leaves out where package
/// managers put UPX.
pub const EXTRA_DIRS: &[&str] = &[
    "/opt/homebrew/bin",
    "/usr/local/bin",
    "/opt/local/bin",
    "/usr/bin",
    "/snap/bin",
];

/// A UPX that answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upx {
    /// The program.
    pub path: PathBuf,
    /// Its version, as it says it (`5.3.1`).
    pub version: String,
}

/// The UPX to use: `chosen` when the user named one, otherwise the first
/// `upx` on `PATH` or in [`EXTRA_DIRS`], answering `--version`.
pub fn find(chosen: Option<&Path>) -> Result<Upx, String> {
    let path = match chosen {
        Some(path) => {
            if !path.is_file() {
                return Err(format!("{} is not a file.", path.display()));
            }
            path.to_path_buf()
        }
        None => search(std::env::var_os("PATH").as_deref()).ok_or_else(|| {
            "UPX was not found. Install it (brew install upx, apt install upx-ucl, or from upx.github.io), or choose the program in Settings.".to_string()
        })?,
    };
    let version = version(&path)?;
    Ok(Upx { path, version })
}

/// The first `upx` file in `path_var`'s folders, then in [`EXTRA_DIRS`].
pub fn search(path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = path_var
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    dirs.extend(EXTRA_DIRS.iter().map(PathBuf::from));
    dirs.into_iter()
        .map(|d| d.join(PROGRAM))
        .find(|candidate| candidate.is_file())
}

/// What `program --version` says its version is.
pub fn version(program: &Path) -> Result<String, String> {
    let out = command(program)
        .arg("--version")
        .output()
        .map_err(|e| format!("{} does not run: {e}.", program.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    parse_version(&text).ok_or_else(|| {
        format!(
            "{} does not answer --version the way UPX does.",
            program.display()
        )
    })
}

/// The version from UPX's `--version` text, whose first line is
/// `upx 5.3.1` (and was `upx 3.96` before it).
pub fn parse_version(text: &str) -> Option<String> {
    let first = text.lines().next()?.trim();
    let version = first.strip_prefix("upx ")?.trim();
    (!version.is_empty() && version.starts_with(|c: char| c.is_ascii_digit()))
        .then(|| version.to_string())
}

/// Run `job` with `program` and read what it said. Blocks until UPX exits:
/// call it off the window's thread.
pub fn run(program: &Path, job: &Job) -> Outcome {
    match command(program).args(&job.args).output() {
        Ok(out) => {
            let mut log = String::from_utf8_lossy(&out.stdout).into_owned();
            let err = String::from_utf8_lossy(&out.stderr);
            if !err.trim().is_empty() {
                if !log.is_empty() && !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str(&err);
            }
            Outcome::read(&job.file, out.status.code(), &log)
        }
        Err(e) => Outcome::failed(format!("UPX did not start: {e}.")),
    }
}

/// `program`, with nothing on stdin and no `UPX` variable.
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).env_remove("UPX");
    command
}
