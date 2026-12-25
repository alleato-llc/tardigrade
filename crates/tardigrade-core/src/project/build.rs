//! Building a project with the size flags, and finding what it produced.
//!
//! A build is one or more steps (CMake configures, then builds), each a
//! program run directly with an argument vector and its own environment
//! additions, never through a shell; [`Build::command_line`] is exactly
//! what runs. The flags are passed to this build and never written
//! anywhere: writing them into a project is [`super::install`]'s job.
//!
//! How the executables are found differs by tool, and each way is one the
//! tool itself vouches for: Cargo's JSON messages, the folder go build was
//! told to write to, Zig's install prefix, and CMake's File API.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::target::{self, Resolved};
use super::{cmake, go, rust, zig, Language, Project};
use crate::words;

/// What to build with, beyond the language's own size flags.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// Rust: which release-profile settings to pass.
    pub tuning: rust::Tuning,
    /// Go: linker flags added after `-s -w`.
    pub ldflags: String,
    /// Arguments for the build tool, after tardigrade's: `--bin x` for
    /// cargo, `-tags z` for go, `-Dfoo=bar` for zig build, `-DFOO=ON` for
    /// CMake's configure step.
    pub extra: Vec<String>,
    /// Go: the packages to build; `./...` when none.
    pub packages: Vec<String>,
    /// Where the build writes, when not the default: Go's output folder
    /// (`bin`), Zig's install prefix (`zig-out`), CMake's build folder
    /// (`build-tardigrade`). Relative paths are from the project root.
    pub out: Option<PathBuf>,
    /// The platform to build for: a name from [`target::PLATFORMS`], or the
    /// tool's own spelling ([`target::resolve`]); none for this machine.
    pub target: Option<String>,
    /// Build without any size flags: the tool's ordinary release build,
    /// for comparing against ([`super::compare`]).
    pub plain: bool,
    /// Rust: also rebuild the standard library for size, on nightly
    /// (`-Z build-std` and `-Cpanic=immediate-abort`). Implies abort on
    /// panic, with no panic message.
    pub nightly: bool,
}

/// One program run in a build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// Added to the environment (Go's `GOOS` and `GOARCH`).
    pub env: Vec<(String, String)>,
    /// The program.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

/// One build, ready to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// The language.
    pub language: Language,
    /// Where every step runs.
    pub dir: PathBuf,
    /// The programs, in order; each runs only if the one before succeeded.
    pub steps: Vec<Step>,
    /// Where the build writes, for the languages that are told.
    pub out: Option<PathBuf>,
}

impl Step {
    /// This step as a line a POSIX shell would run the same way.
    pub fn command_line(&self) -> String {
        let mut all: Vec<String> = self.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        all.push(self.program.clone());
        all.extend(self.args.iter().cloned());
        words::join(&all)
    }
}

impl Build {
    /// The commands as a line a POSIX shell would run the same way, from
    /// [`Build::dir`]: `NAME=value` before a program sets its environment.
    pub fn command_line(&self) -> String {
        self.steps
            .iter()
            .map(Step::command_line)
            .collect::<Vec<_>>()
            .join(" && ")
    }
}

/// Refuse an extra argument that takes over what tardigrade sets.
fn refuse(extra: &[String], taken: impl Fn(&str) -> bool, instead: &str) -> Result<(), String> {
    match extra.iter().find(|w| taken(w)) {
        Some(w) => Err(format!(
            "{w} would take over what tardigrade sets: {instead}"
        )),
        None => Ok(()),
    }
}

/// `path` as a build step names it: relative to `root`, where every step
/// runs, when it is inside it; absolute otherwise.
fn from_root(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => path.display().to_string(),
    }
}

fn step(program: &str, args: Vec<String>) -> Step {
    Step {
        env: Vec::new(),
        program: program.into(),
        args,
    }
}

