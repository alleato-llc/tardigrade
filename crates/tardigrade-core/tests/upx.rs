//! Running UPX: with a stand-in script that records what it was given (so
//! the argument vector and the environment are checked exactly), and with
//! the real UPX when one is installed (skipped with a note when not).

use std::path::{Path, PathBuf};

use tardigrade_core::storage::Disk;
use tardigrade_core::upx::{self, parse_version};
use tardigrade_core::{plan, settings, Mode, Options, Output, Status, Switch};

#[test]
fn versions_read_from_the_first_line() {
    assert_eq!(
        parse_version("upx 5.3.1\nUCL data compression library 1.03\n").as_deref(),
        Some("5.3.1")
    );
    assert_eq!(parse_version("upx 3.96\n").as_deref(), Some("3.96"));
    assert_eq!(parse_version("usage: something else\n"), None);
    assert_eq!(parse_version(""), None);
}

#[test]
fn a_chosen_program_that_is_not_there_is_an_error() {
    let why = upx::find(Some(Path::new("/no/such/upx"))).unwrap_err();
    assert!(why.contains("is not a file"), "{why}");
}

#[test]
fn settings_round_trip_and_reject_unknown_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deep/settings");
    assert_eq!(
        settings::load(&path).unwrap(),
        settings::Settings::default()
    );
    let chosen = settings::Settings {
        upx: Some(PathBuf::from("/opt/upx/bin/upx")),
    };
    settings::save(&path, &chosen).unwrap();
    assert_eq!(settings::load(&path).unwrap(), chosen);
    settings::save(&path, &settings::Settings::default()).unwrap();
    assert_eq!(settings::load(&path).unwrap().upx, None);
    std::fs::write(&path, "upx = /x\ncolour = red\n").unwrap();
    assert!(settings::load(&path)
        .unwrap_err()
        .contains("\"colour\" is not a setting"));
}

/// A stand-in `upx` that writes its arguments (one per line) and its `UPX`
/// variable beside itself, then prints a packed row.
#[cfg(unix)]
fn stand_in(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let script = dir.join("upx");
    std::fs::write(
        &script,
        r#"#!/bin/sh
here=$(dirname "$0")
if [ "$1" = "--version" ]; then echo "upx 9.9.9"; exit 0; fi
: > "$here/args"
for a in "$@"; do printf '%s\n' "$a" >> "$here/args"; done
printf '%s' "${UPX-unset}" > "$here/env"
last=""
for a in "$@"; do last="$a"; done
echo "   1000 ->   400   40.00%   linux/amd64   $last"
echo "upx: $last: Warning: stand-in" >&2
exit 0
"#,
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    script
}

#[cfg(unix)]
#[test]
fn runs_the_argument_vector_as_planned_without_a_shell_or_the_upx_variable() {
    let dir = tempfile::tempdir().unwrap();
    let program = stand_in(dir.path());
    // A name a shell would mangle, to prove none is involved.
    let file = dir.path().join("my app; $(touch pwned) *.exe");
    std::fs::write(&file, b"not really a program").unwrap();

    let found = upx::find(Some(&program)).unwrap();
    assert_eq!(found.version, "9.9.9");

    let options = Options {
        output: Output::InPlace,
        extra: "--no-env '--filter=0x49'".into(),
        ..Options::default()
    };
    let jobs = plan(std::slice::from_ref(&file), &options, &Disk).unwrap();
    std::env::set_var("UPX", "-9 --lzma");
    let outcome = upx::run(&program, &jobs[0]);
    std::env::remove_var("UPX");

    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(
        args,
        ["--no-env", "--filter=0x49", "--", file.to_str().unwrap()]
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("env")).unwrap(),
        "unset"
    );
    assert!(!dir.path().join("pwned").exists());

    assert_eq!(outcome.status, Status::Done);
    assert_eq!(outcome.sizes.as_ref().unwrap().packed, 400);
    assert_eq!(outcome.details, ["Warning: stand-in"]);
    assert!(outcome.log.contains("stand-in"), "stderr is in the log");
}

