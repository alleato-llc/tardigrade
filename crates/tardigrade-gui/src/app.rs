//! The window's state and behaviour: [`App::step`] takes a [`Message`] and
//! returns the [`Effect`]s to run, and does nothing else. No window, no
//! executor, no dialog, no build tool and no UPX is needed to drive it, so
//! the tests run whole sessions through it.
//!
//! The window has two tools ([`Tool`]): a project's release flags, and
//! packing with UPX. Every rule is `tardigrade-core`'s: which settings a
//! manifest holds and what installing or removing them writes
//! (`project`), what the UPX options mean (`Options::args`), whether a run
//! can happen and what it will run (`plan`), how UPX's output reads
//! (`Outcome`), and every sentence about any of it (`report`). The window
//! holds the choices and shows the answers.

use std::path::{Path, PathBuf};

use rime::theme::{Palette, MACOS_DARK, MACOS_LIGHT};
use tardigrade_core::project::build::{self, Request};
use tardigrade_core::project::rust::{self, Tuning};
use tardigrade_core::project::{Change, Language, Project, Snapshot};
use tardigrade_core::storage::Disk;
use tardigrade_core::{
    plan, report, settings, Icons, Job, Level, Method, Mode, Options, Outcome, Output, Overlay,
    Switch, Tri, Upx,
};

/// The native dialogs, which a real run answers and the tests script.
pub trait Dialogs {
    /// Programs to add; none if cancelled.
    fn files(&self) -> Vec<PathBuf>;
    /// A folder for copies; none if cancelled.
    fn folder(&self) -> Option<PathBuf>;
    /// The UPX program; none if cancelled.
    fn program(&self) -> Option<PathBuf>;
    /// A project folder; none if cancelled.
    fn project(&self) -> Option<PathBuf>;
}

/// The two halves of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// A project's release flags: see them, install them, remove them.
    Flags,
    /// Packing executables with UPX.
    Pack,
}

/// What to do to a project's flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlagAction {
    /// Write the chosen settings in.
    Install,
    /// Take tardigrade's settings out.
    Remove,
}

/// Light, dark, or as the system is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    /// Follow the system.
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// The two pages of the options pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pane {
    /// Level, method, output, overlay, extra arguments.
    Basic,
    /// Every switch, and the Windows settings.
    Advanced,
}

/// How a notice reads: rime's tones; tardigrade uses `Info` and `Error`.
pub use rime::widgets::Tone;

/// Where one file is.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// Not part of a run.
    Waiting,
    /// In the running batch, not started.
    Queued,
    /// UPX is working on it.
    Running,
    /// UPX finished with it, in this mode.
    Finished(Mode, Outcome),
}

/// One file in the list.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Where it is.
    pub path: PathBuf,
    /// Where it is in a run.
    pub state: State,
}

impl Entry {
    /// Its file name, never its folder.
    pub fn name(&self) -> String {
        name(&self.path)
    }

    /// Its outcome, if UPX finished with it.
    pub fn outcome(&self) -> Option<(Mode, &Outcome)> {
        match &self.state {
            State::Finished(mode, outcome) => Some((*mode, outcome)),
            _ => None,
        }
    }
}

/// A run in progress.
#[derive(Clone, Debug)]
struct Run {
    mode: Mode,
    /// The file each job is for, by index, and the job.
    jobs: Vec<(usize, Job)>,
    /// The job UPX is on.
    current: usize,
    /// Stop after the current job.
    stop: bool,
}

