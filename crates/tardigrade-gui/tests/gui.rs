//! The window without a window: whole sessions through `App::step`, with
//! the dialogs answered by a script and UPX's answers made up per job, and
//! the real widget tree clicked and typed into through iced's headless
//! simulator. (The core's own tests run the real UPX.)

mod support;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;

use iced::Size;
use rime::testing::Harness;
use tardigrade_core::{Job, Level, Mode, Outcome, Output, Switch, Upx};
use tardigrade_gui::{ids, view, App, Dialogs, Effect, Message, State, Tone, Tool};

/// Answers the dialogs from queues.
#[derive(Clone, Default)]
struct Script {
    files: Rc<RefCell<VecDeque<Vec<PathBuf>>>>,
    folders: Rc<RefCell<VecDeque<Option<PathBuf>>>>,
    projects: Rc<RefCell<VecDeque<Option<PathBuf>>>>,
}

impl Dialogs for Script {
    fn files(&self) -> Vec<PathBuf> {
        self.files
            .borrow_mut()
            .pop_front()
            .expect("an unexpected Add files dialog")
    }
    fn folder(&self) -> Option<PathBuf> {
        self.folders
            .borrow_mut()
            .pop_front()
            .expect("an unexpected folder dialog")
    }
    fn program(&self) -> Option<PathBuf> {
        panic!("an unexpected program dialog")
    }
    fn project(&self) -> Option<PathBuf> {
        self.projects
            .borrow_mut()
            .pop_front()
            .expect("an unexpected project dialog")
    }
}

/// What the made-up UPX answers for a job.
type Answer = Box<dyn Fn(&Job) -> Outcome>;

struct Session {
    app: App,
    dialogs: Script,
    dir: tempfile::TempDir,
    copied: Vec<String>,
    /// The jobs run, in order.
    ran: Vec<Job>,
    /// Runs held back, to answer later (to stop in the middle of a batch).
    held: Vec<(usize, Job)>,
    hold: bool,
    answer: Answer,
    /// What looking for UPX finds.
    upx: Result<Upx, String>,
}

/// UPX packing everything to 40%.
fn packs(job: &Job) -> Outcome {
    let name = job.file.to_string_lossy().into_owned();
    Outcome::read(
        &job.file,
        Some(0),
        &format!("   1000000 ->    400000   40.00%   linux/amd64   {name}\n\nPacked 1 file.\n"),
    )
}

impl Session {
    fn new() -> Session {
        let dir = tempfile::tempdir().unwrap();
        for name in ["app", "tool.exe", "lib.so"] {
            std::fs::write(dir.path().join(name), b"a program").unwrap();
        }
        std::fs::create_dir(dir.path().join("out")).unwrap();
        let dialogs = Script::default();
        let app = App::new(
            Box::new(dialogs.clone()),
            Some(dir.path().join("settings")),
            Vec::new(),
        );
        let mut s = Session {
            app,
            dialogs,
            dir,
            copied: Vec::new(),
            ran: Vec::new(),
            held: Vec::new(),
            hold: false,
            answer: Box::new(packs),
            upx: Ok(Upx {
                path: PathBuf::from("/fake/upx"),
                version: "5.3.1".into(),
            }),
        };
        let boot = s.app.boot();
        s.effects(boot);
        // Most sessions are about packing; the flags sessions switch back.
        s.send(Message::Tool(Tool::Pack));
        s
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Apply a message and what it leads to, as the host would.
    fn send(&mut self, message: Message) {
        let effects = self.app.step(message);
        self.effects(effects);
    }

    fn effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Copy(text) => self.copied.push(text),
                Effect::Open(dir) => {
                    self.send(Message::Opened(tardigrade_core::project::snapshot(&dir)))
                }
                Effect::Build(b) => {
                    let lines = std::sync::Mutex::new(Vec::new());
                    let result = tardigrade_core::project::build::run_with(&b, &|l| {
                        lines.lock().unwrap().push(l.to_string())
                    });
                    for line in lines.into_inner().unwrap() {
                        self.send(Message::BuildLog(line));
                    }
                    self.send(Message::Built(tardigrade_gui::app::measured(result)));
                }
                Effect::Flags {
                    action,
                    project,
                    tuning,
                } => self.send(Message::FlagsDone(
                    action,
                    tardigrade_gui::app::flags_work(action, project, tuning),
                )),
                Effect::Find(_) => {
                    let found = self.upx.clone();
                    self.send(Message::Found(found));
                }
                Effect::Run { index, job, .. } => {
                    self.ran.push(job.clone());
                    if self.hold {
                        self.held.push((index, job));
                    } else {
                        let outcome = (self.answer)(&job);
                        self.send(Message::Finished(index, outcome));
                    }
                }
            }
        }
    }

    /// Answer the held runs, in order.
    fn release(&mut self) {
        self.hold = false;
        while !self.held.is_empty() {
            let (index, job) = self.held.remove(0);
            let outcome = (self.answer)(&job);
            self.send(Message::Finished(index, outcome));
        }
    }

    /// Add files through the dialog, as a user would.
    fn add(&mut self, names: &[&str]) {
        let paths = names.iter().map(|n| self.path(n)).collect();
        self.dialogs.files.borrow_mut().push_back(paths);
        self.click("Add files…");
    }

    fn notice(&self) -> String {
        self.app
            .notice()
            .map(|(_, l)| l.join("\n"))
            .unwrap_or_default()
    }

    fn command(&self) -> Result<Vec<String>, String> {
        self.app.plan().clone().map(|jobs| {
            jobs.iter()
                .map(|j| j.command_line(&self.app.program_shown()))
                .collect()
        })
    }
}