#[test]
fn a_program_that_does_not_start_fails_cleanly() {
    let jobs = plan(
        &[PathBuf::from("Cargo.toml")],
        &Options {
            mode: Mode::Test,
            ..Options::default()
        },
        &Disk,
    )
    .unwrap();
    let outcome = upx::run(Path::new("/no/such/upx"), &jobs[0]);
    match outcome.status {
        Status::Failed(why) => assert!(why.starts_with("UPX did not start"), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// The real thing: pack a copy of this test program into a folder, test,
/// list and inspect the copy, then unpack it. Skipped when no UPX is
/// installed (CI installs one).
#[test]
fn round_trip_with_the_real_upx() {
    let Ok(found) = upx::find(None) else {
        eprintln!("note: no UPX installed; skipping the real round trip");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in");
    let out = dir.path().join("out");
    std::fs::create_dir_all(&input).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let program = input.join("sample");
    if !sample_program(&program) {
        eprintln!("note: no program UPX can pack and run here (on macOS this needs go, to build one for Linux); skipping");
        return;
    }
    let before = std::fs::read(&program).unwrap();

    let options = Options {
        level: tardigrade_core::Level::Fixed(1),
        output: Output::Folder,
        folder: out.display().to_string(),
        ..Options::default()
    };
    let run = |options: &Options, file: &Path| {
        let jobs = plan(&[file.to_path_buf()], options, &Disk).unwrap();
        upx::run(&found.path, &jobs[0])
    };

    let packed = run(&options, &program);
    assert_eq!(packed.status, Status::Done, "{}", packed.log);
    let sizes = packed.sizes.clone().unwrap();
    let copy = out.join("sample");
    assert_eq!(sizes.unpacked, before.len() as u64);
    assert_eq!(sizes.packed, std::fs::metadata(&copy).unwrap().len());
    assert!(sizes.packed < sizes.unpacked);
    assert_eq!(
        std::fs::read(&program).unwrap(),
        before,
        "the original is untouched"
    );

    // Asked again, the copy exists: refused before UPX runs.
    let why = plan(std::slice::from_ref(&program), &options, &Disk).unwrap_err();
    assert!(why.contains("already exists"), "{why}");

    for mode in [Mode::Test, Mode::List, Mode::Info] {
        let o = run(
            &Options {
                mode,
                ..Options::default()
            },
            &copy,
        );
        assert_eq!(o.status, Status::Done, "{mode:?}: {}", o.log);
    }

    let unpack = Options {
        mode: Mode::Decompress,
        output: Output::Backup,
        ..Options::default()
    };
    let o = run(&unpack, &copy);
    assert_eq!(o.status, Status::Done, "{}", o.log);
    assert!(std::fs::metadata(&copy).unwrap().len() > sizes.packed);
    assert!(
        out.join("sample.~").exists(),
        "UPX kept the packed file as the backup"
    );

    // Unpacking what is not packed does nothing. (UPX 5.3.1 says so with
    // NotPackedException for most formats, which reads as unchanged, but
    // with a CantUnpackException for an unpacked Mach-O, which reads as a
    // failure: either way it is not "done".)
    let o = run(
        &Options {
            mode: Mode::Decompress,
            output: Output::InPlace,
            ..Options::default()
        },
        &copy,
    );
    assert_ne!(o.status, Status::Done, "{}", o.log);
}

/// A program to pack at `to`: this test binary where UPX's output runs (not
/// macOS), else a Linux program built with go. False if there is neither.
fn sample_program(to: &Path) -> bool {
    if !cfg!(target_os = "macos") {
        std::fs::copy(std::env::current_exe().unwrap(), to).unwrap();
        return true;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("go.mod"),
        "module example.com/s\n\ngo 1.21\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.go"),
        "package main\nimport \"fmt\"\nfunc main(){fmt.Println(\"hi\")}\n",
    )
    .unwrap();
    std::process::Command::new("go")
        .args(["build", "-o"])
        .arg(to)
        .arg(".")
        .env("GOOS", "linux")
        .env("GOARCH", "amd64")
        .current_dir(dir.path())
        .status()
        .is_ok_and(|s| s.success())
}

/// On a Mac, this test program is a macOS program; on Apple silicon, one
/// the plan refuses to pack, before UPX is run.
#[test]
fn an_apple_silicon_program_is_refused_before_upx_runs() {
    if !(cfg!(target_os = "macos") && cfg!(target_arch = "aarch64")) {
        return;
    }
    let mut options = Options::default();
    options.set(Switch::ForceMacos, true);
    let why = plan(&[std::env::current_exe().unwrap()], &options, &Disk).unwrap_err();
    assert!(why.contains("Apple silicon refuses to start"), "{why}");
    // Reading it is fine: only packing is refused.
    let test = Options {
        mode: Mode::Test,
        ..Options::default()
    };
    assert!(plan(&[std::env::current_exe().unwrap()], &test, &Disk).is_ok());
}