/// Everything the window can be told.
#[derive(Clone, Debug)]
pub enum Message {
    /// Show this tool.
    Tool(Tool),
    /// Show the project dialog.
    OpenProject,
    /// A project was read, or could not be.
    Opened(Result<Snapshot, String>),
    /// Read the project's manifest again.
    Reload,
    /// Turn a release setting (by index in `rust::KNOBS`) on or off.
    Knob(usize),
    /// Choose a release setting's value (knob, choice).
    KnobChoice(usize, usize),
    /// Install or remove the flags.
    Flags(FlagAction),
    /// Installing or removing finished: what changed, and the project
    /// read again; or why not.
    FlagsDone(FlagAction, Result<(Change, Snapshot), String>),
    /// Copy the build command.
    CopyBuild,
    /// Build for this platform (a name from `target::PLATFORMS`); none for
    /// this machine.
    Target(Option<String>),
    /// Rust: turn the nightly tier on or off.
    Nightly(bool),
    /// Build the project.
    Build,
    /// A line the build printed.
    BuildLog(String),
    /// The build finished: the executables and their sizes in bytes, or
    /// why not.
    Built(Result<Vec<(PathBuf, u64)>, String>),
    /// Put the built executables on the UPX list and show it.
    PackBuilt,
    /// Show the Add files dialog.
    AddFiles,
    /// A file was dropped on the window.
    Dropped(PathBuf),
    /// Take the selected file off the list.
    Remove,
    /// Empty the list.
    Clear,
    /// Select this file.
    Select(usize),
    /// The file table was scrolled to this offset.
    Scroll(f32),
    /// Choose what to do.
    Mode(Mode),
    /// Show this page of options.
    Pane(Pane),
    /// Choose the level.
    Level(Level),
    /// Choose the method.
    Method(Method),
    /// Choose the overlay handling.
    Overlay(Overlay),
    /// Choose where the result goes.
    Output(Output),
    /// The copies' folder was typed.
    Folder(String),
    /// Show the folder dialog.
    BrowseFolder,
    /// Flip a switch.
    Switch(Switch),
    /// Windows: compress exports.
    Exports(Tri),
    /// Windows: strip relocations.
    Relocs(Tri),
    /// Windows: which icons.
    Icons(Icons),
    /// Windows: resources to keep.
    KeepResource(String),
    /// The extra arguments were typed.
    Extra(String),
    /// Run UPX on the list.
    Run,
    /// Stop after the current file.
    Stop,
    /// UPX finished with the file at this index.
    Finished(usize, Outcome),
    /// Copy the command lines.
    CopyCommand,
    /// Copy the selected file's UPX output.
    CopyLog,
    /// Hide the notice.
    DismissNotice,
    /// Show the settings.
    Settings,
    /// Show this page of the settings.
    SettingsPage(usize),
    /// Close the settings.
    Cancel,
    /// Choose the appearance.
    Appearance(Appearance),
    /// The system's appearance, dark or not.
    SystemAppearance(bool),
    /// The UPX program field was typed.
    UpxInput(String),
    /// Show the dialog for choosing UPX.
    BrowseUpx,
    /// Use the UPX program in the field (empty: find it), and keep the
    /// choice.
    ApplyUpx,
    /// What looking for UPX found.
    Found(Result<Upx, String>),
}

/// Work for the host: what a pure transition cannot do itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Find the project `dir` is in and read it (`project::snapshot`),
    /// and answer with [`Message::Opened`].
    Open(PathBuf),
    /// Build (`build::run_with`) off the window's thread, answering with a
    /// [`Message::BuildLog`] per line printed and then [`Message::Built`].
    Build(build::Build),
    /// Install or remove flags in `project` (`project::install` /
    /// `project::remove`), read it again, and answer with
    /// [`Message::FlagsDone`].
    Flags {
        /// Which.
        action: FlagAction,
        /// Where.
        project: Project,
        /// What, for an install.
        tuning: Tuning,
    },
    /// Find UPX (`upx::find`) with this choice, off the window's thread,
    /// and answer with [`Message::Found`].
    Find(Option<PathBuf>),
    /// Run this job (`upx::run`) off the window's thread, and answer with
    /// [`Message::Finished`] and this index.
    Run {
        /// The file's index.
        index: usize,
        /// The UPX program.
        program: PathBuf,
        /// What to run.
        job: Job,
    },
    /// Put this text on the clipboard.
    Copy(String),
}

/// The ids of the text inputs, for focusing them and for the tests.
pub mod ids {
    /// The copies' folder.
    pub const FOLDER: &str = "folder";
    /// The extra arguments.
    pub const EXTRA: &str = "extra";
    /// The Windows resources to keep.
    pub const KEEP: &str = "keep-resource";
    /// The UPX program, in the settings.
    pub const UPX: &str = "upx";
}

