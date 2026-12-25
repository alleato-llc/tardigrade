//! What the user can ask UPX for, as data. Every choice here knows the
//! argument it becomes ([`Options::args`]) and which modes it applies to, so
//! the window only shows a choice and never decides what it means.
//!
//! The common choices are typed (level, method, output, overlay, the
//! switches below). Anything else UPX accepts goes in [`Options::extra`], as
//! the user writes it; [`crate::pack::plan`] checks it is options only.

use std::fmt;

/// What UPX is asked to do with each file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Pack (UPX's default command).
    #[default]
    Compress,
    /// Unpack (`-d`).
    Decompress,
    /// Check a packed file unpacks (`-t`).
    Test,
    /// Show a packed file's sizes (`-l`).
    List,
    /// Show the parameters a file was packed with (`--fileinfo`).
    Info,
}

impl Mode {
    /// Every mode, in the order the window shows them.
    pub const ALL: [Mode; 5] = [
        Mode::Compress,
        Mode::Decompress,
        Mode::Test,
        Mode::List,
        Mode::Info,
    ];

    /// The mode's name.
    pub fn label(self) -> &'static str {
        match self {
            Mode::Compress => "Compress",
            Mode::Decompress => "Decompress",
            Mode::Test => "Test",
            Mode::List => "List",
            Mode::Info => "Info",
        }
    }

    /// The verb on the button that runs it.
    pub fn verb(self) -> &'static str {
        match self {
            Mode::Compress => "Compress",
            Mode::Decompress => "Decompress",
            Mode::Test => "Test",
            Mode::List => "List",
            Mode::Info => "Inspect",
        }
    }

    /// The command-line flag, if the mode has one.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Mode::Compress => None,
            Mode::Decompress => Some("-d"),
            Mode::Test => Some("-t"),
            Mode::List => Some("-l"),
            Mode::Info => Some("--fileinfo"),
        }
    }

    /// Whether this mode writes a file (and so has an output choice).
    pub fn writes(self) -> bool {
        matches!(self, Mode::Compress | Mode::Decompress)
    }
}

/// How hard to compress.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    /// UPX's own choice (no flag): 8 for small files, 7 for the rest.
    #[default]
    Default,
    /// `-1` to `-9`.
    Fixed(u8),
    /// `--best`.
    Best,
    /// `--brute`: every method and filter.
    Brute,
    /// `--ultra-brute`: even more variants.
    UltraBrute,
}

impl Level {
    /// Every level, fastest first.
    pub const ALL: [Level; 13] = [
        Level::Default,
        Level::Fixed(1),
        Level::Fixed(2),
        Level::Fixed(3),
        Level::Fixed(4),
        Level::Fixed(5),
        Level::Fixed(6),
        Level::Fixed(7),
        Level::Fixed(8),
        Level::Fixed(9),
        Level::Best,
        Level::Brute,
        Level::UltraBrute,
    ];

    /// The flag, if any.
    pub fn flag(self) -> Option<String> {
        match self {
            Level::Default => None,
            Level::Fixed(n) => Some(format!("-{}", n.clamp(1, 9))),
            Level::Best => Some("--best".into()),
            Level::Brute => Some("--brute".into()),
            Level::UltraBrute => Some("--ultra-brute".into()),
        }
    }

    /// Whether this level is known to be slow on a large file.
    pub fn slow(self) -> bool {
        matches!(self, Level::Best | Level::Brute | Level::UltraBrute)
    }
}

impl std::str::FromStr for Level {
    type Err = String;

    /// `1` to `9`, `best`, `brute`, `ultra-brute`, or `default`.
    fn from_str(s: &str) -> Result<Level, String> {
        match s {
            "default" => Ok(Level::Default),
            "best" => Ok(Level::Best),
            "brute" => Ok(Level::Brute),
            "ultra-brute" => Ok(Level::UltraBrute),
            n => match n.parse::<u8>() {
                Ok(n @ 1..=9) => Ok(Level::Fixed(n)),
                _ => Err(format!(
                    "{s} is not a UPX level: use 1 to 9, best, brute or ultra-brute"
                )),
            },
        }
    }
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Level::Default => f.write_str("Default"),
            Level::Fixed(1) => f.write_str("1 (fastest)"),
            Level::Fixed(9) => f.write_str("9 (smallest of 1 to 9)"),
            Level::Fixed(n) => write!(f, "{n}"),
            Level::Best => f.write_str("Best"),
            Level::Brute => f.write_str("Brute (slow)"),
            Level::UltraBrute => f.write_str("Ultra brute (very slow)"),
        }
    }
}

