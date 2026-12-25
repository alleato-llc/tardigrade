//! Cross-compiling targets, the nightly tier, plain builds and the size
//! report. The real builds run with go when it is installed.

use std::path::{Path, PathBuf};

use tardigrade_core::project::build::{self, Request};
use tardigrade_core::project::target::{self, Resolved};
use tardigrade_core::project::{self, compare, Language};

fn at(language: Language, root: &str) -> project::Project {
    project::Project {
        language,
        root: PathBuf::from(root),
        manifest: PathBuf::from(root).join(language.manifest()),
        name: "p".into(),
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn has(tool: &str, arg: &str) -> bool {
    std::process::Command::new(tool).arg(arg).output().is_ok()
}

#[test]
fn friendly_targets_are_spelled_for_each_tool() {
    let root = Path::new("/p");
    assert_eq!(
        target::resolve(Language::Rust, "linux-x64", root),
        Ok(Resolved::Rust("x86_64-unknown-linux-musl".into()))
    );
    assert_eq!(
        target::resolve(Language::Go, "windows-arm64", root),
        Ok(Resolved::Go {
            os: "windows".into(),
            arch: "arm64".into()
        })
    );
    assert_eq!(
        target::resolve(Language::Zig, "macos-x64", root),
        Ok(Resolved::Zig("x86_64-macos".into()))
    );
    // The tool's own spelling passes through.
    assert_eq!(
        target::resolve(Language::Rust, "riscv64gc-unknown-linux-gnu", root),
        Ok(Resolved::Rust("riscv64gc-unknown-linux-gnu".into()))
    );
    assert_eq!(
        target::resolve(Language::Go, "freebsd/amd64", root),
        Ok(Resolved::Go {
            os: "freebsd".into(),
            arch: "amd64".into()
        })
    );
    assert!(target::resolve(Language::Go, "amd64", root)
        .unwrap_err()
        .contains("GOOS/GOARCH"));
    assert!(target::resolve(Language::CMake, "linux-x64", root)
        .unwrap_err()
        .contains("toolchain file"));
    assert!(target::resolve(Language::CMake, "missing.cmake", root)
        .unwrap_err()
        .contains("is not a toolchain file"));
}

#[test]
fn targets_reach_each_build_command() {
    let with = |target: &str| Request {
        target: Some(target.into()),
        ..Request::default()
    };
    let rust = build::plan(&at(Language::Rust, "/r"), &with("linux-arm64")).unwrap();
    assert!(
        rust.command_line()
            .ends_with("--target aarch64-unknown-linux-musl"),
        "{}",
        rust.command_line()
    );
    let go = build::plan(&at(Language::Go, "/g"), &with("linux-x64")).unwrap();
    assert!(
        go.command_line()
            .starts_with("GOOS=linux GOARCH=amd64 go build -trimpath"),
        "{}",
        go.command_line()
    );
    assert_eq!(
        go.steps[0].env,
        [
            ("GOOS".into(), "linux".into()),
            ("GOARCH".into(), "amd64".into())
        ]
    );
    let zig = build::plan(&at(Language::Zig, "/z"), &with("windows-x64")).unwrap();
    assert!(zig.command_line().contains("-Dtarget=x86_64-windows-gnu"));

    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("cross.cmake"),
        "set(CMAKE_SYSTEM_NAME Linux)\n",
    );
    let mut c = at(Language::CMake, "/c");
    c.root = dir.path().to_path_buf();
    let cmake = build::plan(&c, &with("cross.cmake")).unwrap();
    assert!(cmake.command_line().contains(&format!(
        "--toolchain {}",
        dir.path().join("cross.cmake").display()
    )));

    for (language, bad) in [
        (Language::Rust, "--target=x"),
        (Language::Zig, "-Dtarget=x"),
        (Language::CMake, "-DCMAKE_TOOLCHAIN_FILE=x"),
    ] {
        let r = Request {
            extra: vec![bad.into()],
            ..Request::default()
        };
        assert!(build::plan(&at(language, "/p"), &r).is_err(), "{bad}");
    }
}

#[test]
fn the_nightly_tier_rebuilds_std_and_aborts() {
    let r = Request {
        nightly: true,
        target: Some("linux-x64".into()),
        ..Request::default()
    };
    let line = build::plan(&at(Language::Rust, "/r"), &r)
        .unwrap()
        .command_line();
    assert!(line.starts_with("cargo +nightly build --release"), "{line}");
    assert!(
        line.contains("profile.release.panic=\"abort\""),
        "abort is forced: {line}"
    );
    assert!(line.contains("-Z build-std=std,panic_abort"), "{line}");
    assert!(line.contains("-Cpanic=immediate-abort"), "{line}");
    assert!(
        line.ends_with("--target x86_64-unknown-linux-musl"),
        "{line}"
    );
    let go = Request {
        nightly: true,
        ..Request::default()
    };
    assert!(build::plan(&at(Language::Go, "/g"), &go)
        .unwrap_err()
        .contains("Rust"));
}

#[test]
fn plain_builds_drop_the_size_flags() {
    let plain = Request {
        plain: true,
        ..Request::default()
    };
    let line = |l| build::plan(&at(l, "/p"), &plain).unwrap().command_line();
    assert_eq!(
        line(Language::Rust),
        "cargo build --release --message-format=json-render-diagnostics"
    );
    assert_eq!(line(Language::Go), "go build -o bin/ ./...");
    assert!(line(Language::Zig).contains("-Doptimize=ReleaseFast --prefix zig-out-plain"));
    let cmake = line(Language::CMake);
    assert!(
        cmake.contains("build-tardigrade-plain -DCMAKE_BUILD_TYPE=Release && "),
        "{cmake}"
    );
    assert!(!cmake.contains("INTERPROCEDURAL"), "{cmake}");
}

#[test]
fn the_size_report_builds_each_setting_alone() {
    let mut r = Request {
        nightly: true,
        ..Request::default()
    };
    r.tuning.pick("panic", Some("abort")).unwrap();
    let labels: Vec<String> = compare::variants(&at(Language::Rust, "/r"), &r)
        .into_iter()
        .map(|(l, _)| l)
        .collect();
    assert_eq!(
        labels,
        [
            "plain",
            "opt-level = \"z\"",
            "lto = true",
            "codegen-units = 1",
            "strip = true",
            "panic = \"abort\"",
            "all",
            "nightly"
        ]
    );
    let go: Vec<String> = compare::variants(&at(Language::Go, "/g"), &Request::default())
        .into_iter()
        .map(|(l, _)| l)
        .collect();
    assert_eq!(go, ["plain", "all"]);
}

/// A real size report: Go, plain against -s -w, smaller with the flags.
#[test]
fn a_real_size_report() {
    if !has("go", "version") {
        eprintln!("note: no go; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("go.mod"),
        "module example.com/r\n\ngo 1.21\n",
    );
    write(
        &dir.path().join("main.go"),
        "package main\nimport \"fmt\"\nfunc main(){fmt.Println(\"hi\")}\n",
    );
    let p = project::detect(dir.path()).unwrap();
    let c = compare::compare(&p, &Request::default(), &|_| {}).unwrap();
    assert_eq!(c.rows.len(), 2);
    let (plain, tuned) = (c.rows[0].sizes[0].1, c.rows[1].sizes[0].1);
    assert!(tuned < plain, "{tuned} is not smaller than {plain}");
    let lines = tardigrade_core::report::comparison(&c);
    assert!(lines[1].starts_with("go build, no size flags"), "{lines:?}");
    assert!(lines[2].contains("%)"), "{lines:?}");
}

/// A real cross build: Go for Windows from wherever the tests run, with
/// every line of output handed to the log.
#[test]
fn a_real_cross_build() {
    if !has("go", "version") {
        eprintln!("note: no go; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("go.mod"),
        "module example.com/x\n\ngo 1.21\n",
    );
    write(&dir.path().join("main.go"), "package main\nfunc main(){}\n");
    let p = project::detect(dir.path()).unwrap();
    let r = Request {
        target: Some("windows-x64".into()),
        ..Request::default()
    };
    let lines = std::sync::Mutex::new(Vec::new());
    let exes = build::run_with(&build::plan(&p, &r).unwrap(), &|l| {
        lines.lock().unwrap().push(l.to_string())
    })
    .unwrap();
    assert_eq!(exes.len(), 1);
    assert_eq!(exes[0].extension().unwrap(), "exe", "{exes:?}");
    assert_eq!(
        &std::fs::read(&exes[0]).unwrap()[..2],
        b"MZ",
        "a Windows executable"
    );
    assert!(lines.lock().unwrap()[0].starts_with("$ GOOS=windows GOARCH=amd64 go build"));
}

/// A real nightly-tier build, against a stable one: the standard library
/// rebuilt for size. Runs only where a nightly toolchain with rust-src is
/// installed (it rebuilds std: about a minute).
#[test]
fn a_real_nightly_build_is_smaller_than_stable() {
    let nightly_src = std::process::Command::new("rustup")
        .args(["+nightly", "component", "list", "--installed"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("rust-src"));
    if !nightly_src {
        eprintln!("note: no nightly toolchain with rust-src; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir.path().join("Cargo.toml"),
        "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(
        &dir.path().join("src/main.rs"),
        "fn main() { println!(\"hi\"); }\n",
    );
    let p = project::detect(dir.path()).unwrap();
    let size = |r: &Request| {
        let exes = build::run_with(&build::plan(&p, r).unwrap(), &|_| {}).unwrap();
        assert_eq!(exes.len(), 1);
        (exes[0].clone(), std::fs::metadata(&exes[0]).unwrap().len())
    };
    let (_, stable) = size(&Request::default());
    let (exe, nightly) = size(&Request {
        nightly: true,
        ..Request::default()
    });
    assert!(
        nightly * 2 < stable,
        "nightly {nightly} is not well under stable {stable}"
    );
    // Built for this machine, so it runs here.
    let out = std::process::Command::new(&exe).output().unwrap();
    assert_eq!(out.stdout, b"hi\n");
}
