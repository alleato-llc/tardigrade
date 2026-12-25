//! `tardigrade-gui`: the adapter between [`tardigrade_gui::App`] and iced.
//!
//! Everything interesting is in the library. This file supplies what needs
//! a real machine: the native dialogs, the clipboard, the system's
//! appearance, files dropped on the window, running UPX, and the event
//! loop.

use std::path::PathBuf;

use iced::{Subscription, Task, Theme};
use tardigrade_core::upx;
use tardigrade_gui::{view, App, Dialogs, Effect, Message};

struct NativeDialogs;

impl Dialogs for NativeDialogs {
    fn files(&self) -> Vec<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Add programs")
            .pick_files()
            .unwrap_or_default()
    }

    fn folder(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Folder for the copies")
            .pick_folder()
    }

    fn project(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("Open a project")
            .pick_folder()
    }

    fn program(&self) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_title("The UPX program")
            .pick_file()
    }
}

fn appearance(mode: iced::theme::Mode) -> Message {
    Message::SystemAppearance(mode == iced::theme::Mode::Dark)
}

fn boot() -> (App, Task<Message>) {
    // Programs named on the command line are on the UPX list at launch; a
    // folder is opened as a project.
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let app = App::new(
        Box::new(NativeDialogs),
        tardigrade_core::settings::default_path(),
        paths,
    );
    let effects = app.boot();
    (
        app,
        Task::batch(
            std::iter::once(iced::system::theme().map(appearance))
                .chain(effects.into_iter().map(run)),
        ),
    )
}

fn update(app: &mut App, message: Message) -> Task<Message> {
    Task::batch(app.step(message).into_iter().map(run))
}

fn run(effect: Effect) -> Task<Message> {
    match effect {
        Effect::Copy(text) => iced::clipboard::write(text),
        Effect::Build(b) => {
            // The build runs on a thread of its own; each line it prints,
            // and then its result, come back as messages as they happen.
            let (tx, rx) = iced::futures::channel::mpsc::unbounded();
            std::thread::spawn(move || {
                let lines = std::sync::Mutex::new(tx.clone());
                let result = tardigrade_core::project::build::run_with(&b, &|line| {
                    if let Ok(tx) = lines.lock() {
                        let _ = tx.unbounded_send(Message::BuildLog(line.to_string()));
                    }
                });
                let _ = tx.unbounded_send(Message::Built(tardigrade_gui::app::measured(result)));
            });
            Task::run(rx, |m| m)
        }
        Effect::Open(dir) => Task::perform(
            off_thread(move || tardigrade_core::project::snapshot(&dir)),
            |read| Message::Opened(read.and_then(|r| r)),
        ),
        Effect::Flags {
            action,
            project,
            tuning,
        } => Task::perform(
            off_thread(move || tardigrade_gui::app::flags_work(action, project, tuning)),
            move |done| Message::FlagsDone(action, done.and_then(|r| r)),
        ),
        Effect::Find(chosen) => {
            Task::perform(off_thread(move || upx::find(chosen.as_deref())), |found| {
                Message::Found(found.unwrap_or_else(Err))
            })
        }
        Effect::Run {
            index,
            program,
            job,
        } => Task::perform(off_thread(move || upx::run(&program, &job)), move |out| {
            Message::Finished(index, out.unwrap_or_else(tardigrade_core::Outcome::failed))
        }),
    }
}

/// Run `work` on a thread of its own, so the window never waits on UPX,
/// which can take minutes at its slowest levels.
async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.await
        .map_err(|_| "the work stopped unexpectedly".to_string())
}

fn theme(app: &App) -> Theme {
    app.palette().surface_theme("tardigrade")
}

fn subscription(_app: &App) -> Subscription<Message> {
    Subscription::batch([
        iced::system::theme_changes().map(appearance),
        iced::event::listen_with(|event, _status, _window| match event {
            iced::Event::Window(iced::window::Event::FileDropped(path)) => {
                Some(Message::Dropped(path))
            }
            _ => None,
        }),
    ])
}

fn main() -> iced::Result {
    iced::application(boot, update, view::view)
        .title("tardigrade")
        .theme(theme)
        .subscription(subscription)
        // rime's icon glyphs render as boxes without their font.
        .font(rime::icons::FONT_BYTES)
        .window_size(iced::Size::new(1240.0, 800.0))
        .run()
}