/// The build of `project` for `request`, or why not: extra arguments that
/// would take over what tardigrade sets, a target the tool cannot take,
/// and the nightly tier outside Rust are refused.
pub fn plan(project: &Project, request: &Request) -> Result<Build, String> {
    let root = &project.root;
    let out = |default: &str| match &request.out {
        Some(p) if p.is_absolute() => p.clone(),
        Some(p) => root.join(p),
        None => root.join(default),
    };
    let target = request
        .target
        .as_deref()
        .map(|t| target::resolve(project.language, t, root))
        .transpose()?;
    if request.nightly && project.language != Language::Rust {
        return Err(format!(
            "The nightly tier rebuilds Rust's standard library; this is a {} project.",
            project.language.label()
        ));
    }
    if request.nightly && request.plain {
        return Err("A plain build has no size flags, nightly or not.".into());
    }
    let build = |steps, out| Build {
        language: project.language,
        dir: root.clone(),
        steps,
        out,
    };
    match project.language {
        Language::Rust => {
            refuse(
                &request.extra,
                |w| {
                    matches!(w, "--release" | "-r" | "--profile" | "--message-format" | "--target")
                        || w.starts_with("--profile=")
                        || w.starts_with("--message-format=")
                        || w.starts_with("--target=")
                },
                "it builds the release profile, reads Cargo's messages to find the executables, and takes the platform from --target.",
            )?;
            let mut args = Vec::new();
            if request.nightly {
                args.push("+nightly".to_string());
            }
            args.extend([
                "build".to_string(),
                "--release".to_string(),
                // The JSON goes to tardigrade; the diagnostics are rendered
                // as text, as usual.
                "--message-format=json-render-diagnostics".to_string(),
            ]);
            if !request.plain {
                let mut tuning = request.tuning;
                if request.nightly {
                    // The standard library is rebuilt with panic_abort, so
                    // the program must abort too.
                    tuning.pick("panic", Some("abort"))?;
                }
                args.extend(tuning.config_args());
            }
            let triple = match target {
                Some(Resolved::Rust(t)) => Some(t),
                _ if request.nightly => Some(target::rust_host()?),
                _ => None,
            };
            if request.nightly {
                args.extend([
                    // Joined with any build.rustflags in the user's config.
                    "--config".to_string(),
                    r#"build.rustflags=["-Zunstable-options","-Cpanic=immediate-abort"]"#
                        .to_string(),
                    "-Z".to_string(),
                    "build-std=std,panic_abort".to_string(),
                ]);
            }
            if let Some(t) = triple {
                // -Z build-std needs the target named, even for this machine.
                args.extend(["--target".to_string(), t]);
            }
            args.extend(request.extra.iter().cloned());
            Ok(build(vec![step("cargo", args)], None))
        }
        Language::Go => {
            refuse(
                &request.extra,
                |w| {
                    w == "-o"
                        || w.starts_with("-o=")
                        || w.starts_with("-ldflags")
                        || w.starts_with("--ldflags")
                },
                "add linker flags with --ldflags, choose the folder with --out, and the platform with --target.",
            )?;
            let out = out("bin");
            // A trailing separator tells go build the output is a folder,
            // which is what lets it write every main package's executable.
            let mut out_arg = from_root(root, &out);
            if !out_arg.ends_with(std::path::MAIN_SEPARATOR) {
                out_arg.push(std::path::MAIN_SEPARATOR);
            }
            let args = go::args(
                &out_arg,
                &request.ldflags,
                &request.extra,
                &request.packages,
                request.plain,
            );
            let mut s = step("go", args);
            if let Some(Resolved::Go { os, arch }) = target {
                s.env = vec![("GOOS".into(), os), ("GOARCH".into(), arch)];
            }
            Ok(build(vec![s], Some(out)))
        }
        Language::Zig => {
            refuse(
                &request.extra,
                |w| {
                    w.starts_with("-Doptimize")
                        || w.starts_with("-Dtarget")
                        || w.starts_with("--release")
                        || matches!(w, "--prefix" | "-p")
                        || w.starts_with("--prefix=")
                },
                "it builds with -Doptimize=ReleaseSmall, takes the platform from --target, and the install prefix from --out.",
            )?;
            let out = out(if request.plain {
                "zig-out-plain"
            } else {
                "zig-out"
            });
            let triple = match target {
                Some(Resolved::Zig(t)) => Some(t),
                _ => None,
            };
            let args = zig::args(
                &from_root(root, &out),
                &request.extra,
                request.plain,
                triple.as_deref(),
            );
            Ok(build(vec![step("zig", args)], Some(out)))
        }
        Language::CMake => {
            refuse(
                &request.extra,
                |w| {
                    w.starts_with("-B")
                        || w.starts_with("-S")
                        || w.starts_with("-DCMAKE_BUILD_TYPE")
                        || w.starts_with("-DCMAKE_TOOLCHAIN_FILE")
                        || w.starts_with("--toolchain")
                },
                "it configures its own build in its own folder, chosen with --out, and takes a toolchain file from --target.",
            )?;
            let out = out(if request.plain {
                cmake::PLAIN_DIR
            } else {
                cmake::BUILD_DIR
            });
            let dir = from_root(root, &out);
            let toolchain = match target {
                Some(Resolved::CMake(p)) => Some(p.display().to_string()),
                _ => None,
            };
            Ok(build(
                vec![
                    step(
                        "cmake",
                        cmake::configure_args(
                            &dir,
                            &request.extra,
                            request.plain,
                            toolchain.as_deref(),
                        ),
                    ),
                    step("cmake", cmake::build_args(&dir, request.plain)),
                ],
                Some(out),
            ))
        }
    }
}

