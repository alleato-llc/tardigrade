//! Release flags in a Rust manifest, language detection, and build plans.
//! The builds themselves run with the real cargo and go, when installed.

use std::path::{Path, PathBuf};

use tardigrade_core::project::build::{self, Request};
use tardigrade_core::project::rust::{self, Tuning, KNOBS};
use tardigrade_core::project::{self, Language};

const PLAIN: &str = r#"[package]
name = "demo"
version = "0.1.0"
edition = "2021"

# Dependencies, as the user wrote them.
[dependencies]
"#;

const TUNED_BY_HAND: &str = r#"[package]
name = "demo"
version = "0.1.0"

[profile.release]
opt-level = 3 # keep it fast
debug = true

[profile.dev]
opt-level = 1
"#;

#[test]
fn installing_into_a_manifest_without_a_profile_adds_a_marked_table() {
    let after = rust::install(PLAIN, &Tuning::default()).unwrap();
    assert!(
        after.starts_with(PLAIN),
        "nothing above is touched:\n{after}"
    );
    assert_eq!(
        &after[PLAIN.len()..],
        r#"
[profile.release] # tardigrade: added
opt-level = "z" # tardigrade: added
lto = true # tardigrade: added
codegen-units = 1 # tardigrade: added
strip = true # tardigrade: added
"#
    );
    let states = rust::status(&after).unwrap();
    assert!(states[..4].iter().all(|s| s.managed));
    assert_eq!(states[0].current.as_deref(), Some("\"z\""));
    assert_eq!(states[4].current, None, "panic = abort is off by default");
}

#[test]
fn removing_gives_back_the_manifest_byte_for_byte() {
    let mut all = Tuning::default();
    all.pick("panic", Some("abort")).unwrap();
    all.pick("lto", Some("thin")).unwrap();
    for original in [PLAIN, TUNED_BY_HAND] {
        for tuning in [Tuning::default(), all] {
            let installed = rust::install(original, &tuning).unwrap();
            assert_ne!(installed, original);
            assert!(rust::installed(&installed).unwrap());
            // Installing twice changes nothing more, and still remembers
            // what the user had.
            let twice = rust::install(&installed, &tuning).unwrap();
            assert_eq!(twice, installed);
            assert_eq!(rust::remove(&installed).unwrap(), original);
        }
        assert_eq!(
            rust::remove(original).unwrap(),
            original,
            "nothing to remove"
        );
    }
}

#[test]
fn a_replaced_value_is_recorded_with_its_comment() {
    let after = rust::install(TUNED_BY_HAND, &Tuning::default()).unwrap();
    assert!(
        after.contains("opt-level = \"z\" # tardigrade: was 3 # keep it fast\ndebug = true\n"),
        "{after}"
    );
    assert!(
        after.contains("[profile.dev]\nopt-level = 1\n"),
        "other profiles untouched"
    );
    // The table was the user's: it is not marked, and stays after removal.
    assert!(after.contains("[profile.release]\n"));
}

#[test]
fn a_user_edit_after_install_is_kept_on_remove() {
    let installed = rust::install(PLAIN, &Tuning::default()).unwrap();
    // The user adds a line of their own to the table tardigrade made.
    let edited = installed.replace(
        "strip = true # tardigrade: added\n",
        "strip = true # tardigrade: added\nincremental = false\n",
    );
    let removed = rust::remove(&edited).unwrap();
    assert!(
        removed.contains("[profile.release] # tardigrade: added\nincremental = false\n"),
        "{removed}"
    );
    assert!(!removed.contains("opt-level"));
}

#[test]
fn picks_and_config_arguments() {
    let mut t = Tuning::none();
    assert!(t.config_args().is_empty());
    t.pick("opt-level", Some("s")).unwrap();
    t.pick("strip", Some("debuginfo")).unwrap();
    assert_eq!(
        t.config_args(),
        [
            "--config",
            "profile.release.opt-level=\"s\"",
            "--config",
            "profile.release.strip=\"debuginfo\""
        ]
    );
    assert!(t
        .pick("opt-level", Some("x"))
        .unwrap_err()
        .contains("takes z, s, 3"));
    assert!(t.pick("nope", None).is_err());
    assert_eq!(KNOBS.len(), Tuning::default().picks.len());
}

