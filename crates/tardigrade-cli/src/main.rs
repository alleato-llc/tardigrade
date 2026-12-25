//! `tardigrade`: the command line. `args` (the grammar) -> `main` (parse,
//! route, one-line errors) -> the core, whose sentences are printed.
//! Results go to stdout; progress, the build tool's own output and errors
//! go to stderr. Exit status: 0 done, 1 something failed, 2 usage.

mod args;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use tardigrade_core::project::{self, build, rust, Language};
use tardigrade_core::report::{self, printable};
use tardigrade_core::storage::Disk;
use tardigrade_core::{settings, upx, Level, Options, Output, Status, Switch};

use args::{BuildArgs, Cli, Command, FlagsCommand};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Build(a) => build_cmd(a),
        Command::Flags(FlagsCommand::Status { dir }) => status(dir),
        Command::Flags(FlagsCommand::Install { dir, tune, dry_run }) => {
            tune.tuning().and_then(|t| install(dir, &t, dry_run))
        }
        Command::Flags(FlagsCommand::Remove { dir, dry_run }) => remove(dir, dry_run),
    };
    match result {
        Ok(code) => code,
        Err(why) => {
            eprintln!("tardigrade: {}", printable(&why));
            ExitCode::FAILURE
        }
    }
}

fn here(dir: Option<PathBuf>) -> Result<PathBuf, String> {
    match dir {
        Some(d) => Ok(d),
        None => std::env::current_dir().map_err(|e| format!("the current folder: {e}")),
    }
}

/// `path` as the user would type it from here: relative to the current
/// folder when inside it.
fn shown(path: &Path) -> String {
    let here = std::env::current_dir()
        .ok()
        .and_then(|d| d.canonicalize().ok());
    let full = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    match here.as_deref().and_then(|h| full.strip_prefix(h).ok()) {
        Some(rel) if rel.as_os_str().is_empty() => ".".into(),
        Some(rel) => rel.display().to_string(),
        None => path.display().to_string(),
    }
}

fn found(p: &project::Project) -> String {
    format!(
        "{} ({}): {}",
        p.name,
        p.language.label(),
        shown(&p.manifest)
    )
}