/// The window.
pub struct App {
    boot_project: Option<PathBuf>,
    tool: Tool,
    project: Option<Result<Snapshot, String>>,
    tuning: Tuning,
    /// The release table as installing would leave it, or why it cannot.
    flags_preview: Option<Result<String, String>>,
    /// Whether installing would change the manifest.
    install_changes: bool,
    /// Waiting for the project to be read or written.
    busy: bool,
    target: Option<String>,
    nightly: bool,
    building: bool,
    build_log: Vec<String>,
    built: Option<Result<Vec<(PathBuf, u64)>, String>>,
    build_plan: Option<Result<build::Build, String>>,
    dialogs: Box<dyn Dialogs>,
    settings_path: Option<PathBuf>,
    settings: settings::Settings,
    files: Vec<Entry>,
    selected: Option<usize>,
    scroll: f32,
    options: Options,
    pane: Pane,
    plan: Result<Vec<Job>, String>,
    upx: Option<Result<Upx, String>>,
    upx_input: String,
    run: Option<Run>,
    notice: Option<(Tone, Vec<String>)>,
    settings_page: Option<usize>,
    appearance: Appearance,
    system_dark: bool,
}

impl App {
    /// A window over `paths`, with the settings at `settings_path` (none:
    /// keep nothing). Ask for [`App::boot`]'s effects next: UPX is found
    /// off the window's thread.
    pub fn new(
        dialogs: Box<dyn Dialogs>,
        settings_path: Option<PathBuf>,
        paths: Vec<PathBuf>,
    ) -> App {
        let mut notice = None;
        let settings = match settings_path.as_deref().map(settings::load) {
            Some(Ok(s)) => s,
            Some(Err(why)) => {
                notice = Some((Tone::Error, vec![why]));
                settings::Settings::default()
            }
            None => settings::Settings::default(),
        };
        let upx_input = settings
            .upx
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let mut app = App {
            dialogs,
            settings_path,
            settings,
            files: Vec::new(),
            selected: None,
            scroll: 0.0,
            options: Options::default(),
            pane: Pane::Basic,
            plan: Err(String::new()),
            upx: None,
            upx_input,
            run: None,
            notice,
            settings_page: None,
            appearance: Appearance::System,
            system_dark: false,
            boot_project: None,
            tool: Tool::Flags,
            project: None,
            tuning: Tuning::default(),
            flags_preview: None,
            install_changes: false,
            busy: false,
            target: None,
            nightly: false,
            building: false,
            build_log: Vec::new(),
            built: None,
            build_plan: None,
        };
        // A folder named at launch is a project; files are for UPX.
        let (dirs, files): (Vec<PathBuf>, Vec<PathBuf>) =
            paths.into_iter().partition(|p| p.is_dir());
        if !files.is_empty() {
            app.tool = Tool::Pack;
        }
        app.add(files);
        app.boot_project = dirs.into_iter().next();
        app.busy = app.boot_project.is_some();
        app.refresh();
        app
    }

    /// What to do once the window is up: find UPX, and read the project
    /// named at launch.
    pub fn boot(&self) -> Vec<Effect> {
        let mut effects = vec![Effect::Find(self.settings.upx.clone())];
        if let Some(dir) = &self.boot_project {
            effects.push(Effect::Open(dir.clone()));
        }
        effects
    }

    /// Apply `message`; return the work it leads to.
    pub fn step(&mut self, message: Message) -> Vec<Effect> {
        let effects = self.apply(message);
        self.refresh();
        effects
    }

