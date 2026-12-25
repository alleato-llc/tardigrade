//! Reading what UPX printed for one file into an [`Outcome`].
//!
//! UPX has no machine-readable output, so this reads its text: the size
//! table (`4474088 ->   2621456   58.59%   macho/arm64   name`), the
//! `testing name [OK]` line, `--fileinfo`'s lines, and its errors
//! (`upx: name: CantPackException: why`). Anything not understood is kept
//! in the log, which the window shows in full, so a format change in a
//! future UPX costs a summary, never the information.

use std::path::Path;

/// How the run went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// UPX did what was asked.
    Done,
    /// UPX left the file as it was, for a reason that is not a failure:
    /// it cannot get smaller, is already packed, or is not packed.
    Unchanged(String),
    /// UPX failed; why, in its words or ours.
    Failed(String),
}

/// A row of UPX's size table.
#[derive(Clone, Debug, PartialEq)]
pub struct Sizes {
    /// The size unpacked, in bytes.
    pub unpacked: u64,
    /// The size packed, in bytes.
    pub packed: u64,
    /// Packed as a percentage of unpacked, as UPX printed it.
    pub ratio: f64,
    /// UPX's name for the format (`macho/arm64`, `win64/pe`).
    pub format: String,
}

/// What came of one run.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// How it went.
    pub status: Status,
    /// The sizes, when UPX printed them.
    pub sizes: Option<Sizes>,
    /// What UPX said about the file besides that: `--fileinfo`'s
    /// parameters, warnings.
    pub details: Vec<String>,
    /// UPX's exit status; none if it was stopped by a signal or never ran.
    pub code: Option<i32>,
    /// Everything it printed, stdout then stderr.
    pub log: String,
}

impl Outcome {
    /// A run that never got as far as UPX.
    pub fn failed(why: String) -> Outcome {
        Outcome {
            status: Status::Failed(why),
            sizes: None,
            details: Vec::new(),
            code: None,
            log: String::new(),
        }
    }

    /// Read UPX's output `log` for `file`, which exited with `code`.
    pub fn read(file: &Path, code: Option<i32>, log: &str) -> Outcome {
        let name = file.to_string_lossy();
        let mut sizes = None;
        let mut details = Vec::new();
        let mut error: Option<String> = None;
        for line in log.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || is_chrome(trimmed) {
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("upx: ") {
                let message = rest
                    .strip_prefix(&*name)
                    .and_then(|m| m.strip_prefix(": "))
                    .unwrap_or(rest);
                if message.starts_with("Warning") || message.starts_with("warning") {
                    details.push(message.to_string());
                } else if error.is_none() {
                    error = Some(message.to_string());
                } else {
                    details.push(message.to_string());
                }
                continue;
            }
            if let Some(row) = size_row(trimmed) {
                sizes.get_or_insert(row);
                continue;
            }
            if trimmed.starts_with("testing ") && trimmed.ends_with("[OK]") {
                continue;
            }
            details.push(trimmed.to_string());
        }
        let status = match (&error, code) {
            (Some(message), _) => classify(message),
            // 2 is UPX's "finished, with warnings"; the warnings are in
            // the details.
            (None, Some(0 | 2)) => Status::Done,
            (None, Some(n)) => Status::Failed(format!("UPX stopped with exit status {n}.")),
            (None, None) => Status::Failed("UPX was stopped by a signal.".into()),
        };
        Outcome {
            status,
            sizes,
            details,
            code,
            log: log.to_string(),
        }
    }

    /// Whether it went as asked.
    pub fn ok(&self) -> bool {
        self.status == Status::Done
    }
}

/// `log` without UPX's three-line banner and the blank lines around it,
/// for showing: the banner is the same on every run.
pub fn without_banner(log: &str) -> String {
    let lines: Vec<&str> = log
        .lines()
        .filter(|l| {
            let t = l.trim();
            !(t.starts_with("Ultimate Packer for eXecutables")
                || t.starts_with("Copyright (C)")
                || (t.starts_with("UPX ") && t.contains("Oberhumer")))
        })
        .collect();
    lines.join("\n").trim_matches('\n').to_string()
}

/// UPX's banner, its table header and its closing tally: the same for
/// every file, so not worth repeating.
fn is_chrome(line: &str) -> bool {
    line.starts_with("Ultimate Packer for eXecutables")
        || line.starts_with("Copyright (C)")
        || (line.starts_with("UPX ") && line.contains("Oberhumer"))
        || line.starts_with("File size")
        || line.starts_with("---")
        || ["Packed ", "Unpacked ", "Tested ", "Listed "]
            .iter()
            .any(|p| line.starts_with(p) && line.contains(" file"))
}

/// `4474088 ->   2621456   58.59%   macho/arm64   name` (or `<-` when
/// unpacking). The first number is always the unpacked size.
fn size_row(line: &str) -> Option<Sizes> {
    let mut words = line.split_whitespace();
    let unpacked = words.next()?.parse().ok()?;
    let arrow = words.next()?;
    if arrow != "->" && arrow != "<-" {
        return None;
    }
    let packed = words.next()?.parse().ok()?;
    let ratio = words.next()?.strip_suffix('%')?.parse().ok()?;
    let format = words.next()?.to_string();
    Some(Sizes {
        unpacked,
        packed,
        ratio,
        format,
    })
}

/// An error message as a status: some of UPX's "errors" only mean there
/// was nothing to do.
fn classify(message: &str) -> Status {
    let (kind, why) = match message.split_once(": ") {
        Some((kind, why)) => (kind, why),
        None => (message, ""),
    };
    match kind {
        "NotCompressibleException" => {
            Status::Unchanged("UPX could not make it any smaller.".into())
        }
        "AlreadyPackedException" | "AlreadyPackedByUPXException" => {
            Status::Unchanged("It is already packed by UPX.".into())
        }
        "NotPackedException" => Status::Unchanged("It is not packed by UPX.".into()),
        "UnknownExecutableFormatException" => {
            Status::Failed("UPX does not know this kind of file.".into())
        }
        k if k.ends_with("Exception") && !why.is_empty() => Status::Failed(why.to_string()),
        _ => Status::Failed(message.to_string()),
    }
}