fn status(dir: Option<PathBuf>) -> Result<ExitCode, String> {
    let snap = project::snapshot(&here(dir)?)?;
    println!("{}", found(&snap.project));
    match &snap.flags {
        Some(states) => {
            for (knob, state) in rust::KNOBS.iter().zip(states) {
                println!("  {}", report::flag_line(knob, state));
            }
        }
        None => {
            match snap.preset {
                Some(installed) => println!("  {}", report::preset_line(installed)),
                None => println!("  {}", report::no_install(snap.project.language)),
            }
            for (flag, what) in snap.project.language.flags() {
                println!("  {flag}  {what}");
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn show(change: &project::Change) {
    for line in change.diff() {
        println!("{line}");
    }
}

fn install(dir: Option<PathBuf>, tuning: &rust::Tuning, dry_run: bool) -> Result<ExitCode, String> {
    let p = project::detect(&here(dir)?)?;
    let change = project::install(&p, tuning, dry_run)?;
    show(&change);
    println!("{}", report::installed(&change, p.language, dry_run));
    if p.language == Language::CMake && !dry_run {
        println!("{}", report::preset_usage());
    }
    Ok(ExitCode::SUCCESS)
}

fn remove(dir: Option<PathBuf>, dry_run: bool) -> Result<ExitCode, String> {
    let p = project::detect(&here(dir)?)?;
    let change = project::remove(&p, dry_run)?;
    show(&change);
    println!("{}", report::removed(&change, p.language, dry_run));
    Ok(ExitCode::SUCCESS)
}

fn build_cmd(a: BuildArgs) -> Result<ExitCode, String> {
    let p = project::detect(&here(a.dir.clone())?)?;
    let request = build::Request {
        tuning: a.tune.tuning()?,
        ldflags: a.ldflags.clone().unwrap_or_default(),
        extra: a.extra.clone(),
        packages: a.packages.clone(),
        out: a.out.clone(),
        target: a.target.clone(),
        plain: false,
        nightly: a.nightly,
    };
    if a.compare && a.upx {
        return Err("--compare reports sizes; pack afterwards with a plain build --upx.".into());
    }
    if p.language != Language::Rust && a.tune.tuning()? != rust::Tuning::default() {
        return Err(format!(
            "--opt-level, --lto, --strip, --panic-abort and --skip are Rust settings; this is a {} project.",
            p.language.label()
        ));
    }
    if p.language != Language::Go && (a.ldflags.is_some() || !a.packages.is_empty()) {
        return Err(format!(
            "--ldflags and --package are Go settings; this is a {} project.",
            p.language.label()
        ));
    }
    let b = build::plan(&p, &request)?;
    let pack = if a.upx { Some(pack_options(&a)?) } else { None };

    eprintln!("{}", found(&p));
    if a.compare {
        return compare(&p, &request, a.dry_run);
    }
    if a.dry_run {
        println!(
            "(cd {} && {})",
            tardigrade_core::words::quote(&shown(&b.dir)),
            b.command_line()
        );
        if let Some(options) = &pack {
            let args = options.args()?;
            println!(
                "upx {} -- <each executable built>",
                tardigrade_core::words::join(&args)
            );
        }
        return Ok(ExitCode::SUCCESS);
    }
    let executables = build::run(&b)?;
    if executables.is_empty() {
        println!("Built, but no executable came out (a library, or nothing to build).");
        return Ok(ExitCode::SUCCESS);
    }
    println!("Built {}:", report::executables(executables.len()));
    for exe in &executables {
        println!("  {}  {}", shown(exe), size_of(exe));
    }
    match pack {
        Some(options) => pack_all(&executables, &options),
        None => Ok(ExitCode::SUCCESS),
    }
}

/// The size report: every variant built in turn, then the table.
fn compare(
    p: &project::Project,
    request: &build::Request,
    dry_run: bool,
) -> Result<ExitCode, String> {
    use tardigrade_core::project::compare;
    if dry_run {
        for (label, variant) in compare::variants(p, request) {
            println!("# {label}");
            println!("{}", build::plan(p, &variant)?.command_line());
        }
        return Ok(ExitCode::SUCCESS);
    }
    let c = compare::compare(p, request, &|line| eprintln!("{line}"))?;
    for line in report::comparison(&c) {
        println!("{line}");
    }
    Ok(ExitCode::SUCCESS)
}

fn size_of(path: &Path) -> String {
    std::fs::metadata(path)
        .map(|m| report::size(m.len()))
        .unwrap_or_default()
}

/// UPX options for build output: in place, since a build makes them again.
fn pack_options(a: &BuildArgs) -> Result<Options, String> {
    let mut options = Options {
        output: Output::InPlace,
        extra: a.upx_args.clone().unwrap_or_default(),
        ..Options::default()
    };
    if let Some(level) = &a.upx_level {
        options.level = level.parse::<Level>()?;
    }
    options.set(Switch::ForceMacos, a.force_macos);
    Ok(options)
}

fn pack_all(executables: &[PathBuf], options: &Options) -> Result<ExitCode, String> {
    let chosen = settings::default_path()
        .and_then(|p| settings::load(&p).ok())
        .and_then(|s| s.upx);
    let found = upx::find(chosen.as_deref())?;
    let jobs = tardigrade_core::plan(executables, options, &Disk)?;
    let mut failed = false;
    for job in &jobs {
        if let Some(warning) = &job.warning {
            eprintln!("tardigrade: {}", printable(warning));
        }
        eprintln!("$ {}", job.command_line("upx"));
        let outcome = upx::run(&found.path, job);
        let name = shown(&job.file);
        println!(
            "{name}: {}",
            printable(&report::summary(options.mode, &outcome))
        );
        if let Some(hint) = report::hint(&outcome) {
            eprintln!("  {hint}");
        }
        failed |= matches!(outcome.status, Status::Failed(_));
    }
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}
