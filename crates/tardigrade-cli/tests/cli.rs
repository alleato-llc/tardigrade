//! The command line, by running the binary on projects made in a
//! temporary folder, and checking the files on disk.

use std::path::Path;
use std::process::{Command, Output};

fn tardigrade(args: &[&str], dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tardigrade"))
        .args(args)
        .current_dir(dir)
        // Never the user's settings.
        .env("TARDIGRADE_SETTINGS", dir.join("no-settings"))
        .output()
        .unwrap()
}

fn text(out: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn rust_project(dir: &Path) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"solo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() { println!(\"hi\"); }\n").unwrap();
}

#[test]
fn flags_status_install_and_remove() {
    let dir = tempfile::tempdir().unwrap();
    rust_project(dir.path());
    let manifest = dir.path().join("Cargo.toml");
    let original = std::fs::read_to_string(&manifest).unwrap();

    let out = tardigrade(&["flags", "status"], dir.path());
    let (stdout, _) = text(&out);
    assert!(out.status.success());
    assert!(stdout.starts_with("solo (Rust): "), "{stdout}");
    assert!(stdout.contains("opt-level: not set (Cargo's default)"));

    let out = tardigrade(
        &["flags", "install", "--dry-run", "--opt-level", "s"],
        dir.path(),
    );
    let (stdout, _) = text(&out);
    assert!(
        stdout.contains("+ opt-level = \"s\" # tardigrade: added"),
        "{stdout}"
    );
    assert!(stdout.ends_with("nothing was written.\n"));
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), original);

    let out = tardigrade(
        &["flags", "install", "--skip", "lto", "--panic-abort"],
        dir.path(),
    );
    assert!(out.status.success(), "{:?}", text(&out));
    let after = std::fs::read_to_string(&manifest).unwrap();
    assert!(after.contains("panic = \"abort\" # tardigrade: added"));
    assert!(!after.contains("lto"));
    let (stdout, _) = text(&tardigrade(&["flags", "status"], dir.path()));
    assert!(
        stdout.contains("panic = \"abort\"  (set by tardigrade)"),
        "{stdout}"
    );

    let out = tardigrade(&["flags", "remove"], dir.path());
    assert!(out.status.success());
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), original);
    let (stdout, _) = text(&tardigrade(&["flags", "remove"], dir.path()));
    assert!(stdout.contains("nothing to remove"));
}

#[test]
fn usage_errors_are_one_line() {
    let dir = tempfile::tempdir().unwrap();
    rust_project(dir.path());
    let out = tardigrade(&["flags", "install", "--opt-level", "9"], dir.path());
    assert!(!out.status.success());
    let (_, stderr) = text(&out);
    assert_eq!(stderr, "tardigrade: opt-level takes z, s, 3, not 9\n");

    let out = tardigrade(&["build", "--dry-run", "--", "--release"], dir.path());
    assert!(text(&out)
        .1
        .contains("would take over what tardigrade sets"));
    let out = tardigrade(
        &["build", "--upx", "--upx-level", "11", "--dry-run"],
        dir.path(),
    );
    assert!(text(&out).1.contains("is not a UPX level"));
}

#[test]
fn go_projects_build_with_flags_and_install_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("go.mod"),
        "module example.com/svc\n\ngo 1.21\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("main.go"), "package main\nfunc main(){}\n").unwrap();
    let (stdout, _) = text(&tardigrade(
        &["build", "--dry-run", "--ldflags", "-X main.v=1"],
        dir.path(),
    ));
    assert!(
        stdout.contains("go build -trimpath '-ldflags=-s -w -X main.v=1' -o "),
        "{stdout}"
    );
    let out = tardigrade(&["flags", "install"], dir.path());
    assert!(!out.status.success());
    assert!(text(&out).1.contains("Go keeps no build flags"));
    let out = tardigrade(&["build", "--opt-level", "s", "--dry-run"], dir.path());
    assert!(text(&out).1.contains("are Rust settings"));
}

/// The whole thing: build small, then pack. Where UPX's output runs (not
/// macOS), a Rust build packed and run; on macOS, the Apple silicon build
/// is refused before UPX, and a Go build for Linux is packed instead.
#[test]
fn build_and_pack_for_real() {
    let has = |p: &str, a: &str| Command::new(p).arg(a).output().is_ok();
    if !has("upx", "--version") {
        eprintln!("note: needs upx; skipping");
        return;
    }
    if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") && has("cargo", "--version") {
            let dir = tempfile::tempdir().unwrap();
            rust_project(dir.path());
            let out = tardigrade(&["build", "--upx", "--force-macos"], dir.path());
            let (stdout, stderr) = text(&out);
            assert!(!out.status.success());
            assert!(
                stdout.contains("Built 1 executable:"),
                "it builds: {stdout}"
            );
            assert!(
                stderr.contains("Apple silicon refuses to start"),
                "{stderr}"
            );
        }
        if !has("go", "version") {
            eprintln!("note: needs go to build for Linux; skipping the pack");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("go.mod"),
            "module example.com/hi\n\ngo 1.21\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("main.go"),
            "package main\nimport \"fmt\"\nfunc main(){fmt.Println(\"hi\")}\n",
        )
        .unwrap();
        let out = tardigrade(
            &[
                "build",
                "--target",
                "linux-x64",
                "--upx",
                "--upx-level",
                "1",
            ],
            dir.path(),
        );
        let (stdout, stderr) = text(&out);
        assert!(out.status.success(), "{stdout}\n{stderr}");
        assert!(stdout.contains("bin/hi: Packed: "), "{stdout}");
        assert!(
            stderr.contains("$ GOOS=linux GOARCH=amd64 go build"),
            "{stderr}"
        );
        return;
    }
    if !has("cargo", "--version") {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    rust_project(dir.path());
    let out = tardigrade(&["build", "--upx", "--upx-level", "1"], dir.path());
    let (stdout, stderr) = text(&out);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(stdout.contains(": Packed: "), "{stdout}");
    let run = Command::new(dir.path().join("target/release/solo"))
        .output()
        .unwrap();
    assert_eq!(run.stdout, b"hi\n", "the packed program still runs");
}