    fn apply(&mut self, message: Message) -> Vec<Effect> {
        let o = &mut self.options;
        match message {
            Message::AddFiles => {
                let picked = self.dialogs.files();
                self.add(picked);
            }
            Message::Dropped(path) => match self.tool {
                Tool::Pack => self.add(vec![path]),
                Tool::Flags => return self.open(path),
            },
            Message::Tool(tool) => self.tool = tool,
            Message::OpenProject => {
                if let Some(dir) = self.dialogs.project() {
                    return self.open(dir);
                }
            }
            Message::Reload => {
                if let Some(Ok(snap)) = &self.project {
                    let dir = snap.project.root.clone();
                    return self.open(dir);
                }
            }
            Message::Opened(result) => {
                self.busy = false;
                if let Err(why) = &result {
                    self.notice = Some((Tone::Error, vec![why.clone()]));
                } else {
                    self.notice = None;
                }
                self.project = Some(result);
            }
            Message::Knob(i) => {
                if i < rust::KNOBS.len() {
                    self.tuning.picks[i] = match self.tuning.picks[i] {
                        Some(_) => None,
                        None => Some(0),
                    };
                }
            }
            Message::KnobChoice(i, c) => {
                if i < rust::KNOBS.len() && c < rust::KNOBS[i].choices.len() {
                    self.tuning.picks[i] = Some(c);
                }
            }
            Message::Flags(action) => {
                if self.busy {
                    return Vec::new();
                }
                if let Some(Ok(snap)) = &self.project {
                    self.busy = true;
                    return vec![Effect::Flags {
                        action,
                        project: snap.project.clone(),
                        tuning: self.tuning,
                    }];
                }
            }
            Message::FlagsDone(action, result) => {
                self.busy = false;
                match result {
                    Ok((change, snap)) => {
                        let language = snap.project.language;
                        let mut line = vec![match action {
                            FlagAction::Install => report::installed(&change, language, false),
                            FlagAction::Remove => report::removed(&change, language, false),
                        }];
                        if language == Language::CMake && action == FlagAction::Install {
                            line.push(report::preset_usage());
                        }
                        self.notice = Some((Tone::Info, line));
                        self.project = Some(Ok(snap));
                    }
                    Err(why) => self.notice = Some((Tone::Error, vec![why])),
                }
            }
            Message::CopyBuild => {
                if let Some(Ok(b)) = self.build() {
                    return vec![Effect::Copy(b.command_line())];
                }
            }
            Message::Target(target) => self.target = target,
            Message::Nightly(on) => self.nightly = on,
            Message::Build => {
                if self.building || self.busy {
                    return Vec::new();
                }
                match self.build().cloned() {
                    Some(Ok(b)) => {
                        self.building = true;
                        self.build_log.clear();
                        self.built = None;
                        self.notice = None;
                        return vec![Effect::Build(b)];
                    }
                    Some(Err(why)) => self.notice = Some((Tone::Error, vec![why])),
                    None => {}
                }
            }
            Message::BuildLog(line) => {
                // The newest lines are what matter; a long build's output
                // would otherwise grow without bound.
                if self.build_log.len() >= MAX_BUILD_LOG {
                    self.build_log.remove(0);
                }
                self.build_log.push(line);
            }
            Message::Built(result) => {
                self.building = false;
                let line = match &result {
                    Ok(exes) if exes.is_empty() => (
                        Tone::Info,
                        "Built, but no executable came out (a library, or nothing to build)."
                            .to_string(),
                    ),
                    Ok(exes) => (
                        Tone::Info,
                        format!("Built {}.", report::executables(exes.len())),
                    ),
                    Err(why) => (Tone::Error, why.clone()),
                };
                self.notice = Some((line.0, vec![line.1]));
                self.built = Some(result);
            }
            Message::PackBuilt => {
                if let Some(Ok(exes)) = &self.built {
                    let exes = exes.iter().map(|(p, _)| p.clone()).collect();
                    self.add(exes);
                    self.tool = Tool::Pack;
                    // A build makes them again, so no backup is needed.
                    self.options.output = Output::InPlace;
                }
            }
            Message::Remove => {
                if let (None, Some(i)) = (&self.run, self.selected) {
                    self.files.remove(i);
                    self.selected = if self.files.is_empty() {
                        None
                    } else {
                        Some(i.min(self.files.len() - 1))
                    };
                }
            }
            Message::Clear => {
                if self.run.is_none() {
                    self.files.clear();
                    self.selected = None;
                    self.scroll = 0.0;
                }
            }
            Message::Select(i) => {
                if i < self.files.len() {
                    self.selected = Some(i);
                }
            }
            Message::Scroll(offset) => self.scroll = offset,
            Message::Mode(mode) => o.mode = mode,
            Message::Pane(pane) => self.pane = pane,
            Message::Level(level) => o.level = level,
            Message::Method(method) => o.method = method,
            Message::Overlay(overlay) => o.overlay = overlay,
            Message::Output(output) => o.output = output,
            Message::Folder(folder) => o.folder = folder,
            Message::BrowseFolder => {
                if let Some(folder) = self.dialogs.folder() {
                    self.options.folder = folder.display().to_string();
                    self.options.output = Output::Folder;
                }
            }
            Message::Switch(switch) => {
                let on = o.on(switch);
                o.set(switch, !on);
            }
            Message::Exports(tri) => o.compress_exports = tri,
            Message::Relocs(tri) => o.strip_relocs = tri,
            Message::Icons(icons) => o.compress_icons = icons,
            Message::KeepResource(list) => o.keep_resource = list,
            Message::Extra(extra) => o.extra = extra,
            Message::Run => return self.start(),
            Message::Stop => {
                if let Some(run) = &mut self.run {
                    run.stop = true;
                }
            }
            Message::Finished(index, outcome) => return self.finished(index, outcome),
            Message::CopyCommand => {
                if let Ok(jobs) = &self.plan {
                    let program = self.program_shown();
                    let lines: Vec<String> =
                        jobs.iter().map(|j| j.command_line(&program)).collect();
                    return vec![Effect::Copy(lines.join("\n"))];
                }
            }
            Message::CopyLog => {
                if let Some((_, outcome)) = self.current().and_then(Entry::outcome) {
                    return vec![Effect::Copy(outcome.log.clone())];
                }
            }
            Message::DismissNotice => self.notice = None,
            Message::Settings => self.settings_page = Some(0),
            Message::SettingsPage(page) => self.settings_page = Some(page),
            Message::Cancel => self.settings_page = None,
            Message::Appearance(appearance) => self.appearance = appearance,
            Message::SystemAppearance(dark) => self.system_dark = dark,
            Message::UpxInput(text) => self.upx_input = text,
            Message::BrowseUpx => {
                if let Some(program) = self.dialogs.program() {
                    self.upx_input = program.display().to_string();
                    return self.apply(Message::ApplyUpx);
                }
            }
            Message::ApplyUpx => {
                let text = self.upx_input.trim();
                self.settings.upx = (!text.is_empty()).then(|| PathBuf::from(text));
                if let Some(path) = &self.settings_path {
                    if let Err(why) = settings::save(path, &self.settings) {
                        self.notice = Some((Tone::Error, vec![why]));
                    }
                }
                self.upx = None;
                return vec![Effect::Find(self.settings.upx.clone())];
            }
            Message::Found(found) => self.upx = Some(found),
        }
        Vec::new()
    }