// --- the real widget tree, headless ---------------------------------------

impl Harness for Session {
    type Message = Message;

    fn view(&self) -> iced::Element<'_, Message> {
        view::view(&self.app)
    }

    fn send(&mut self, message: Message) {
        Session::send(self, message);
    }

    /// Tall and wide enough that every control is on screen.
    fn size(&self) -> Size {
        Size::new(1400.0, 1300.0)
    }
}

fn arg_line(s: &Session, name: &str, flags: &str) -> String {
    let file = s.path(name).display().to_string();
    let file = tardigrade_core::words::quote(&file);
    if flags.is_empty() {
        format!("upx -- {file}")
    } else {
        format!("upx {flags} -- {file}")
    }
}

// --- sessions -------------------------------------------------------------

#[test]
fn starts_empty_then_adds_files_and_shows_the_command() {
    let mut s = Session::new();
    assert!(s.shows("Pack, unpack, test and inspect executables with UPX."));
    assert!(s.shows("UPX 5.3.1 · /fake/upx"), "the status bar names UPX");
    s.add(&["app", "tool.exe"]);
    for label in ["Files · 2 files", "Compress 2 files", "Command"] {
        assert!(s.shows(label), "{label:?} is not shown");
    }
    let names: Vec<String> = s
        .app
        .files()
        .iter()
        .map(|e| view::row_cells(e)[0].clone())
        .collect();
    assert_eq!(names, ["app", "tool.exe"], "only names, never folders");
    // The default keeps a backup.
    assert_eq!(
        s.command().unwrap(),
        [arg_line(&s, "app", "-k"), arg_line(&s, "tool.exe", "-k")]
    );
    assert!(s.shows("and 1 more like it, one run per file."));

    // Adding a file again, or dropping it, does not list it twice.
    s.send(Message::Dropped(s.path("app")));
    s.send(Message::Dropped(s.path("lib.so")));
    assert_eq!(s.app.files().len(), 3);
    assert_eq!(s.app.current().unwrap().name(), "lib.so");

    s.click("Copy");
    assert_eq!(s.copied.len(), 1);
    assert_eq!(s.copied[0].lines().count(), 3);

    s.click("Remove");
    assert_eq!(s.app.files().len(), 2);
    s.click("Clear");
    assert!(s.app.files().is_empty());
}

