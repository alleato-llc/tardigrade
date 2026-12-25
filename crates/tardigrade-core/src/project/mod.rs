//! Projects: finding what language a folder is written in, building it
//! with the flags that make a small binary ([`build`]), and, where the
//! language keeps those flags in the project, writing them in and taking
//! them back out ([`rust`]).
//!
//! To add a language: a [`Language`] variant with its manifest, a module
//! for its flags, and arms in [`build::plan`] and [`build::run`]. A
//! language whose flags live only on the command line (Go, Zig, CMake) has
//! no install: say why in [`Language::no_install`], and list its flags in
//! [`Language::flags`].

pub mod build;
pub mod cmake;
pub mod compare;
pub mod go;
pub mod presets;
pub mod rust;
pub mod target;
pub mod zig;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::storage;

/// A language tardigrade can build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    /// Cargo.
    Rust,
    /// The go command.
    Go,
    /// zig build.
    Zig,
    /// CMake, for C and C++.
    CMake,
}

impl Language {
    /// Every language, in the order a folder is checked for them.
    /// CMake comes last: a Rust, Go or Zig project may hold a
    /// `CMakeLists.txt` for something it vendors.
    pub const ALL: [Language; 4] = [Language::Rust, Language::Go, Language::Zig, Language::CMake];

    /// Its name.
    pub fn label(self) -> &'static str {
        match self {
            Language::Rust => "Rust",
            Language::Go => "Go",
            Language::Zig => "Zig",
            Language::CMake => "CMake",
        }
    }

    /// The file that marks a project.
    pub fn manifest(self) -> &'static str {
        match self {
            Language::Rust => "Cargo.toml",
            Language::Go => "go.mod",
            Language::Zig => "build.zig",
            Language::CMake => "CMakeLists.txt",
        }
    }

    /// Whether size flags can be written into the project, rather than
    /// only passed to a build.
    pub fn installs(self) -> bool {
        matches!(self, Language::Rust | Language::CMake)
    }

    /// The file `install` writes, relative to the project root: Rust's
    /// manifest, CMake's presets.
    pub fn settings_file(self) -> Option<&'static str> {
        match self {
            Language::Rust => Some("Cargo.toml"),
            Language::CMake => Some(presets::FILE),
            _ => None,
        }
    }

    /// Why a language's size flags are not written into its project.
    pub fn no_install(self) -> Option<&'static str> {
        match self {
            Language::Rust => None,
            Language::Go => Some("Go keeps no build flags in go.mod"),
            Language::Zig => {
                Some("build.zig is a program, not settings, and tardigrade does not edit programs")
            }
            Language::CMake => None,
        }
    }

    /// The flags a build passes, with what each does, for a language that
    /// does not install them. (Rust's are [`rust::KNOBS`].)
    pub fn flags(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Language::Rust => &[],
            Language::Go => &go::FLAGS,
            Language::Zig => &zig::FLAGS,
            Language::CMake => &cmake::FLAGS,
        }
    }
}

/// A project found on disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    /// Its language.
    pub language: Language,
    /// The folder builds run in: the workspace root for Rust, the module
    /// root for Go.
    pub root: PathBuf,
    /// The manifest flags are written to (`root/Cargo.toml`, `root/go.mod`).
    pub manifest: PathBuf,
    /// Its name: the package or workspace folder for Rust, the last part
    /// of the module path for Go.
    pub name: String,
}