/// Which compression method to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Method {
    /// UPX's choice for the format.
    #[default]
    Default,
    /// `--nrv2b`.
    Nrv2b,
    /// `--nrv2d`.
    Nrv2d,
    /// `--nrv2e`.
    Nrv2e,
    /// `--lzma`: slower, usually smaller.
    Lzma,
}

impl Method {
    /// Every method.
    pub const ALL: [Method; 5] = [
        Method::Default,
        Method::Nrv2b,
        Method::Nrv2d,
        Method::Nrv2e,
        Method::Lzma,
    ];

    /// The flag, if any.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Method::Default => None,
            Method::Nrv2b => Some("--nrv2b"),
            Method::Nrv2d => Some("--nrv2d"),
            Method::Nrv2e => Some("--nrv2e"),
            Method::Lzma => Some("--lzma"),
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Method::Default => "Default",
            Method::Nrv2b => "NRV2B",
            Method::Nrv2d => "NRV2D",
            Method::Nrv2e => "NRV2E",
            Method::Lzma => "LZMA (slower, tighter)",
        })
    }
}

/// What to do with data appended past the end of an executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Overlay {
    /// Keep it (UPX's default; no flag).
    #[default]
    Copy,
    /// Drop it. UPX calls this dangerous: many programs read their overlay.
    Strip,
    /// Leave a file with an overlay unpacked.
    Skip,
}

impl Overlay {
    /// Every choice.
    pub const ALL: [Overlay; 3] = [Overlay::Copy, Overlay::Strip, Overlay::Skip];

    /// The flag, if any.
    pub fn flag(self) -> Option<&'static str> {
        match self {
            Overlay::Copy => None,
            Overlay::Strip => Some("--overlay=strip"),
            Overlay::Skip => Some("--overlay=skip"),
        }
    }
}

impl fmt::Display for Overlay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Overlay::Copy => "Copy it",
            Overlay::Strip => "Strip it",
            Overlay::Skip => "Skip the file",
        })
    }
}

/// Where a packed or unpacked file goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Output {
    /// Replace the file (UPX's default).
    InPlace,
    /// Replace it, keeping the original beside it (`-k`; UPX names it
    /// `name.~`, or `name.ex~` for `name.exe`).
    #[default]
    Backup,
    /// Write a copy into [`Options::folder`] under the same name (`-o`),
    /// leaving the original alone.
    Folder,
}

impl Output {
    /// Every choice.
    pub const ALL: [Output; 3] = [Output::InPlace, Output::Backup, Output::Folder];

    /// The choice's name.
    pub fn label(self) -> &'static str {
        match self {
            Output::InPlace => "In place",
            Output::Backup => "Keep backup",
            Output::Folder => "Copy to folder",
        }
    }
}

/// A Windows setting that is on, off, or left to UPX.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tri {
    /// No flag.
    #[default]
    Default,
    /// `=1`.
    On,
    /// `=0`.
    Off,
}

impl Tri {
    /// Every choice.
    pub const ALL: [Tri; 3] = [Tri::Default, Tri::On, Tri::Off];

    fn arg(self, name: &str) -> Option<String> {
        match self {
            Tri::Default => None,
            Tri::On => Some(format!("--{name}=1")),
            Tri::Off => Some(format!("--{name}=0")),
        }
    }
}

impl fmt::Display for Tri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Tri::Default => "Default",
            Tri::On => "On",
            Tri::Off => "Off",
        })
    }
}

/// Which icons of a Windows program to compress (`--compress-icons`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Icons {
    /// No flag (UPX's default is 2).
    #[default]
    Default,
    /// `=0`: none.
    None,
    /// `=1`: all but the first icon.
    AllButFirst,
    /// `=2`: all but the first icon directory.
    AllButFirstDirectory,
    /// `=3`: all.
    All,
}