#[test]
fn a_manifest_that_does_not_read_is_an_error_not_a_rewrite() {
    assert!(rust::install("[package\n", &Tuning::default()).is_err());
    assert!(rust::remove("[profile]\nrelease = 3\n").is_ok_and(|s| s == "[profile]\nrelease = 3\n"));
    let inline = "[profile]\nrelease = { opt-level = 3 }\n";
    assert!(rust::install(inline, &Tuning::default())
        .unwrap_err()
        .contains("inline"));
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn detects_the_language_from_the_nearest_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let go = dir.path().join("svc");
    write(
        &go.join("go.mod"),
        "module example.com/team/svc\n\ngo 1.22\n",
    );
    write(&go.join("cmd/x/main.go"), "package main\nfunc main(){}\n");
    let p = project::detect(&go.join("cmd/x")).unwrap();
    assert_eq!((p.language, p.name.as_str()), (Language::Go, "svc"));
    assert_eq!(
        p.root,
        go.canonicalize().unwrap(),
        "absolute, symlinks resolved"
    );

    let none = dir.path().join("empty");
    std::fs::create_dir_all(&none).unwrap();
    // The temporary folder has no manifest above it (we hope): if it
    // does, the message is not ours to check.
    if let Err(why) = project::detect(&none) {
        assert!(
            why.contains("no Cargo.toml, go.mod, build.zig or CMakeLists.txt"),
            "{why}"
        );
    }
}

#[test]
fn installing_into_a_go_project_says_why_not() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("go.mod"), "module m\n");
    let p = project::detect(dir.path()).unwrap();
    let why = project::install(&p, &Tuning::default(), false).unwrap_err();
    assert!(
        why.contains("Go keeps no build flags in go.mod: tardigrade build passes the flags"),
        "{why}"
    );
}