/// The project `dir` is in: the nearest folder at or above it holding a
/// manifest, checked in [`Language::ALL`] order. For Rust the workspace
/// root is asked of Cargo, since a member's `[profile]` is ignored.
pub fn detect(dir: &Path) -> Result<Project, String> {
    // Absolute, so the project has a name even when opened as `.`.
    let dir = &dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let start = if dir.is_file() {
        dir.parent().unwrap_or(dir)
    } else {
        dir
    };
    for folder in start.ancestors() {
        for language in Language::ALL {
            let manifest = folder.join(language.manifest());
            if manifest.is_file() {
                return match language {
                    Language::Rust => Ok(rust_project(folder, &manifest)),
                    Language::Go => go_project(folder, &manifest),
                    Language::Zig => Ok(named(language, folder, &manifest, || {
                        std::fs::read_to_string(folder.join("build.zig.zon"))
                            .ok()
                            .and_then(|z| zig::name(&z))
                    })),
                    Language::CMake => Ok(named(language, folder, &manifest, || {
                        std::fs::read_to_string(&manifest)
                            .ok()
                            .and_then(|l| cmake::name(&l))
                    })),
                };
            }
        }
    }
    Err(format!(
        "{} is not in a project tardigrade knows: no Cargo.toml, go.mod, build.zig or CMakeLists.txt in it or above it.",
        dir.display()
    ))
}

fn rust_project(folder: &Path, manifest: &Path) -> Project {
    let root_manifest =
        workspace_manifest(folder, manifest).unwrap_or_else(|| manifest.to_path_buf());
    let root = root_manifest.parent().unwrap_or(folder).to_path_buf();
    let text = std::fs::read_to_string(&root_manifest).unwrap_or_default();
    let name = text
        .parse::<toml_edit::DocumentMut>()
        .ok()
        .and_then(|d| d.get("package")?.get("name")?.as_str().map(String::from))
        .unwrap_or_else(|| folder_name(&root));
    Project {
        language: Language::Rust,
        root,
        manifest: root_manifest,
        name,
    }
}

/// The workspace's root manifest, when `manifest`'s package is one of its
/// members; none if it is not, or Cargo cannot say. Asking Cargo where the
/// workspace is is not enough: it names an enclosing workspace even for a
/// package that is not a member (one in another project's folder), and
/// writing there would change the wrong project.
fn workspace_manifest(folder: &Path, manifest: &Path) -> Option<PathBuf> {
    let out = Command::new("cargo")
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(folder)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let root = PathBuf::from(meta["workspace_root"].as_str()?).join("Cargo.toml");
    let ours = manifest.canonicalize().ok()?;
    let same = |p: &Path| p.canonicalize().ok().as_ref() == Some(&ours);
    let member = meta["packages"].as_array()?.iter().any(|p| {
        p["manifest_path"]
            .as_str()
            .is_some_and(|m| same(Path::new(m)))
    });
    (same(&root) || member).then_some(root)
}

fn go_project(folder: &Path, manifest: &Path) -> Result<Project, String> {
    let text =
        std::fs::read_to_string(manifest).map_err(|e| format!("{}: {e}", manifest.display()))?;
    let module = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("module "))
        .map(|m| m.trim().trim_matches('"').to_string());
    let name = module
        .as_deref()
        .and_then(|m| m.rsplit('/').next())
        .map(String::from)
        .unwrap_or_else(|| folder_name(folder));
    Ok(Project {
        language: Language::Go,
        root: folder.to_path_buf(),
        manifest: manifest.to_path_buf(),
        name,
    })
}

/// A project whose root is the folder its manifest is in.
fn named(
    language: Language,
    folder: &Path,
    manifest: &Path,
    name: impl FnOnce() -> Option<String>,
) -> Project {
    Project {
        language,
        root: folder.to_path_buf(),
        manifest: manifest.to_path_buf(),
        name: name().unwrap_or_else(|| folder_name(folder)),
    }
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| folder.display().to_string())
}

/// A project and what its manifest says about size flags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The project.
    pub project: Project,
    /// For a language that installs flags: each knob's state, in the
    /// language's knob order.
    pub flags: Option<Vec<rust::KnobState>>,
    /// For Rust: the `[profile.release]` table as written, if any.
    pub release: Option<String>,
    /// For CMake: whether `CMakePresets.json` holds tardigrade's preset.
    pub preset: Option<bool>,
    /// The manifest's text, for previews.
    pub manifest_text: String,
}

/// Find the project `dir` is in, and read its flags.
pub fn snapshot(dir: &Path) -> Result<Snapshot, String> {
    let project = detect(dir)?;
    read(project)
}