    fn open(&mut self, dir: PathBuf) -> Vec<Effect> {
        self.busy = true;
        vec![Effect::Open(dir)]
    }

    /// Add `paths` that are not on the list yet; select the first added.
    fn add(&mut self, paths: Vec<PathBuf>) {
        let mut first = None;
        for path in paths {
            if self.files.iter().any(|e| e.path == path) {
                continue;
            }
            first.get_or_insert(self.files.len());
            self.files.push(Entry {
                path,
                state: State::Waiting,
            });
        }
        if first.is_some() {
            self.selected = first;
        }
    }

    fn start(&mut self) -> Vec<Effect> {
        if self.run.is_some() {
            return Vec::new();
        }
        let program = match &self.upx {
            Some(Ok(upx)) => upx.path.clone(),
            Some(Err(why)) => {
                self.notice = Some((Tone::Error, vec![why.clone()]));
                return Vec::new();
            }
            None => return Vec::new(),
        };
        let jobs = match &self.plan {
            Ok(jobs) => jobs.clone(),
            Err(why) => {
                self.notice = Some((Tone::Error, vec![why.clone()]));
                return Vec::new();
            }
        };
        // The plan has one job per file, in the list's order.
        let jobs: Vec<(usize, Job)> = jobs.into_iter().enumerate().collect();
        for entry in &mut self.files {
            entry.state = State::Queued;
        }
        self.notice = None;
        let (index, job) = jobs[0].clone();
        self.files[index].state = State::Running;
        self.run = Some(Run {
            mode: self.options.mode,
            jobs,
            current: 0,
            stop: false,
        });
        vec![Effect::Run {
            index,
            program,
            job,
        }]
    }