#[test]
fn targets_nightly_and_the_size_report_on_a_dry_run() {
    let dir = tempfile::tempdir().unwrap();
    rust_project(dir.path());
    let (stdout, _) = text(&tardigrade(
        &["build", "--dry-run", "--target", "linux-arm64"],
        dir.path(),
    ));
    assert!(
        stdout.contains("--target aarch64-unknown-linux-musl"),
        "{stdout}"
    );
    let (stdout, _) = text(&tardigrade(
        &["build", "--dry-run", "--nightly", "--target", "linux-x64"],
        dir.path(),
    ));
    assert!(stdout.contains("cargo +nightly build"), "{stdout}");
    assert!(stdout.contains("-Z build-std=std,panic_abort"), "{stdout}");
    let (stdout, _) = text(&tardigrade(
        &[
            "build",
            "--dry-run",
            "--compare",
            "--skip",
            "lto",
            "--skip",
            "strip",
        ],
        dir.path(),
    ));
    let headings: Vec<&str> = stdout.lines().filter(|l| l.starts_with("# ")).collect();
    assert_eq!(
        headings,
        [
            "# plain",
            "# opt-level = \"z\"",
            "# codegen-units = 1",
            "# all"
        ]
    );
    let out = tardigrade(&["build", "--compare", "--upx"], dir.path());
    assert!(text(&out).1.contains("--compare reports sizes"));
}

/// A real size report through the command line. Needs go.
#[test]
fn a_size_report_for_real() {
    if Command::new("go").arg("version").output().is_err() {
        eprintln!("note: needs go; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("go.mod"),
        "module example.com/r\n\ngo 1.21\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.go"),
        "package main\nimport \"fmt\"\nfunc main(){fmt.Println(\"hi\")}\n",
    )
    .unwrap();
    let out = tardigrade(&["build", "--compare"], dir.path());
    let (stdout, stderr) = text(&out);
    assert!(out.status.success(), "{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{stdout}");
    assert!(lines[0].trim() == "r", "{stdout}");
    assert!(lines[1].starts_with("go build, no size flags"));
    assert!(
        lines[2].starts_with("-trimpath -ldflags=\"-s -w\"") && lines[2].contains("%)"),
        "{stdout}"
    );
}

#[test]
fn zig_and_cmake_projects_build_with_their_flags() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("build.zig"), "// a build\n").unwrap();
    let (stdout, _) = text(&tardigrade(&["build", "--dry-run"], dir.path()));
    assert!(
        stdout.contains("&& zig build -Doptimize=ReleaseSmall --prefix "),
        "{stdout}"
    );
    let (stdout, _) = text(&tardigrade(&["flags", "status"], dir.path()));
    assert!(
        stdout.contains("build.zig is a program, not settings"),
        "{stdout}"
    );
    assert!(stdout.contains("-Doptimize=ReleaseSmall"));
    let out = tardigrade(&["build", "--ldflags", "-X a=b", "--dry-run"], dir.path());
    assert!(text(&out)
        .1
        .contains("are Go settings; this is a Zig project"));

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("CMakeLists.txt"), "project(tool C)\n").unwrap();
    let (stdout, _) = text(&tardigrade(
        &["build", "--dry-run", "--out", "out"],
        dir.path(),
    ));
    assert!(
        stdout.contains("cmake -S . -B out -DCMAKE_BUILD_TYPE=MinSizeRel"),
        "{stdout}"
    );
    assert!(stdout.contains(" && cmake --build "), "{stdout}");
    // CMake's settings are a preset, installed and removed exactly.
    let (stdout, _) = text(&tardigrade(&["flags", "install"], dir.path()));
    assert!(
        stdout.contains("Installed the tardigrade-min-size preset in CMakePresets.json."),
        "{stdout}"
    );
    assert!(stdout.contains("cmake --preset tardigrade-min-size"));
    let (stdout, _) = text(&tardigrade(&["flags", "status"], dir.path()));
    assert!(
        stdout.contains("the tardigrade-min-size preset is installed"),
        "{stdout}"
    );
    let (stdout, _) = text(&tardigrade(&["flags", "remove"], dir.path()));
    assert!(
        stdout.contains("Removed CMakePresets.json: tardigrade had made it"),
        "{stdout}"
    );
    assert!(!dir.path().join("CMakePresets.json").exists());
}

/// A real CMake build through the command line. Needs cmake and a C compiler.
#[test]
fn a_cmake_build_for_real() {
    let has = |p: &str| Command::new(p).arg("--version").output().is_ok();
    if !has("cmake") || !has("cc") {
        eprintln!("note: needs cmake and a C compiler; skipping");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.16)\nproject(tool C)\nadd_executable(tool main.c)\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.c"),
        "#include <stdio.h>\nint main(void) { puts(\"hi\"); return 0; }\n",
    )
    .unwrap();
    let out = tardigrade(&["build"], dir.path());
    let (stdout, stderr) = text(&out);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.starts_with("Built 1 executable:\n  build-tardigrade/tool  "),
        "{stdout}"
    );
    assert!(
        stderr.contains("-- Build files have been written to"),
        "the tools' progress goes to stderr"
    );
}