impl Icons {
    /// Every choice.
    pub const ALL: [Icons; 5] = [
        Icons::Default,
        Icons::None,
        Icons::AllButFirst,
        Icons::AllButFirstDirectory,
        Icons::All,
    ];

    fn arg(self) -> Option<&'static str> {
        match self {
            Icons::Default => None,
            Icons::None => Some("--compress-icons=0"),
            Icons::AllButFirst => Some("--compress-icons=1"),
            Icons::AllButFirstDirectory => Some("--compress-icons=2"),
            Icons::All => Some("--compress-icons=3"),
        }
    }
}

impl fmt::Display for Icons {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Icons::Default => "Default",
            Icons::None => "None",
            Icons::AllButFirst => "All but the first icon",
            Icons::AllButFirstDirectory => "All but the first directory",
            Icons::All => "All",
        })
    }
}

/// Where a switch belongs, for grouping them in a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// How UPX packs.
    Packing,
    /// What happens to the file on disk.
    Files,
    /// Only meaningful for one kind of executable.
    Platform,
}

/// An on/off choice that is one flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Switch {
    /// `-f`: pack files UPX finds suspicious.
    Force,
    /// `--exact`: unpacking must give back the original byte for byte.
    Exact,
    /// `--all-methods`: try every method.
    AllMethods,
    /// `--all-filters`: try every filter.
    AllFilters,
    /// `--force-overwrite`: replace an output file that exists.
    ForceOverwrite,
    /// `--link`: keep hard links (Unix only; UPX says use with care).
    Link,
    /// `--no-mode`: do not keep the file's permissions.
    NoMode,
    /// `--no-owner`: do not keep the file's owner.
    NoOwner,
    /// `--no-time`: do not keep the file's timestamp.
    NoTime,
    /// `--force-macos`: pack macOS programs, which UPX refuses by default.
    ForceMacos,
    /// `--preserve-build-id`: keep Linux's `.gnu.note.build-id`.
    PreserveBuildId,
    /// `--8086`: DOS programs that run on any 8086.
    Dos8086,
    /// `--no-reloc`: no relocations in a DOS exe header.
    NoReloc,
    /// `--compress-resources=0`: leave a Windows program's resources as
    /// they are. (UPX takes no `=1`; compressing them is its default.)
    NoCompressResources,
}

impl Switch {
    /// Every switch, in the order the window lists them.
    pub const ALL: [Switch; 14] = [
        Switch::Force,
        Switch::Exact,
        Switch::AllMethods,
        Switch::AllFilters,
        Switch::ForceOverwrite,
        Switch::Link,
        Switch::NoMode,
        Switch::NoOwner,
        Switch::NoTime,
        Switch::ForceMacos,
        Switch::PreserveBuildId,
        Switch::Dos8086,
        Switch::NoReloc,
        Switch::NoCompressResources,
    ];

