//! The command-line grammar. Nothing here decides anything: [`TuneArgs`]
//! becomes a core `Tuning`, and every check is the core's.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use tardigrade_core::project::rust::Tuning;

/// Small binaries: build Rust, Go, Zig and CMake projects with the flags
/// that shrink them, keep a Rust project's release flags, and pack with UPX.
#[derive(Parser, Debug)]
#[command(name = "tardigrade", version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Build a Rust, Go, Zig or CMake project with size flags (and pack it
    /// with --upx).
    ///
    /// Rust: cargo build --release, with the release settings passed as
    /// --config for this build only. Go: go build -trimpath -ldflags="-s -w"
    /// into bin/. Zig: zig build -Doptimize=ReleaseSmall. CMake: a
    /// MinSizeRel build with link-time optimization in build-tardigrade/.
    /// Nothing in the project is changed.
    Build(BuildArgs),
    /// Show, install or remove a project's size settings: a Rust project's
    /// [profile.release] in Cargo.toml, a CMake project's preset in
    /// CMakePresets.json.
    #[command(subcommand)]
    Flags(FlagsCommand),
}

#[derive(Args, Debug)]
pub struct BuildArgs {
    /// The project folder, or any folder in it [default: the current one].
    pub dir: Option<PathBuf>,
    #[command(flatten)]
    pub tune: TuneArgs,
    /// Go: linker flags added after -s -w (e.g. "-X main.version=1.2").
    #[arg(long, value_name = "FLAGS", allow_hyphen_values = true)]
    pub ldflags: Option<String>,
    /// Where the build writes: Go's output folder [bin], Zig's install
    /// prefix [zig-out], CMake's build folder [build-tardigrade].
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Go: a package to build, repeatable [default: ./...].
    #[arg(long = "package", value_name = "PKG")]
    pub packages: Vec<String>,
    /// The platform to build for: linux-x64, linux-arm64, windows-x64,
    /// windows-arm64, macos-x64, macos-arm64, or the tool's own spelling (a
    /// Rust or Zig triple, a Go GOOS/GOARCH). For CMake, a toolchain file.
    #[arg(long, value_name = "TARGET")]
    pub target: Option<String>,
    /// Rust: also rebuild the standard library for size, on nightly
    /// (-Z build-std, -Cpanic=immediate-abort). Needs a nightly toolchain
    /// with rust-src; a panic aborts at once, with no message.
    #[arg(long)]
    pub nightly: bool,
    /// Build plain and with each size setting, and report every
    /// executable's size each way. Slow: each row is a full build.
    #[arg(long)]
    pub compare: bool,
    /// Pack the executables with UPX afterwards, in place.
    #[arg(long)]
    pub upx: bool,
    /// UPX level: 1 to 9, best, brute or ultra-brute [default: UPX's].
    #[arg(long, value_name = "LEVEL", requires = "upx")]
    pub upx_level: Option<String>,
    /// Let UPX pack macOS programs, which it refuses by default.
    #[arg(long, requires = "upx")]
    pub force_macos: bool,
    /// More UPX options, as one string (e.g. "--lzma --exact").
    #[arg(
        long,
        value_name = "OPTIONS",
        requires = "upx",
        allow_hyphen_values = true
    )]
    pub upx_args: Option<String>,
    /// Print what would run, and run nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Arguments for the build tool, after `--` (e.g. -- --bin app for
    /// cargo, -- -tags netgo for go, -- -Dfoo=bar for zig, -- -DFOO=ON for
    /// CMake's configure step).
    #[arg(last = true, value_name = "ARGS")]
    pub extra: Vec<String>,
}

#[derive(Subcommand, Debug)]
pub enum FlagsCommand {
    /// Show what the project holds of each size setting.
    Status {
        /// The project folder [default: the current one].
        dir: Option<PathBuf>,
    },
    /// Write the size settings in: Rust's into [profile.release], each line
    /// marked; CMake's as the tardigrade-min-size preset.
    Install {
        /// The project folder [default: the current one].
        dir: Option<PathBuf>,
        #[command(flatten)]
        tune: TuneArgs,
        /// Show the change, write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Take tardigrade's settings back out, restoring what they replaced.
    Remove {
        /// The project folder [default: the current one].
        dir: Option<PathBuf>,
        /// Show the change, write nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

/// Which Rust release settings, starting from tardigrade's defaults
/// (opt-level "z", fat LTO, one codegen unit, strip symbols).
#[derive(Args, Debug, Default)]
pub struct TuneArgs {
    /// Rust: the opt-level: z (smallest), s, or 3 (fastest).
    #[arg(long, value_name = "z|s|3")]
    pub opt_level: Option<String>,
    /// Rust: link-time optimization: fat or thin.
    #[arg(long, value_name = "fat|thin")]
    pub lto: Option<String>,
    /// Rust: strip symbols, or only debuginfo.
    #[arg(long, value_name = "symbols|debuginfo")]
    pub strip: Option<String>,
    /// Rust: also abort on panic (smaller; no unwinding, no catch_unwind).
    #[arg(long)]
    pub panic_abort: bool,
    /// Rust: leave a setting alone (opt-level, lto, codegen-units, strip), repeatable.
    #[arg(long = "skip", value_name = "SETTING")]
    pub skip: Vec<String>,
}

impl TuneArgs {
    /// The tuning these arguments ask for.
    pub fn tuning(&self) -> Result<Tuning, String> {
        let mut t = Tuning::default();
        for (key, value) in [
            ("opt-level", &self.opt_level),
            ("lto", &self.lto),
            ("strip", &self.strip),
        ] {
            if let Some(v) = value {
                t.pick(key, Some(v))?;
            }
        }
        if self.panic_abort {
            t.pick("panic", Some("abort"))?;
        }
        for key in &self.skip {
            t.pick(key, None)?;
        }
        Ok(t)
    }
}
