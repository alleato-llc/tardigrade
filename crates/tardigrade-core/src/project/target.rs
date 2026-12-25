//! Cross-compiling: one name for a platform, spelled the way each build
//! tool wants it.
//!
//! A friendly name (`linux-x64`) maps to a Rust triple, a Go `GOOS/GOARCH`
//! and a Zig triple. Anything else is passed to the tool as written, so
//! every target a tool knows stays reachable: a Rust triple, a Go
//! `os/arch`, a Zig triple. CMake cross-compiles through a toolchain file,
//! so its target is the path to one.
//!
//! Linux targets are musl, statically linked: one file that runs on any
//! distribution, which is also what packs best. Windows targets use the
//! GNU ABI, which needs no Visual Studio to link.

use std::path::{Path, PathBuf};

use super::Language;

/// A platform by friendly name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    /// The friendly name.
    pub name: &'static str,
    /// What it is.
    pub label: &'static str,
    /// The Rust target triple.
    pub rust: &'static str,
    /// Go's `GOOS/GOARCH`.
    pub go: &'static str,
    /// The Zig target triple.
    pub zig: &'static str,
}

/// The platforms with friendly names.
pub const PLATFORMS: [Platform; 6] = [
    Platform {
        name: "linux-x64",
        label: "Linux, x86-64 (static, musl)",
        rust: "x86_64-unknown-linux-musl",
        go: "linux/amd64",
        zig: "x86_64-linux-musl",
    },
    Platform {
        name: "linux-arm64",
        label: "Linux, ARM64 (static, musl)",
        rust: "aarch64-unknown-linux-musl",
        go: "linux/arm64",
        zig: "aarch64-linux-musl",
    },
    Platform {
        name: "windows-x64",
        label: "Windows, x86-64",
        rust: "x86_64-pc-windows-gnu",
        go: "windows/amd64",
        zig: "x86_64-windows-gnu",
    },
    Platform {
        name: "windows-arm64",
        label: "Windows, ARM64",
        rust: "aarch64-pc-windows-gnullvm",
        go: "windows/arm64",
        zig: "aarch64-windows-gnu",
    },
    Platform {
        name: "macos-x64",
        label: "macOS, Intel",
        rust: "x86_64-apple-darwin",
        go: "darwin/amd64",
        zig: "x86_64-macos",
    },
    Platform {
        name: "macos-arm64",
        label: "macOS, Apple silicon",
        rust: "aarch64-apple-darwin",
        go: "darwin/arm64",
        zig: "aarch64-macos",
    },
];

/// The platform with this friendly name.
pub fn platform(name: &str) -> Option<&'static Platform> {
    PLATFORMS.iter().find(|p| p.name == name)
}

/// How a build tool is told the target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// Rust: `--target TRIPLE`.
    Rust(String),
    /// Go: `GOOS` and `GOARCH` in the environment.
    Go {
        /// `GOOS`.
        os: String,
        /// `GOARCH`.
        arch: String,
    },
    /// Zig: `-Dtarget=TRIPLE`.
    Zig(String),
    /// CMake: `--toolchain FILE`.
    CMake(PathBuf),
}

/// `target` for `language`, or why it cannot be used. `root` is where a
/// relative toolchain file is looked for.
pub fn resolve(language: Language, target: &str, root: &Path) -> Result<Resolved, String> {
    let target = target.trim();
    if target.is_empty() {
        return Err("The target is empty.".into());
    }
    let friendly = platform(target);
    match language {
        Language::Rust => Ok(Resolved::Rust(
            friendly.map_or(target, |p| p.rust).to_string(),
        )),
        Language::Go => {
            let spelled = friendly.map_or(target, |p| p.go);
            let (os, arch) = spelled.split_once('/').ok_or_else(|| {
                format!("{target} is not a Go target: use a name like linux-x64, or GOOS/GOARCH like linux/amd64.")
            })?;
            Ok(Resolved::Go {
                os: os.into(),
                arch: arch.into(),
            })
        }
        Language::Zig => Ok(Resolved::Zig(
            friendly.map_or(target, |p| p.zig).to_string(),
        )),
        Language::CMake => {
            if friendly.is_some() {
                return Err(format!(
                    "CMake cross-compiles through a toolchain file, not a platform name: give the path to one as the target, not {target}."
                ));
            }
            let path = Path::new(target);
            let path = if path.is_absolute() {
                path.to_path_buf()
            } else {
                root.join(path)
            };
            if !path.is_file() {
                return Err(format!(
                    "{} is not a toolchain file: CMake cross-compiles through one.",
                    path.display()
                ));
            }
            Ok(Resolved::CMake(path))
        }
    }
}

/// This machine's Rust target triple, from `rustc -vV`, asked once per run.
pub fn rust_host() -> Result<String, String> {
    static HOST: std::sync::OnceLock<Result<String, String>> = std::sync::OnceLock::new();
    HOST.get_or_init(ask_rust_host).clone()
}

fn ask_rust_host() -> Result<String, String> {
    let out = std::process::Command::new("rustc")
        .arg("-vV")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("rustc did not start: {e}."))?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(|h| h.trim().to_string())
        .ok_or_else(|| "rustc -vV did not say which target this machine is.".into())
}