#[test]
fn choices_change_the_command() {
    let mut s = Session::new();
    s.add(&["app"]);
    s.send(Message::Level(Level::Best));
    s.send(Message::Method(tardigrade_core::Method::Lzma));
    s.click("In place");
    assert_eq!(s.command().unwrap(), [arg_line(&s, "app", "--best --lzma")]);
    assert!(s.shows("Slow: this can take minutes on a large program."));
    assert!(s.shows("Replaces each file. There is no copy of the original."));

    s.click("Advanced");
    s.click(Switch::ForceMacos.label());
    s.click(Switch::NoTime.label());
    assert_eq!(
        s.command().unwrap(),
        [arg_line(&s, "app", "--best --lzma --no-time --force-macos")]
    );
    s.click(Switch::NoTime.label());
    s.type_in(ids::KEEP, "3,4");
    assert_eq!(
        s.command().unwrap(),
        [arg_line(
            &s,
            "app",
            "--best --lzma --force-macos --keep-resource=3,4"
        )]
    );

    s.click("Basic");
    s.type_in(ids::EXTRA, "--no-env");
    assert!(s.command().unwrap()[0].contains("--keep-resource=3,4 --no-env -- "));

    // Unpacking keeps only what applies to it.
    s.click("Decompress");
    assert_eq!(s.command().unwrap(), [arg_line(&s, "app", "-d --no-env")]);
    s.click("Test");
    assert!(s.shows("Checks that each packed file unpacks correctly. Nothing is written."));
    assert!(s.shows("Test 1 file"));
    assert_eq!(s.command().unwrap(), [arg_line(&s, "app", "-t --no-env")]);
}

#[test]
fn a_request_that_cannot_run_says_why_and_run_is_off() {
    let mut s = Session::new();
    s.add(&["app"]);
    s.click("Copy to folder");
    let why = "Choose a folder for the copies.";
    assert_eq!(s.command(), Err(why.into()));
    assert!(s.shows(why));
    assert!(!s.app.can_run());
    s.click_does_nothing("Compress 1 file");

    // The folder dialog fills it in.
    s.dialogs
        .folders
        .borrow_mut()
        .push_back(Some(s.path("out")));
    s.click("Choose…");
    let copy = s.path("out").join("app");
    assert!(s.command().unwrap()[0].contains(&format!("-o {}", copy.display())));

    // A copy already there needs consent.
    std::fs::write(&copy, b"old").unwrap();
    s.send(Message::Extra(String::new()));
    assert!(s.command().unwrap_err().contains("already exists"));
    s.send(Message::Switch(Switch::ForceOverwrite));
    assert!(s.command().is_ok());

    // Extra arguments are options only.
    s.send(Message::Extra("-o elsewhere".into()));
    assert!(s
        .command()
        .unwrap_err()
        .contains("Choose where the result goes with Output"));
    s.send(Message::Extra("'unclosed".into()));
    assert!(s.command().unwrap_err().contains("not closed"));
}

#[test]
fn a_run_goes_file_by_file_and_reports() {
    let mut s = Session::new();
    s.add(&["app", "tool.exe", "lib.so"]);
    s.answer = Box::new(|job: &Job| {
        let name = job.file.file_name().unwrap().to_string_lossy().into_owned();
        match name.as_str() {
            "tool.exe" => Outcome::read(
                &job.file,
                Some(1),
                &format!("upx: {}: NotCompressibleException\n", job.file.display()),
            ),
            "lib.so" => Outcome::read(
                &job.file,
                Some(1),
                &format!(
                    "upx: {}: CantPackException: macOS is currently not supported (try --force-macos)\n",
                    job.file.display()
                ),
            ),
            _ => packs(job),
        }
    });
    s.click("Compress 3 files");
    assert_eq!(s.ran.len(), 3);
    assert!(!s.app.running());
    assert_eq!(
        s.notice(),
        "Finished 3 files: 1 packed, 1 unchanged, 1 failed. 600.0 KB smaller in all."
    );
    assert_eq!(s.app.notice().unwrap().0, Tone::Error);

    let rows: Vec<[String; 6]> = s.app.files().iter().map(view::row_cells).collect();
    assert_eq!(
        rows[0],
        [
            "app",
            "Done",
            "1,000,000",
            "400,000",
            "40.0%",
            "linux/amd64"
        ]
        .map(String::from)
    );
    assert_eq!(rows[1][1], "Unchanged");
    assert_eq!(rows[2][1], "Failed");

    // The table draws its own rows; selecting one is its message.
    s.send(Message::Select(0));
    assert!(
        s.shows("Packed: 1,000,000 to 400,000 bytes (40.0% of the original, 600.0 KB smaller).")
    );
    s.click("Copy log");
    assert!(s.copied.last().unwrap().contains("Packed 1 file."));

    s.send(Message::Select(2));
    assert!(s.shows("macOS is currently not supported (try --force-macos)"));
    assert!(s.shows(
        tardigrade_core::report::hint(s.app.current().unwrap().outcome().unwrap().1).unwrap()
    ));
}