/// Run `build`, its progress and errors going to this process's stderr,
/// and return the executables it produced. Blocks until it finishes.
pub fn run(build: &Build) -> Result<Vec<PathBuf>, String> {
    run_with(build, &|line| eprintln!("{line}"))
}

/// Run `build`, handing every line the tools print (both streams, except
/// Cargo's JSON) to `log` as it comes, and return the executables it
/// produced. Blocks until it finishes; `log` is called from two threads.
pub fn run_with(build: &Build, log: &(dyn Fn(&str) + Sync)) -> Result<Vec<PathBuf>, String> {
    let started = std::time::SystemTime::now();
    if build.language == Language::CMake {
        let out = build.out.as_deref().expect("a CMake build has a folder");
        cmake::ask_for_codemodel(out).map_err(|e| format!("{}: {e}", out.display()))?;
    }
    let mut found = Vec::new();
    for s in &build.steps {
        log(&format!("$ {}", s.command_line()));
        let mut child = Command::new(&s.program)
            .args(&s.args)
            .envs(s.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&build.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{} did not start: {e}.", s.program))?;
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");
        let rust = build.language == Language::Rust;
        let artifacts_found = std::thread::scope(|scope| {
            scope.spawn(|| {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    log(&line);
                }
            });
            if rust {
                artifacts(BufReader::new(stdout), log)
            } else {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    log(&line);
                }
                Vec::new()
            }
        });
        let status = child.wait().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(stopped(&s.program, status.code()));
        }
        found.extend(artifacts_found);
    }
    let out = build.out.as_deref();
    match build.language {
        Language::Rust => Ok(found),
        Language::Go => Ok(written_since(out.expect("an output folder"), started)),
        Language::Zig => Ok(executables_in(&out.expect("a prefix").join("bin"))),
        Language::CMake => cmake::executables(out.expect("a build folder")),
    }
}

fn stopped(program: &str, code: Option<i32>) -> String {
    match code {
        Some(n) => format!("{program} failed (exit status {n})."),
        None => format!("{program} was stopped by a signal."),
    }
}

/// The executables in Cargo's JSON messages, in the order built. Lines
/// that are not JSON go to `log`, as Cargo would have shown them.
pub fn artifacts(messages: impl BufRead, log: &(dyn Fn(&str) + Sync)) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for line in messages.lines().map_while(Result::ok) {
        let Ok(message) = serde_json::from_str::<serde_json::Value>(&line) else {
            log(&line);
            continue;
        };
        if message["reason"] != "compiler-artifact" {
            continue;
        }
        if let Some(path) = message["executable"].as_str() {
            let path = PathBuf::from(path);
            if !found.contains(&path) {
                found.push(path);
            }
        }
    }
    found
}

/// Files in `dir` modified at or after `since`, sorted: what go build just
/// wrote. (It writes only main packages' executables there, and always
/// writes them, even when nothing changed.)
fn written_since(dir: &Path, since: std::time::SystemTime) -> Vec<PathBuf> {
    // A second's slack for filesystems that round timestamps.
    let since = since - std::time::Duration::from_secs(1);
    files_in(dir)
        .into_iter()
        .filter(|p| {
            std::fs::metadata(p)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= since)
        })
        .collect()
}

/// The executables in `dir`: Zig installs only the build's artifacts in
/// its prefix's `bin`, and copies them only when they changed, so their
/// times say nothing; what is there is what the build installed.
fn executables_in(dir: &Path) -> Vec<PathBuf> {
    files_in(dir)
        .into_iter()
        .filter(|p| is_executable(p))
        .collect()
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// Executable by its mode, or a Windows `.exe` (built for Windows on
/// another system, where the mode says nothing).
fn is_executable(path: &Path) -> bool {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        false
    }
}
