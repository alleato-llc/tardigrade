//! A review capture of the window, rendered headless (iced's simulator and
//! software renderer): no window opens, and nothing needs a display or a
//! screen-recording permission.
//!
//! ```sh
//! TARDIGRADE_SHOT=/tmp/x.png cargo run -p tardigrade-gui --example shot -- prog1 prog2
//! ```
//!
//! - `TARDIGRADE_SHOT=<path>`: where the PNG goes (required).
//! - `TARDIGRADE_SHOT_THEME=light|dark`: the appearance (light).
//! - `TARDIGRADE_SHOT_SIZE=<w>x<h>`: the window size (1240x800).
//! - `TARDIGRADE_SHOT_MODE=compress|decompress|test|list|info`: the mode.
//! - `TARDIGRADE_SHOT_PANE=advanced`: the advanced options.
//! - `TARDIGRADE_SHOT_LEVEL=1..9|best|brute`: the level.
//! - `TARDIGRADE_SHOT_SWITCHES=--force-macos,--exact`: switches to turn on.
//! - `TARDIGRADE_SHOT_EXTRA=...`: the extra arguments.
//! - `TARDIGRADE_SHOT_RUN=1`: run the real UPX on the files first (they
//!   are changed as the options say), so the capture shows real results.
//! - `TARDIGRADE_SHOT_ROW=<n>`: select the n-th file.
//! - `TARDIGRADE_SHOT_SETTINGS=1`: open the settings.
//! - `TARDIGRADE_SHOT_PANIC=1`: release flags: turn on abort-on-panic.
//! - `TARDIGRADE_SHOT_INSTALL=1`: release flags: install them (the
//!   project's Cargo.toml is changed).
//! - `TARDIGRADE_SHOT_TARGET=<platform>`: release flags: build for this
//!   platform (`linux-x64` and the like).
//! - `TARDIGRADE_SHOT_BUILD=1`: release flags: build the project for real
//!   first, so the capture shows its log and what it made.
//!
//! Files given as arguments are on the UPX list; a folder is opened as a
//! project in the release-flags tool. Give relative paths, since the
//! selected file's path is drawn. The settings file is not read, so a
//! capture never depends on, or changes, the user's settings.

#[path = "../tests/support/headless.rs"]
mod headless;

use std::path::PathBuf;

use tardigrade_core::{upx, Level, Mode, Switch};
use tardigrade_gui::{App, Appearance, Effect, Message, Pane};

fn main() {
    let out = std::env::var_os("TARDIGRADE_SHOT").expect("set TARDIGRADE_SHOT to the PNG to write");
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let mut app = App::new(Box::new(headless::NoDialogs), None, paths);
    // UPX found and the project read, as the window would at launch.
    let boot = app.boot();
    headless::settle(&mut app, boot);
    if var("TARDIGRADE_SHOT_PANIC").is_some() {
        app.step(Message::Knob(4));
    }
    if let Some(target) = var("TARDIGRADE_SHOT_TARGET") {
        app.step(Message::Target(Some(target)));
    }
    if var("TARDIGRADE_SHOT_BUILD").is_some() {
        let effects = app.step(Message::Build);
        headless::settle(&mut app, effects);
    }
    if var("TARDIGRADE_SHOT_INSTALL").is_some() {
        let effects = app.step(Message::Flags(tardigrade_gui::FlagAction::Install));
        headless::settle(&mut app, effects);
    }
    app.step(Message::Appearance(
        match var("TARDIGRADE_SHOT_THEME").as_deref() {
            Some("dark") => Appearance::Dark,
            _ => Appearance::Light,
        },
    ));
    if let Some(mode) = var("TARDIGRADE_SHOT_MODE") {
        let mode = Mode::ALL
            .into_iter()
            .find(|m| m.label().eq_ignore_ascii_case(&mode))
            .expect("a mode");
        app.step(Message::Mode(mode));
    }
    if let Some(level) = var("TARDIGRADE_SHOT_LEVEL") {
        let level = match level.as_str() {
            "best" => Level::Best,
            "brute" => Level::Brute,
            n => Level::Fixed(n.parse().expect("a level")),
        };
        app.step(Message::Level(level));
    }
    for flag in var("TARDIGRADE_SHOT_SWITCHES")
        .unwrap_or_default()
        .split(',')
        .filter(|f| !f.is_empty())
    {
        let switch = Switch::ALL
            .into_iter()
            .find(|s| s.flag() == flag)
            .expect("a switch flag");
        app.step(Message::Switch(switch));
    }
    if let Some(extra) = var("TARDIGRADE_SHOT_EXTRA") {
        app.step(Message::Extra(extra));
    }
    if var("TARDIGRADE_SHOT_RUN").is_some() {
        let mut effects = app.step(Message::Run);
        while let Some(effect) = effects.pop() {
            if let Effect::Run {
                index,
                program,
                job,
            } = effect
            {
                let outcome = upx::run(&program, &job);
                effects.extend(app.step(Message::Finished(index, outcome)));
            }
        }
    }
    if var("TARDIGRADE_SHOT_PANE").as_deref() == Some("advanced") {
        app.step(Message::Pane(Pane::Advanced));
    }
    if let Some(row) = var("TARDIGRADE_SHOT_ROW").and_then(|r| r.parse().ok()) {
        app.step(Message::Select(row));
    }
    if var("TARDIGRADE_SHOT_SETTINGS").is_some() {
        app.step(Message::Settings);
    }
    let size = var("TARDIGRADE_SHOT_SIZE")
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some(iced::Size::new(w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or(iced::Size::new(1240.0, 800.0));
    let pixels = headless::render(&app, size);
    headless::write_png(std::path::Path::new(&out), &pixels);
    println!("{}", std::path::Path::new(&out).display());
}