#[test]
fn stop_waits_for_the_current_file_and_runs_no_more() {
    let mut s = Session::new();
    s.add(&["app", "tool.exe"]);
    s.hold = true;
    s.click("Compress 2 files");
    assert!(s.app.running());
    assert_eq!(s.app.files()[0].state, State::Running);
    assert_eq!(s.app.files()[1].state, State::Queued);
    // While running, the list stays as it is.
    s.send(Message::Clear);
    assert_eq!(s.app.files().len(), 2);

    s.click("Stop");
    assert!(s.app.stopping());
    assert!(s.shows("Stopping…"));
    s.release();
    assert_eq!(s.ran.len(), 1, "the second file never ran");
    assert!(!s.app.running());
    assert_eq!(s.app.files()[1].state, State::Waiting);
    assert_eq!(
        s.notice(),
        "Stopped after 1 file: 1 packed. 600.0 KB smaller in all."
    );
}

#[test]
fn without_upx_nothing_runs_and_the_settings_choose_it() {
    let mut s = Session::new();
    s.upx = Err("UPX was not found.".into());
    s.send(Message::ApplyUpx);
    assert!(s.shows("UPX was not found."));
    assert!(s.shows("UPX not found: choose it in Settings"));
    s.add(&["app"]);
    assert!(!s.app.can_run());

    s.click("Settings");
    assert!(s.shows("The UPX program"));
    s.send(Message::UpxInput("/opt/upx/upx".into()));
    s.upx = Ok(Upx {
        path: PathBuf::from("/opt/upx/upx"),
        version: "4.2.4".into(),
    });
    s.click("Use");
    assert!(s.shows("Using UPX 4.2.4 at /opt/upx/upx."));
    assert!(s.app.can_run());
    // The chosen program is kept, and is what the command shows.
    let saved = tardigrade_core::settings::load(&s.path("settings")).unwrap();
    assert_eq!(saved.upx, Some(PathBuf::from("/opt/upx/upx")));
    assert!(s.command().unwrap()[0].starts_with("/opt/upx/upx -k -- "));

    s.click("Appearance");
    s.click("Dark");
    assert!(s.app.palette().is_dark());
}

#[test]
fn modes_that_read_only_have_no_output_choice() {
    let mut s = Session::new();
    s.add(&["app"]);
    s.send(Message::Output(Output::Folder));
    for mode in [Mode::List, Mode::Info] {
        s.send(Message::Mode(mode));
        assert!(!s.shows("Copy to folder"), "{mode:?} shows an output");
        assert!(s.command().is_ok(), "{mode:?} ignores the folder");
    }
}

// --- release flags ----------------------------------------------------------

const MANIFEST: &str = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[profile.release]\nopt-level = 3 # fast\n";

fn flags_session() -> (Session, PathBuf) {
    let mut s = Session::new();
    let project = s.path("demo");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("Cargo.toml"), MANIFEST).unwrap();
    std::fs::write(project.join("src/main.rs"), "fn main() {}\n").unwrap();
    s.click("Release flags");
    (s, project)
}