    /// The flag.
    pub fn flag(self) -> &'static str {
        match self {
            Switch::Force => "-f",
            Switch::Exact => "--exact",
            Switch::AllMethods => "--all-methods",
            Switch::AllFilters => "--all-filters",
            Switch::ForceOverwrite => "--force-overwrite",
            Switch::Link => "--link",
            Switch::NoMode => "--no-mode",
            Switch::NoOwner => "--no-owner",
            Switch::NoTime => "--no-time",
            Switch::ForceMacos => "--force-macos",
            Switch::PreserveBuildId => "--preserve-build-id",
            Switch::Dos8086 => "--8086",
            Switch::NoReloc => "--no-reloc",
            Switch::NoCompressResources => "--compress-resources=0",
        }
    }

    /// A short label.
    pub fn label(self) -> &'static str {
        match self {
            Switch::Force => "Force: pack files UPX finds suspicious",
            Switch::Exact => "Exact: unpack to identical bytes",
            Switch::AllMethods => "Try every compression method",
            Switch::AllFilters => "Try every filter",
            Switch::ForceOverwrite => "Replace an output file that already exists",
            Switch::Link => "Keep hard links (Unix only, use with care)",
            Switch::NoMode => "Do not keep permissions",
            Switch::NoOwner => "Do not keep the owner",
            Switch::NoTime => "Do not keep the timestamp",
            Switch::ForceMacos => "macOS: pack macOS programs",
            Switch::PreserveBuildId => "Linux: keep the .gnu.note.build-id",
            Switch::Dos8086 => "DOS: run on any 8086",
            Switch::NoReloc => "DOS exe: no relocations in the header",
            Switch::NoCompressResources => "Windows: leave resources uncompressed",
        }
    }

    /// Where it is listed.
    pub fn group(self) -> Group {
        match self {
            Switch::Force | Switch::Exact | Switch::AllMethods | Switch::AllFilters => {
                Group::Packing
            }
            Switch::ForceOverwrite
            | Switch::Link
            | Switch::NoMode
            | Switch::NoOwner
            | Switch::NoTime => Group::Files,
            Switch::ForceMacos
            | Switch::PreserveBuildId
            | Switch::Dos8086
            | Switch::NoReloc
            | Switch::NoCompressResources => Group::Platform,
        }
    }

    /// Whether it means anything in `mode`.
    pub fn applies(self, mode: Mode) -> bool {
        match mode {
            Mode::Compress => true,
            // Unpacking writes a file, so how it is written still matters.
            Mode::Decompress => self.group() == Group::Files,
            Mode::Test | Mode::List | Mode::Info => false,
        }
    }
}

/// Everything chosen for a run. [`Options::default`] is UPX's own defaults,
/// except that the original is kept ([`Output::Backup`]): packing replaces a
/// program, and a GUI should not make that the easy mistake.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Options {
    /// What to do.
    pub mode: Mode,
    /// How hard to compress.
    pub level: Level,
    /// Which method.
    pub method: Method,
    /// What to do with an overlay.
    pub overlay: Overlay,
    /// Where the result goes.
    pub output: Output,
    /// The folder for [`Output::Folder`].
    pub folder: String,
    /// The switches that are on.
    pub switches: std::collections::BTreeSet<Switch>,
    /// Windows: `--compress-exports`.
    pub compress_exports: Tri,
    /// Windows: `--compress-icons`.
    pub compress_icons: Icons,
    /// Windows: `--strip-relocs`.
    pub strip_relocs: Tri,
    /// Windows: `--keep-resource=LIST`; empty for none.
    pub keep_resource: String,
    /// Anything else, as typed: options only, split like a shell would.
    pub extra: String,
}

impl Options {
    /// Whether `switch` is on.
    pub fn on(&self, switch: Switch) -> bool {
        self.switches.contains(&switch)
    }

    /// Turn `switch` on or off.
    pub fn set(&mut self, switch: Switch, on: bool) {
        if on {
            self.switches.insert(switch);
        } else {
            self.switches.remove(&switch);
        }
    }

    /// The arguments these options become, in a fixed order: the mode, the
    /// typed choices that apply to it, then the extra arguments. Neither the
    /// output (`-o`, `-k`) nor the file is here: [`crate::pack::plan`] adds those
    /// per file. Fails only if [`Options::extra`] does not split.
    pub fn args(&self) -> Result<Vec<String>, String> {
        let mut args: Vec<String> = Vec::new();
        let mode = self.mode;
        if let Some(flag) = mode.flag() {
            args.push(flag.into());
        }
        if mode == Mode::Compress {
            args.extend(self.level.flag());
            args.extend(self.method.flag().map(String::from));
            args.extend(self.overlay.flag().map(String::from));
        }
        for switch in &self.switches {
            if switch.applies(mode) {
                args.push(switch.flag().into());
            }
        }
        if mode == Mode::Compress {
            args.extend(self.compress_exports.arg("compress-exports"));
            args.extend(self.compress_icons.arg().map(String::from));
            args.extend(self.strip_relocs.arg("strip-relocs"));
            let keep = self.keep_resource.trim();
            if !keep.is_empty() {
                args.push(format!("--keep-resource={keep}"));
            }
        }
        args.extend(crate::words::split(&self.extra)?);
        Ok(args)
    }
}
