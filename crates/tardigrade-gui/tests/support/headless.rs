//! Rendering the window headless: iced's simulator with its software
//! renderer (tiny-skia), no window, no GPU, no screen-recording permission.
//! Shared by the tests and the review capture (`examples/shot.rs`).

#![allow(dead_code)]

use std::path::PathBuf;

use iced::Size;
use tardigrade_gui::{view, App, Dialogs};

/// Dialogs that never open anything: a render needs none.
pub struct NoDialogs;

impl Dialogs for NoDialogs {
    fn files(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    fn folder(&self) -> Option<PathBuf> {
        None
    }
    fn program(&self) -> Option<PathBuf> {
        None
    }
    fn project(&self) -> Option<PathBuf> {
        None
    }
}

/// Run `effects` the way the host does, on this thread, feeding the
/// answers back: projects are read and written, UPX is found and run.
pub fn settle(app: &mut App, effects: Vec<tardigrade_gui::Effect>) {
    use tardigrade_gui::{Effect, Message};
    let mut queue: std::collections::VecDeque<Effect> = effects.into();
    while let Some(effect) = queue.pop_front() {
        let message = match effect {
            Effect::Open(dir) => Message::Opened(tardigrade_core::project::snapshot(&dir)),
            Effect::Flags {
                action,
                project,
                tuning,
            } => Message::FlagsDone(
                action,
                tardigrade_gui::app::flags_work(action, project, tuning),
            ),
            Effect::Find(chosen) => Message::Found(tardigrade_core::upx::find(chosen.as_deref())),
            Effect::Run {
                index,
                program,
                job,
            } => Message::Finished(index, tardigrade_core::upx::run(&program, &job)),
            Effect::Copy(_) => continue,
            Effect::Build(b) => {
                let lines = std::sync::Mutex::new(Vec::new());
                let result = tardigrade_core::project::build::run_with(&b, &|l| {
                    lines.lock().unwrap().push(l.to_string())
                });
                for line in lines.into_inner().unwrap() {
                    queue.extend(app.step(Message::BuildLog(line)));
                }
                Message::Built(tardigrade_gui::app::measured(result))
            }
        };
        queue.extend(app.step(message));
    }
}

#[allow(unused_imports)]
pub use rime::testing::{write_png, Image};

/// The window as `app` draws it at `size` logical pixels.
pub fn render(app: &App, size: Size) -> Image {
    let theme = app.palette().surface_theme("tardigrade");
    rime::testing::render(view::view(app), &theme, size)
}