#[test]
fn opens_a_project_and_installs_then_removes_its_flags() {
    let (mut s, project) = flags_session();
    assert!(s.shows("Small binaries: tune a project's release flags, then pack it with UPX."));
    s.dialogs
        .projects
        .borrow_mut()
        .push_back(Some(project.join("src")));
    s.click("Open project…");
    for label in [
        "demo",
        "Rust",
        "Cargo.toml in demo",
        "After Install",
        "Settings to install",
        "No settings from tardigrade",
    ] {
        assert!(s.shows(label), "{label:?} is not shown");
    }
    // Remove has nothing to remove yet.
    s.click_does_nothing("Remove flags");

    // Abort on panic is off until chosen; choosing it shows in the preview.
    s.click("Abort on panic");
    let preview = s.app.flags_preview().unwrap().clone().unwrap();
    assert!(
        preview.contains("panic = \"abort\" # tardigrade: added"),
        "{preview}"
    );
    assert!(
        preview.contains("opt-level = \"z\" # tardigrade: was 3 # fast"),
        "{preview}"
    );
    s.click("thin");
    assert!(s
        .app
        .flags_preview()
        .unwrap()
        .clone()
        .unwrap()
        .contains("lto = \"thin\""));
    assert!(s
        .app
        .build()
        .unwrap()
        .clone()
        .unwrap()
        .command_line()
        .contains("profile.release.panic=\"abort\""));

    s.click("Install flags");
    let written = std::fs::read_to_string(project.join("Cargo.toml")).unwrap();
    assert!(
        written.contains("panic = \"abort\" # tardigrade: added"),
        "{written}"
    );
    assert!(
        s.notice().starts_with("Installed in Cargo.toml."),
        "{}",
        s.notice()
    );
    assert!(s.shows("5 settings from tardigrade"));
    assert!(s.shows("Cargo.toml already has these settings."));
    s.click_does_nothing("Install flags");

    s.click("Remove flags");
    assert_eq!(
        std::fs::read_to_string(project.join("Cargo.toml")).unwrap(),
        MANIFEST
    );
    assert!(s.notice().starts_with("Removed tardigrade's settings"));

    s.click("Copy");
    assert!(s
        .copied
        .last()
        .unwrap()
        .starts_with("cargo build --release"));
}

#[test]
fn a_go_project_shows_its_build_and_installs_nothing() {
    let (mut s, _) = flags_session();
    let module = s.path("svc");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("go.mod"), "module example.com/svc\n").unwrap();
    // Dropping a folder on the window opens it in this tool.
    s.send(Message::Dropped(module));
    assert!(s.shows("Go"));
    assert!(s.shows("-ldflags=-s -w"));
    assert!(!s.shows("Install flags"));
    assert!(s
        .app
        .build()
        .unwrap()
        .clone()
        .unwrap()
        .command_line()
        .starts_with("go build -trimpath"));
}

#[test]
fn a_folder_outside_any_project_says_why() {
    let (mut s, _) = flags_session();
    let lone = tempfile::tempdir().unwrap();
    s.send(Message::Dropped(lone.path().to_path_buf()));
    match s.app.project() {
        Some(Err(why)) => assert!(why.contains("no Cargo.toml, go.mod"), "{why}"),
        // The temporary folder may sit inside a project on some machines.
        other => eprintln!("note: {other:?}"),
    }
}

#[test]
fn a_cmake_project_shows_its_flags_and_build() {
    let (mut s, _) = flags_session();
    let c = s.path("cproj");
    std::fs::create_dir_all(&c).unwrap();
    std::fs::write(c.join("CMakeLists.txt"), "project(widget C)\n").unwrap();
    s.send(Message::Dropped(c));
    for label in [
        "widget",
        "CMake",
        "CMake build flags",
        "-DCMAKE_BUILD_TYPE=MinSizeRel",
        "CMakePresets.json",
        "not installed",
    ] {
        assert!(s.shows(label), "{label:?} is not shown");
    }
    assert!(
        !s.shows("Install flags"),
        "CMake installs a preset, not flags"
    );
    let line = s.app.build().unwrap().clone().unwrap().command_line();
    assert!(
        line.starts_with("cmake -S . -B ") && line.contains(" && cmake --build "),
        "{line}"
    );
}