/// Read `project`'s flags again.
pub fn read(project: Project) -> Result<Snapshot, String> {
    let text = std::fs::read_to_string(&project.manifest)
        .map_err(|e| format!("{}: {e}", project.manifest.display()))?;
    let (flags, release) = match project.language {
        Language::Rust => (Some(rust::status(&text)?), rust::release_text(&text)),
        _ => (None, None),
    };
    let preset = match project.language {
        Language::CMake => Some(presets::installed(
            read_optional(&project.root.join(presets::FILE))?.as_deref(),
        )?),
        _ => None,
    };
    Ok(Snapshot {
        project,
        flags,
        release,
        preset,
        manifest_text: text,
    })
}

/// What writing flags did, or would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The manifest before.
    pub before: String,
    /// The manifest after.
    pub after: String,
}

impl Change {
    /// Whether anything changes.
    pub fn changed(&self) -> bool {
        self.before != self.after
    }

    /// The lines that differ, `-` before and `+` after, in manifest order.
    /// Edits only replace, add or remove whole lines, so a line-by-line
    /// comparison around the common start and end is the whole story.
    pub fn diff(&self) -> Vec<String> {
        let a: Vec<&str> = self.before.lines().collect();
        let b: Vec<&str> = self.after.lines().collect();
        let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let tail = a[head..]
            .iter()
            .rev()
            .zip(b[head..].iter().rev())
            .take_while(|(x, y)| x == y)
            .count();
        let mut out: Vec<String> = a[head..a.len() - tail]
            .iter()
            .map(|l| format!("- {l}").trim_end().to_string())
            .collect();
        out.extend(
            b[head..b.len() - tail]
                .iter()
                .map(|l| format!("+ {l}").trim_end().to_string()),
        );
        out
    }
}

/// Write the size settings into `project` (unless `dry_run`): for Rust,
/// `tuning` into `Cargo.toml`; for CMake, the preset into
/// `CMakePresets.json` (made if there is none). Only for a language that
/// [installs](Language::installs).
pub fn install(project: &Project, tuning: &rust::Tuning, dry_run: bool) -> Result<Change, String> {
    match project.language {
        Language::Rust => {
            if tuning.chosen().next().is_none() {
                return Err("Choose at least one setting to install.".into());
            }
            edit(&project.manifest, dry_run, |text| {
                let text = text.ok_or("Cargo.toml is missing")?;
                rust::install(text, tuning).map(Some)
            })
        }
        Language::CMake => edit(&project.root.join(presets::FILE), dry_run, |text| {
            presets::install(text).map(Some)
        }),
        language => Err(not_installable(language)),
    }
}

/// Take tardigrade's settings back out of `project` (unless `dry_run`).
pub fn remove(project: &Project, dry_run: bool) -> Result<Change, String> {
    match project.language {
        Language::Rust => edit(&project.manifest, dry_run, |text| {
            let text = text.ok_or("Cargo.toml is missing")?;
            rust::remove(text).map(Some)
        }),
        Language::CMake => edit(&project.root.join(presets::FILE), dry_run, presets::remove),
        language => Err(not_installable(language)),
    }
}

fn not_installable(language: Language) -> String {
    format!(
        "{}: tardigrade build passes the flags on the command line instead.",
        language
            .no_install()
            .unwrap_or("This project keeps no build flags")
    )
}

/// A file's text; none if it does not exist.
fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Edit the file at `path` (unless `dry_run`): `change` gets its text (none
/// if there is no file) and returns the new text (none to delete it). A
/// missing file reads, and a deleted one shows, as empty in the `Change`.
fn edit(
    path: &Path,
    dry_run: bool,
    change: impl Fn(Option<&str>) -> Result<Option<String>, String>,
) -> Result<Change, String> {
    let before = read_optional(path)?;
    let after = change(before.as_deref())?;
    if !dry_run && after != before {
        match &after {
            Some(text) => storage::write_atomic(path, text.as_bytes()),
            None => std::fs::remove_file(path),
        }
        .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(Change {
        before: before.unwrap_or_default(),
        after: after.unwrap_or_default(),
    })
}