    fn finished(&mut self, index: usize, outcome: Outcome) -> Vec<Effect> {
        let Some(run) = &mut self.run else {
            return Vec::new();
        };
        if run.jobs.get(run.current).map(|(i, _)| *i) != Some(index) {
            return Vec::new();
        }
        self.files[index].state = State::Finished(run.mode, outcome);
        run.current += 1;
        let next = run.jobs.get(run.current).cloned();
        if let (Some((index, job)), false) = (next, run.stop) {
            self.files[index].state = State::Running;
            if let Some(Ok(upx)) = &self.upx {
                return vec![Effect::Run {
                    index,
                    program: upx.path.clone(),
                    job,
                }];
            }
        }
        // Done, or stopped: what never ran goes back to waiting.
        let run = self.run.take().expect("a run");
        let stopped = run.current < run.jobs.len();
        for entry in &mut self.files {
            if matches!(entry.state, State::Queued | State::Running) {
                entry.state = State::Waiting;
            }
        }
        let outcomes: Vec<&Outcome> = run
            .jobs
            .iter()
            .filter_map(|(i, _)| self.files[*i].outcome().map(|(_, o)| o))
            .collect();
        let failed = outcomes.iter().any(|o| !o.ok());
        self.notice = Some((
            if failed { Tone::Error } else { Tone::Info },
            vec![report::tally(run.mode, &outcomes, stopped)],
        ));
        Vec::new()
    }

    /// Plan again: the command shown, and whether Run can run, always
    /// follow the current choices and the files on disk.
    fn refresh(&mut self) {
        let paths: Vec<PathBuf> = self.files.iter().map(|e| e.path.clone()).collect();
        self.plan = plan(&paths, &self.options, &Disk);
        // The preview is the core's own install, in memory.
        self.build_plan = self.plan_build();
        (self.flags_preview, self.install_changes) = match &self.project {
            Some(Ok(snap)) if snap.project.language == Language::CMake => (
                Some(Ok(tardigrade_core::project::presets::preview())),
                snap.preset == Some(false),
            ),
            Some(Ok(snap)) if snap.project.language == Language::Rust => {
                match rust::install(&snap.manifest_text, &self.tuning) {
                    Ok(after) => (
                        Some(Ok(rust::release_text(&after).unwrap_or_default())),
                        after != snap.manifest_text && self.tuning.chosen().next().is_some(),
                    ),
                    Err(why) => (Some(Err(why)), false),
                }
            }
            _ => (None, false),
        };
    }

    /// The tool shown.
    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// The project, once read; or why it could not be.
    pub fn project(&self) -> Option<&Result<Snapshot, String>> {
        self.project.as_ref()
    }

    /// The release settings chosen.
    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The release table as installing would leave it.
    pub fn flags_preview(&self) -> Option<&Result<String, String>> {
        self.flags_preview.as_ref()
    }

    /// Whether Install would change anything.
    pub fn can_install(&self) -> bool {
        !self.busy && self.install_changes
    }

    /// Whether the manifest holds settings tardigrade wrote.
    pub fn can_remove(&self) -> bool {
        !self.busy
            && matches!(&self.project, Some(Ok(s))
                if s.flags.as_ref().is_some_and(|f| f.iter().any(|k| k.managed))
                    || s.preset == Some(true))
    }

    /// The platform chosen to build for; none for this machine.
    pub fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    /// Whether the nightly tier is on.
    pub fn nightly(&self) -> bool {
        self.nightly
    }

    /// Whether a build is running.
    pub fn building(&self) -> bool {
        self.building
    }

    /// The build's output so far (the newest lines).
    pub fn build_log(&self) -> &[String] {
        &self.build_log
    }

