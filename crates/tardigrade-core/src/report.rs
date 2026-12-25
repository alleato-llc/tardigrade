//! The sentences the window shows about a run. Kept here, beside the
//! engine, so the words and the rules that produce them change together.

use crate::pack::options::Mode;
use crate::pack::outcome::{Outcome, Status};

/// One line about one file's outcome.
pub fn summary(mode: Mode, outcome: &Outcome) -> String {
    match &outcome.status {
        Status::Unchanged(why) | Status::Failed(why) => why.clone(),
        Status::Done => match (mode, &outcome.sizes) {
            (Mode::Compress, Some(s)) => format!(
                "Packed: {} to {} bytes ({:.1}% of the original, {} smaller).",
                grouped(s.unpacked),
                grouped(s.packed),
                s.ratio,
                size(s.unpacked.saturating_sub(s.packed))
            ),
            (Mode::Decompress, Some(s)) => format!(
                "Unpacked: {} to {} bytes.",
                grouped(s.packed),
                grouped(s.unpacked)
            ),
            (Mode::List, Some(s)) => format!(
                "Packed by UPX: {} bytes, {:.1}% of its unpacked {} bytes.",
                grouped(s.packed),
                s.ratio,
                grouped(s.unpacked)
            ),
            (Mode::Compress, None) => "Packed.".into(),
            (Mode::Decompress, None) => "Unpacked.".into(),
            (Mode::Test, _) => "Tested: it unpacks correctly.".into(),
            (Mode::List, None) => "Listed.".into(),
            (Mode::Info, _) => "Packed by UPX; its parameters are below.".into(),
        },
    }
}

/// Advice for an outcome UPX's words alone do not resolve, if there is
/// any. Never a different reading of what happened: that is [`summary`].
pub fn hint(outcome: &Outcome) -> Option<&'static str> {
    let why = match &outcome.status {
        Status::Failed(why) => why.as_str(),
        _ => return None,
    };
    if why.contains("--force-macos") {
        Some("UPX does not pack macOS programs unless asked. Turn on \u{201c}macOS: pack macOS programs\u{201d} (--force-macos) to try, and run the result before relying on it: packing removes the code signature, and on Apple silicon a packed program can be killed at launch.")
    } else if why.contains("File exists") {
        Some("Turn on \u{201c}Replace an output file that already exists\u{201d} (--force-overwrite) to replace it.")
    } else if why.contains("overlay") {
        Some("The file has data appended after the program. Choose what happens to it under Overlay.")
    } else {
        None
    }
}

/// One line about a finished run of several files.
pub fn tally(mode: Mode, outcomes: &[&Outcome], stopped: bool) -> String {
    let done = outcomes.iter().filter(|o| o.ok()).count();
    let unchanged = outcomes
        .iter()
        .filter(|o| matches!(o.status, Status::Unchanged(_)))
        .count();
    let failed = outcomes.len() - done - unchanged;
    let verb = match mode {
        Mode::Compress => "packed",
        Mode::Decompress => "unpacked",
        Mode::Test => "passed",
        Mode::List => "listed",
        Mode::Info => "read",
    };
    let mut parts = vec![format!("{done} {verb}")];
    if unchanged > 0 {
        parts.push(format!("{unchanged} unchanged"));
    }
    if failed > 0 {
        parts.push(format!("{failed} failed"));
    }
    let mut line = format!(
        "{} {}: {}.",
        if stopped { "Stopped after" } else { "Finished" },
        files(outcomes.len()),
        parts.join(", ")
    );
    if mode == Mode::Compress {
        let saved: u64 = outcomes
            .iter()
            .filter(|o| o.ok())
            .filter_map(|o| o.sizes.as_ref())
            .map(|s| s.unpacked.saturating_sub(s.packed))
            .sum();
        if saved > 0 {
            line.push_str(&format!(" {} smaller in all.", size(saved)));
        }
    }
    line
}

/// `1 file`, `3 files`.
pub fn files(n: usize) -> String {
    format!("{n} {}", if n == 1 { "file" } else { "files" })
}

/// `1234567` as `1,234,567`.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A size for reading: bytes under a kilobyte, then KB, MB and GB (powers
/// of 1000, as file managers show them) to one decimal.
pub fn size(n: u64) -> String {
    const UNITS: [&str; 3] = ["KB", "MB", "GB"];
    if n < 1000 {
        return format!("{n} bytes");
    }
    let mut value = n as f64 / 1000.0;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Text from UPX or a file name made safe to draw: control characters
/// become `?`.
pub fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() && c != '\n' { '?' } else { c })
        .collect()
}

/// One line about one release setting: its key, what the manifest holds,
/// and whether tardigrade wrote it.
pub fn flag_line(
    knob: &crate::project::rust::Knob,
    state: &crate::project::rust::KnobState,
) -> String {
    match (&state.current, state.managed) {
        (Some(v), true) => format!("{} = {v}  (set by tardigrade)", knob.key),
        (Some(v), false) => format!("{} = {v}", knob.key),
        (None, _) => format!("{}: not set (Cargo's default)", knob.key),
    }
}