fn rust_project(dir: &Path, workspace: bool) -> PathBuf {
    if workspace {
        write(
            &dir.join("Cargo.toml"),
            "[workspace]\nmembers = [\"app\"]\nresolver = \"2\"\n",
        );
        write(
            &dir.join("app/Cargo.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        write(
            &dir.join("app/src/main.rs"),
            "fn main() { println!(\"hi\"); }\n",
        );
        dir.join("app")
    } else {
        write(
            &dir.join("Cargo.toml"),
            "[package]\nname = \"solo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        write(
            &dir.join("src/main.rs"),
            "fn main() { println!(\"hi\"); }\n",
        );
        dir.to_path_buf()
    }
}

#[test]
fn flags_go_into_the_workspace_root_and_come_back_out() {
    let dir = tempfile::tempdir().unwrap();
    let member = rust_project(dir.path(), true);
    let p = project::detect(&member).unwrap();
    assert_eq!(p.language, Language::Rust);
    assert_eq!(
        p.manifest.canonicalize().unwrap(),
        dir.path().join("Cargo.toml").canonicalize().unwrap(),
        "the workspace root, not the member"
    );
    let original = std::fs::read_to_string(&p.manifest).unwrap();

    let dry = project::install(&p, &Tuning::default(), true).unwrap();
    assert!(dry.changed());
    assert_eq!(
        std::fs::read_to_string(&p.manifest).unwrap(),
        original,
        "a dry run writes nothing"
    );
    assert!(
        dry.diff().iter().all(|l| l.starts_with('+')),
        "{:?}",
        dry.diff()
    );

    project::install(&p, &Tuning::default(), false).unwrap();
    let snap = project::read(p.clone()).unwrap();
    assert!(snap.flags.unwrap()[0].managed);
    assert!(snap
        .release
        .unwrap()
        .starts_with("[profile.release] # tardigrade: added"));

    let removed = project::remove(&p, false).unwrap();
    assert!(removed.diff().iter().all(|l| l.starts_with('-')));
    assert_eq!(std::fs::read_to_string(&p.manifest).unwrap(), original);
    assert!(!project::remove(&p, false).unwrap().changed());
}

#[test]
fn build_plans() {
    let rust = project::Project {
        language: Language::Rust,
        root: PathBuf::from("/w"),
        manifest: PathBuf::from("/w/Cargo.toml"),
        name: "w".into(),
    };
    let b = build::plan(
        &rust,
        &Request {
            extra: vec!["--bin".into(), "app".into()],
            ..Request::default()
        },
    )
    .unwrap();
    assert_eq!(
        b.command_line(),
        "cargo build --release --message-format=json-render-diagnostics --config 'profile.release.opt-level=\"z\"' --config profile.release.lto=true --config profile.release.codegen-units=1 --config profile.release.strip=true --bin app"
    );
    for bad in ["--release", "--profile=dev", "--message-format=short"] {
        let r = Request {
            extra: vec![bad.into()],
            ..Request::default()
        };
        assert!(build::plan(&rust, &r).is_err(), "{bad}");
    }

    let go = project::Project {
        language: Language::Go,
        root: PathBuf::from("/m"),
        manifest: PathBuf::from("/m/go.mod"),
        name: "m".into(),
    };
    let b = build::plan(
        &go,
        &Request {
            ldflags: "-X main.version=1".into(),
            extra: vec!["-tags".into(), "netgo".into()],
            ..Request::default()
        },
    )
    .unwrap();
    assert_eq!(
        b.command_line(),
        "go build -trimpath '-ldflags=-s -w -X main.version=1' -o bin/ -tags netgo ./..."
    );
    for bad in ["-o", "-ldflags=-s"] {
        let r = Request {
            extra: vec![bad.into()],
            ..Request::default()
        };
        assert!(build::plan(&go, &r).is_err(), "{bad}");
    }
}

#[test]
fn cargo_messages_name_the_executables() {
    let messages = r#"{"reason":"compiler-artifact","executable":null,"target":{"name":"lib"}}
{"reason":"compiler-artifact","executable":"/w/target/release/app"}
{"reason":"compiler-artifact","executable":"/w/target/release/app"}
{"reason":"build-finished","success":true}
"#;
    assert_eq!(
        build::artifacts(messages.as_bytes(), &|_| {}),
        [PathBuf::from("/w/target/release/app")]
    );
}

/// A real cargo build with the size flags, smaller than without them.
#[test]
fn a_real_rust_build_is_smaller() {
    let Ok(_) = std::process::Command::new("cargo")
        .arg("--version")
        .output()
    else {
        eprintln!("note: no cargo; skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    rust_project(dir.path(), false);
    let p = project::detect(dir.path()).unwrap();
    let plain = build::plan(
        &p,
        &Request {
            tuning: Tuning::none(),
            ..Request::default()
        },
    )
    .unwrap();
    let exes = build::run(&plain).unwrap();
    assert_eq!(exes.len(), 1);
    let before = std::fs::metadata(&exes[0]).unwrap().len();
    let tuned = build::plan(&p, &Request::default()).unwrap();
    let exes = build::run(&tuned).unwrap();
    let after = std::fs::metadata(&exes[0]).unwrap().len();
    assert!(after < before, "{after} is not smaller than {before}");
    let out = std::process::Command::new(&exes[0]).output().unwrap();
    assert_eq!(out.stdout, b"hi\n", "and it still runs");
}

/// A real go build with the size flags.
#[test]
fn a_real_go_build_writes_its_executables_to_bin() {
    let Ok(_) = std::process::Command::new("go").arg("version").output() else {
        eprintln!("note: no go; skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("go.mod"),
        "module example.com/demo\n\ngo 1.21\n",
    );
    write(
        &dir.path().join("cmd/hi/main.go"),
        "package main\nimport \"fmt\"\nfunc main(){fmt.Println(\"hi\")}\n",
    );
    write(
        &dir.path().join("lib/lib.go"),
        "package lib\nfunc X() int { return 1 }\n",
    );
    let p = project::detect(dir.path()).unwrap();
    let b = build::plan(&p, &Request::default()).unwrap();
    let exes = build::run(&b).unwrap();
    assert_eq!(exes, [dir.path().canonicalize().unwrap().join("bin/hi")]);
    let out = std::process::Command::new(&exes[0]).output().unwrap();
    assert_eq!(out.stdout, b"hi\n");
}

#[test]
fn a_package_inside_another_workspace_but_not_a_member_is_its_own_project() {
    let dir = tempfile::tempdir().unwrap();
    rust_project(dir.path(), true);
    // A package under the workspace's folder that is not one of its members.
    let stray = dir.path().join("scratch/stray");
    write(
        &stray.join("Cargo.toml"),
        "[package]\nname = \"stray\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(&stray.join("src/main.rs"), "fn main() {}\n");
    let p = project::detect(&stray).unwrap();
    assert_eq!(p.name, "stray");
    assert_eq!(
        p.manifest.canonicalize().unwrap(),
        stray.join("Cargo.toml").canonicalize().unwrap(),
        "never the enclosing workspace's manifest"
    );
}

// --- Zig and CMake ----------------------------------------------------------

use tardigrade_core::project::{cmake, zig};

#[test]
fn names_from_build_zig_zon_and_cmakelists() {
    assert_eq!(zig::name("    .name = .demo,\n").as_deref(), Some("demo"));
    assert_eq!(
        zig::name(".{\n    .name = \"old_style\",\n").as_deref(),
        Some("old_style")
    );
    assert_eq!(zig::name(".{ .version = \"1\" }\n"), None);
    assert_eq!(
        cmake::name("cmake_minimum_required(VERSION 3.16)\nproject(hello C CXX)\n").as_deref(),
        Some("hello")
    );
    assert_eq!(
        cmake::name("PROJECT( Tool VERSION 1.0 )").as_deref(),
        Some("Tool")
    );
    assert_eq!(
        cmake::name("project(\"quoted\")").as_deref(),
        Some("quoted")
    );
    assert_eq!(cmake::name("add_executable(x x.c)"), None);
}

fn at(language: Language, root: &str) -> project::Project {
    project::Project {
        language,
        root: PathBuf::from(root),
        manifest: PathBuf::from(root).join(language.manifest()),
        name: "p".into(),
    }
}

#[test]
fn zig_and_cmake_build_plans() {
    let b = build::plan(&at(Language::Zig, "/z"), &Request::default()).unwrap();
    assert_eq!(
        b.command_line(),
        "zig build -Doptimize=ReleaseSmall --prefix zig-out"
    );
    let b = build::plan(
        &at(Language::Zig, "/z"),
        &Request {
            out: Some("dist".into()),
            target: Some("x86_64-linux-musl".into()),
            extra: vec!["-Dfeature=on".into()],
            ..Request::default()
        },
    )
    .unwrap();
    assert_eq!(
        b.command_line(),
        "zig build -Doptimize=ReleaseSmall --prefix dist -Dtarget=x86_64-linux-musl -Dfeature=on"
    );

    let b = build::plan(
        &at(Language::CMake, "/c"),
        &Request {
            extra: vec!["-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF".into()],
            ..Request::default()
        },
    )
    .unwrap();
    assert_eq!(
        b.command_line(),
        "cmake -S . -B build-tardigrade -DCMAKE_BUILD_TYPE=MinSizeRel -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF && cmake --build build-tardigrade --config MinSizeRel"
    );
    assert_eq!(b.steps.len(), 2);

    for (language, bad) in [
        (Language::Zig, "-Doptimize=Debug"),
        (Language::Zig, "--release=fast"),
        (Language::Zig, "--prefix"),
        (Language::CMake, "-DCMAKE_BUILD_TYPE=Debug"),
        (Language::CMake, "-Bother"),
        (Language::CMake, "-S"),
    ] {
        let r = Request {
            extra: vec![bad.into()],
            ..Request::default()
        };
        let why = build::plan(&at(language, "/p"), &r).unwrap_err();
        assert!(why.contains("would take over"), "{bad}: {why}");
    }
}

#[test]
fn the_nearest_manifest_wins_and_cmake_comes_last_in_one_folder() {
    let dir = tempfile::tempdir().unwrap();
    // A Rust crate vendoring a C library with its own CMakeLists.txt.
    rust_project(dir.path(), false);
    write(&dir.path().join("CMakeLists.txt"), "project(top)\n");
    write(
        &dir.path().join("vendor/lib/CMakeLists.txt"),
        "project(lib)\n",
    );
    assert_eq!(
        project::detect(dir.path()).unwrap().language,
        Language::Rust
    );
    let lib = project::detect(&dir.path().join("vendor/lib")).unwrap();
    assert_eq!((lib.language, lib.name.as_str()), (Language::CMake, "lib"));
}

#[test]
fn zig_installs_nothing_and_says_why() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("build.zig"), "// a build\n");
    let p = project::detect(dir.path()).unwrap();
    assert_eq!(p.language, Language::Zig);
    let err = project::install(&p, &Tuning::default(), false).unwrap_err();
    assert!(err.contains("build.zig is a program"), "{err}");
    assert!(!Language::Zig.flags().is_empty());
    let snap = project::read(p).unwrap();
    assert_eq!((snap.flags, snap.preset), (None, None));
}

fn has(tool: &str, arg: &str) -> bool {
    std::process::Command::new(tool).arg(arg).output().is_ok()
}

/// A real zig build: `zig init`'s project, ReleaseSmall, smaller than Debug.
#[test]
fn a_real_zig_build_is_smaller() {
    if !has("zig", "version") {
        eprintln!("note: no zig; skipping");
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("demo");
    std::fs::create_dir_all(&dir).unwrap();
    let init = std::process::Command::new("zig")
        .arg("init")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(init.status.success());
    let p = project::detect(&dir).unwrap();
    assert_eq!((p.language, p.name.as_str()), (Language::Zig, "demo"));

    let debug = std::process::Command::new("zig")
        .args(["build", "--prefix", "debug-out"])
        .current_dir(dir.as_path())
        .output()
        .unwrap();
    assert!(debug.status.success());
    let debug_size = only_file(&dir.as_path().join("debug-out/bin"));

    let exes = build::run(&build::plan(&p, &Request::default()).unwrap()).unwrap();
    assert_eq!(exes.len(), 1, "{exes:?}");
    assert!(exes[0].starts_with(dir.canonicalize().unwrap().join("zig-out/bin")));
    let small = std::fs::metadata(&exes[0]).unwrap().len();
    assert!(
        small < debug_size,
        "{small} is not smaller than {debug_size}"
    );
    // Built again with nothing changed, it is still found.
    let again = build::run(&build::plan(&p, &Request::default()).unwrap()).unwrap();
    assert_eq!(again, exes);
}

fn folder(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

fn only_file(dir: &Path) -> u64 {
    let files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().collect();
    assert_eq!(files.len(), 1);
    files[0].metadata().unwrap().len()
}

/// A real CMake build: MinSizeRel with LTO, executables named by CMake's
/// File API (a static library beside it is not one of them).
#[test]
fn a_real_cmake_build_finds_its_executables() {
    if !has("cmake", "--version") || !has("c++", "--version") {
        eprintln!("note: no cmake or C++ compiler; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.16)\nproject(hello CXX)\nadd_executable(hello src/main.cpp)\nadd_executable(tool src/tool.cpp)\nadd_library(util STATIC src/util.cpp)\n",
    );
    write(
        &dir.path().join("src/main.cpp"),
        "#include <cstdio>\nint main() { std::puts(\"hi\"); }\n",
    );
    write(
        &dir.path().join("src/tool.cpp"),
        "int main() { return 0; }\n",
    );
    write(&dir.path().join("src/util.cpp"), "int u() { return 1; }\n");
    let p = project::detect(dir.path()).unwrap();
    assert_eq!((p.language, p.name.as_str()), (Language::CMake, "hello"));
    let b = build::plan(&p, &Request::default()).unwrap();
    let exes = build::run(&b).unwrap();
    let names: Vec<String> = exes.iter().map(|e| folder(e)).collect();
    assert!(
        names == ["hello", "tool"] || names == ["hello.exe", "tool.exe"],
        "{names:?}"
    );
    let out = std::process::Command::new(&exes[0]).output().unwrap();
    assert_eq!(out.stdout, b"hi\n");
    // Built again with nothing to do, the same executables are named.
    assert_eq!(build::run(&b).unwrap(), exes);
}
