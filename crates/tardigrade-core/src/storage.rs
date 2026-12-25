//! What [`crate::pack::plan`] needs to know about the filesystem, behind a
//! trait so the plan runs against [`Memory`] in tests, and the one way
//! tardigrade writes a file of the user's ([`write_atomic`]). tardigrade
//! never writes, moves or deletes an executable: UPX and the build tools
//! do.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Questions about paths.
pub trait Probe {
    /// Whether `path` exists.
    fn exists(&self, path: &Path) -> bool;
    /// Whether `path` is a folder.
    fn is_dir(&self, path: &Path) -> bool;
    /// Whether `a` and `b` are the same file (so writing one replaces the
    /// other). False when either does not exist.
    fn same_file(&self, a: &Path, b: &Path) -> bool;
    /// Up to the first `n` bytes of `path`; none if it cannot be read.
    fn head(&self, path: &Path, n: usize) -> Option<Vec<u8>>;
}

/// The real filesystem.
#[derive(Clone, Copy, Debug, Default)]
pub struct Disk;

impl Probe for Disk {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn same_file(&self, a: &Path, b: &Path) -> bool {
        // Canonical paths resolve symlinks and `..`, so two spellings of one
        // file compare equal.
        match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
    }

    fn head(&self, path: &Path, n: usize) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut buf = Vec::with_capacity(n);
        std::fs::File::open(path)
            .ok()?
            .take(n as u64)
            .read_to_end(&mut buf)
            .ok()?;
        Some(buf)
    }
}

/// A made-up filesystem: a set of files and a set of folders, compared by
/// their spelling.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    /// Paths that are files.
    pub files: BTreeSet<PathBuf>,
    /// Paths that are folders.
    pub dirs: BTreeSet<PathBuf>,
    /// What files begin with, where it matters; others read as empty.
    pub heads: std::collections::BTreeMap<PathBuf, Vec<u8>>,
}

impl Memory {
    /// A filesystem holding `files` and `dirs`.
    pub fn new<F: AsRef<Path>, D: AsRef<Path>>(files: &[F], dirs: &[D]) -> Memory {
        Memory {
            files: files.iter().map(|p| p.as_ref().to_path_buf()).collect(),
            dirs: dirs.iter().map(|p| p.as_ref().to_path_buf()).collect(),
            heads: Default::default(),
        }
    }
}

impl Probe for Memory {
    fn exists(&self, path: &Path) -> bool {
        self.files.contains(path) || self.dirs.contains(path)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.dirs.contains(path)
    }

    fn same_file(&self, a: &Path, b: &Path) -> bool {
        a == b && self.exists(a)
    }

    fn head(&self, path: &Path, n: usize) -> Option<Vec<u8>> {
        if !self.files.contains(path) {
            return None;
        }
        let mut head = self.heads.get(path).cloned().unwrap_or_default();
        head.truncate(n);
        Some(head)
    }
}

/// Replace `path` with `bytes` all at once: written beside it, then renamed
/// over it, so an interrupted write leaves the old file, never half of the
/// new one. The file keeps its permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(".{name}.tardigrade-{}", std::process::id()));
    let result = (|| {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&temp, meta.permissions())?;
        }
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}