/// What installing did to `language`'s settings file.
pub fn installed(
    change: &crate::project::Change,
    language: crate::project::Language,
    dry_run: bool,
) -> String {
    use crate::project::Language;
    let file = language.settings_file().unwrap_or("the project");
    match (change.changed(), dry_run) {
        (false, _) => format!("{file} already has these settings: nothing to change."),
        (true, true) => format!("Dry run: {file} would change as above; nothing was written."),
        (true, false) => match language {
            Language::CMake => format!(
                "Installed the {} preset in {file}. tardigrade flags remove takes out exactly what was added.",
                crate::project::presets::NAME
            ),
            _ => format!(
                "Installed in {file}. Each line is marked \u{201c}# tardigrade:\u{201d}, and tardigrade flags remove puts back what was there."
            ),
        },
    }
}

/// What removing did to `language`'s settings file.
pub fn removed(
    change: &crate::project::Change,
    language: crate::project::Language,
    dry_run: bool,
) -> String {
    use crate::project::Language;
    let file = language.settings_file().unwrap_or("the project");
    match (change.changed(), dry_run) {
        (false, _) => format!("{file} has no settings from tardigrade: nothing to remove."),
        (true, true) => format!("Dry run: {file} would change as above; nothing was written."),
        (true, false) => match language {
            Language::CMake if change.after.is_empty() => {
                format!("Removed {file}: tardigrade had made it, and its preset was all it held.")
            }
            Language::CMake => format!(
                "Removed the {} preset from {file}; the rest of the file is as it was.",
                crate::project::presets::NAME
            ),
            _ => format!("Removed tardigrade's settings from {file}; what they replaced is back."),
        },
    }
}

/// `1 executable`, `3 executables`.
pub fn executables(n: usize) -> String {
    format!("{n} {}", if n == 1 { "executable" } else { "executables" })
}

/// Why there is nothing to install for `language`, introducing the flags a
/// build passes instead.
pub fn no_install(language: crate::project::Language) -> String {
    format!(
        "{}, so there is nothing to install: tardigrade build passes these flags.",
        language
            .no_install()
            .unwrap_or("This project keeps no build flags")
    )
}

/// The size report as lines: one row per build, one column per
/// executable, each size with its change from the plain build.
pub fn comparison(c: &crate::project::compare::Comparison) -> Vec<String> {
    use crate::project::Language;
    let label = |l: &str| -> String {
        match l {
            "plain" => match c.language {
                Language::Rust => "release, no size settings".into(),
                Language::Go => "go build, no size flags".into(),
                Language::Zig => "ReleaseFast".into(),
                Language::CMake => "Release".into(),
            },
            "all" => match c.language {
                Language::Rust => "all chosen settings".into(),
                Language::Go => "-trimpath -ldflags=\"-s -w\"".into(),
                Language::Zig => "ReleaseSmall".into(),
                Language::CMake => "MinSizeRel with LTO".into(),
            },
            "nightly" => "all + nightly std (-Z build-std)".into(),
            other => format!("only {other}"),
        }
    };
    let mut names: Vec<String> = Vec::new();
    for row in &c.rows {
        for (name, _) in &row.sizes {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
    }
    let plain = c.rows.first();
    let base = |name: &str| -> Option<u64> {
        plain?
            .sizes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, s)| *s)
    };
    let cell = |row: &crate::project::compare::Row, name: &str| -> String {
        match row.sizes.iter().find(|(n, _)| n == name) {
            None => "–".into(),
            Some((_, size)) => match base(name) {
                Some(b) if b > 0 && row.label != "plain" => {
                    let change = (*size as f64 - b as f64) / b as f64 * 100.0;
                    format!("{} ({change:+.1}%)", grouped(*size))
                }
                _ => grouped(*size),
            },
        }
    };
    let labels: Vec<String> = c.rows.iter().map(|r| label(&r.label)).collect();
    let first = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let widths: Vec<usize> = names
        .iter()
        .map(|n| {
            c.rows
                .iter()
                .map(|r| cell(r, n).chars().count())
                .chain([n.chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut lines = Vec::new();
    let mut head = format!("{:first$}", "");
    for (n, w) in names.iter().zip(&widths) {
        head.push_str(&format!("  {n:>w$}"));
    }
    lines.push(head.trim_end().to_string());
    for (row, l) in c.rows.iter().zip(&labels) {
        let mut line = format!("{l:first$}");
        for (n, w) in names.iter().zip(&widths) {
            line.push_str(&format!("  {:>w$}", cell(row, n)));
        }
        lines.push(line);
    }
    lines
}

/// One line about a CMake project's preset.
pub fn preset_line(installed: bool) -> String {
    if installed {
        format!(
            "{}: the {} preset is installed.",
            crate::project::presets::FILE,
            crate::project::presets::NAME
        )
    } else {
        format!(
            "{}: no preset from tardigrade (tardigrade flags install adds {}).",
            crate::project::presets::FILE,
            crate::project::presets::NAME
        )
    }
}

/// How to use the installed CMake preset.
pub fn preset_usage() -> String {
    format!(
        "Use it with: cmake --preset {0} && cmake --build --preset {0}",
        crate::project::presets::NAME
    )
}