    /// What the last build made, or why it failed.
    pub fn built(&self) -> Option<&Result<Vec<(PathBuf, u64)>, String>> {
        self.built.as_ref()
    }

    /// Whether a project is being read or written.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// The build Build runs (and `tardigrade build` would) for the
    /// project, with the settings, target and tier chosen here.
    pub fn build(&self) -> Option<&Result<build::Build, String>> {
        self.build_plan.as_ref()
    }

    fn plan_build(&self) -> Option<Result<build::Build, String>> {
        let Some(Ok(snap)) = &self.project else {
            return None;
        };
        let rust = snap.project.language == Language::Rust;
        let tuning = if rust { self.tuning } else { Tuning::default() };
        Some(build::plan(
            &snap.project,
            &Request {
                tuning,
                target: self.target.clone(),
                nightly: rust && self.nightly,
                ..Request::default()
            },
        ))
    }

    // --- what the view reads -------------------------------------------

    /// The files on the list.
    pub fn files(&self) -> &[Entry] {
        &self.files
    }

    /// The selected file's index.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// The selected file.
    pub fn current(&self) -> Option<&Entry> {
        self.selected.and_then(|i| self.files.get(i))
    }

    /// The file table's scroll offset.
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// The choices.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// The options page shown.
    pub fn pane(&self) -> Pane {
        self.pane
    }

    /// What Run would run, or why it cannot.
    pub fn plan(&self) -> &Result<Vec<Job>, String> {
        &self.plan
    }

    /// The UPX in use; none while it is being looked for.
    pub fn upx(&self) -> Option<&Result<Upx, String>> {
        self.upx.as_ref()
    }

    /// The UPX field in the settings.
    pub fn upx_input(&self) -> &str {
        &self.upx_input
    }

    /// The program as the command shows it: the path the user chose, or
    /// `upx` when it was found (on `PATH`, or where a package manager puts
    /// it), so no machine's folders end up in a shown or copied command
    /// unless chosen.
    pub fn program_shown(&self) -> String {
        match &self.settings.upx {
            Some(path) => path.display().to_string(),
            None => "upx".into(),
        }
    }

    /// Whether UPX is running.
    pub fn running(&self) -> bool {
        self.run.is_some()
    }

    /// Whether a stop was asked for and UPX is finishing its file.
    pub fn stopping(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.stop)
    }

    /// Whether Run would start now.
    pub fn can_run(&self) -> bool {
        self.run.is_none() && self.plan.is_ok() && matches!(self.upx, Some(Ok(_)))
    }

    /// The notice over the window.
    pub fn notice(&self) -> Option<(Tone, &[String])> {
        self.notice.as_ref().map(|(t, l)| (*t, l.as_slice()))
    }

    /// The settings page shown, if the settings are open.
    pub fn settings_page(&self) -> Option<usize> {
        self.settings_page
    }

    /// The appearance chosen.
    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    /// The palette the window draws with.
    pub fn palette(&self) -> Palette {
        let dark = match self.appearance {
            Appearance::System => self.system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        if dark {
            MACOS_DARK
        } else {
            MACOS_LIGHT
        }
    }
}

/// A path's file name, never its folder.
pub fn name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// The executables a build made, with their sizes: what the host answers
/// [`Effect::Build`] with, in [`Message::Built`].
pub fn measured(result: Result<Vec<PathBuf>, String>) -> Result<Vec<(PathBuf, u64)>, String> {
    result.map(|exes| {
        exes.into_iter()
            .map(|p| {
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                (p, size)
            })
            .collect()
    })
}

/// The most build output kept for the log.
const MAX_BUILD_LOG: usize = 400;

/// The work behind [`Effect::Flags`], for the host to run off the window's
/// thread: install or remove, then read the project again.
pub fn flags_work(
    action: FlagAction,
    project: Project,
    tuning: Tuning,
) -> Result<(Change, Snapshot), String> {
    let change = match action {
        FlagAction::Install => tardigrade_core::project::install(&project, &tuning, false)?,
        FlagAction::Remove => tardigrade_core::project::remove(&project, false)?,
    };
    let snap = tardigrade_core::project::read(project)?;
    Ok((change, snap))
}