#[test]
fn a_cmake_preset_is_installed_and_removed() {
    let (mut s, _) = flags_session();
    let c = s.path("cpre");
    std::fs::create_dir_all(&c).unwrap();
    std::fs::write(c.join("CMakeLists.txt"), "project(pre C)\n").unwrap();
    s.send(Message::Dropped(c.clone()));
    s.click_does_nothing("Remove preset");
    s.click("Install preset");
    let file = std::fs::read_to_string(c.join("CMakePresets.json")).unwrap();
    assert!(file.contains("\"name\": \"tardigrade-min-size\""), "{file}");
    assert!(
        s.notice().contains("cmake --preset tardigrade-min-size"),
        "{}",
        s.notice()
    );
    assert!(s.shows("installed"));
    s.click_does_nothing("Install preset");
    s.click("Remove preset");
    assert!(
        !c.join("CMakePresets.json").exists(),
        "tardigrade made it, so it goes"
    );
}

#[test]
fn the_target_and_nightly_choices_reach_the_build() {
    let (mut s, project) = flags_session();
    s.send(Message::Dropped(project));
    assert!(s.shows("Build for"));
    assert_eq!(s.app.target(), None, "this machine until chosen");
    s.send(Message::Target(Some("linux-x64".into())));
    let line = s.app.build().unwrap().clone().unwrap().command_line();
    assert!(
        line.ends_with("--target x86_64-unknown-linux-musl"),
        "{line}"
    );
    s.click("Rebuild the standard library for size (nightly)");
    let line = s.app.build().unwrap().clone().unwrap().command_line();
    assert!(
        line.starts_with("cargo +nightly build") && line.contains("build-std"),
        "{line}"
    );
    assert!(s.shows("Needs a nightly toolchain with rust-src. Panics abort at once, with no message, and the result is often several times smaller."));
}

/// A real build from the window: Go for Linux, its log as it runs, then
/// the executable handed to the UPX tool. Needs go.
#[test]
fn build_shows_its_log_and_hands_the_result_to_upx() {
    if std::process::Command::new("go")
        .arg("version")
        .output()
        .is_err()
    {
        eprintln!("note: needs go; skipping");
        return;
    }
    let (mut s, _) = flags_session();
    let module = s.path("hi");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(module.join("go.mod"), "module example.com/hi\n\ngo 1.21\n").unwrap();
    std::fs::write(module.join("main.go"), "package main\nfunc main(){}\n").unwrap();
    s.send(Message::Dropped(module.clone()));
    s.send(Message::Target(Some("linux-x64".into())));
    s.click("Build now");
    assert!(!s.app.building());
    assert!(
        s.app.build_log()[0].starts_with("$ GOOS=linux GOARCH=amd64 go build"),
        "{:?}",
        s.app.build_log()
    );
    assert_eq!(s.notice(), "Built 1 executable.");
    let built = s.app.built().unwrap().clone().unwrap();
    let module = module.canonicalize().unwrap();
    assert_eq!(built[0].0, module.join("bin/hi"));
    assert!(built[0].1 > 0);
    assert!(s.shows("Last build"));
    s.click("Pack with UPX");
    assert_eq!(s.app.tool(), Tool::Pack);
    assert_eq!(s.app.files().len(), 1);
    assert_eq!(s.app.files()[0].path, module.join("bin/hi"));
    assert_eq!(
        s.app.options().output,
        Output::InPlace,
        "a build makes it again"
    );
}

#[test]
fn a_failed_build_says_why() {
    if std::process::Command::new("go")
        .arg("version")
        .output()
        .is_err()
    {
        return;
    }
    let (mut s, _) = flags_session();
    let module = s.path("broken");
    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(
        module.join("go.mod"),
        "module example.com/broken\n\ngo 1.21\n",
    )
    .unwrap();
    std::fs::write(module.join("main.go"), "package main\nfunc main( {}\n").unwrap();
    s.send(Message::Dropped(module));
    s.click("Build now");
    assert!(
        s.notice().starts_with("go failed (exit status"),
        "{}",
        s.notice()
    );
    assert!(
        s.app.build_log().iter().any(|l| l.contains("main.go")),
        "the compiler's words are in the log"
    );
    assert!(!s.shows("Pack with UPX"));
}
