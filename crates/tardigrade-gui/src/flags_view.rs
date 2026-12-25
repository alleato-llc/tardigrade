//! Drawing the release-flags tool: the project, what its manifest says
//! about each size setting, what Install would write, and the build
//! `tardigrade build` would run.

use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Font, Length};
use rime::theme::Palette;
use rime::widgets::{
    button, caption, card, empty_state, labeled, pill, section, segmented, select, status_bar,
    toggle,
};
use tardigrade_core::project::rust::KNOBS;
use tardigrade_core::project::{target, Language, Snapshot};
use tardigrade_core::report::{self, printable};

use crate::app::{App, FlagAction, Message};

/// The width of the settings pane, as the UPX options pane.
const SETTINGS_WIDTH: f32 = 390.0;

pub(crate) fn toolbar(app: &App) -> Element<'_, Message> {
    let mut bar = row![button::secondary("Open project…", Message::OpenProject)]
        .spacing(8)
        .align_y(Alignment::Center);
    let snap = match app.project() {
        Some(Ok(snap)) => Some(snap),
        _ => None,
    };
    if snap.is_some() {
        bar = bar.push(
            button::ghost("Reload", Message::Reload)
                .on_press_maybe((!app.busy()).then_some(Message::Reload)),
        );
    }
    bar = bar.push(Space::new().width(Length::Fill));
    if let Some(language) = snap.map(|s| s.project.language).filter(|l| l.installs()) {
        // CMake's settings are a preset; Rust's are flags.
        let (install, remove) = if language == Language::CMake {
            ("Install preset", "Remove preset")
        } else {
            ("Install flags", "Remove flags")
        };
        bar = bar
            .push(
                button::bordered(remove, Message::Flags(FlagAction::Remove)).on_press_maybe(
                    app.can_remove()
                        .then_some(Message::Flags(FlagAction::Remove)),
                ),
            )
            .push(
                button::primary(install, Message::Flags(FlagAction::Install)).on_press_maybe(
                    app.can_install()
                        .then_some(Message::Flags(FlagAction::Install)),
                ),
            );
    }
    bar.into()
}

pub(crate) fn body<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let snap = match app.project() {
        Some(Ok(snap)) => snap,
        Some(Err(why)) => return empty(app, p, Some(why)),
        None => return empty(app, p, None),
    };
    let mut left = column![project_card(snap, p)].spacing(10);
    let mut right = None;
    match snap.project.language {
        Language::Rust => {
            left = left.push(manifest_card(snap, p)).push(preview_card(app, p));
            right = Some(knobs(app, p));
        }
        Language::CMake => {
            left = left
                .push(preset_card(app, snap, p))
                .push(flags_card(Language::CMake, p));
        }
        language => left = left.push(flags_card(language, p)),
    }
    left = left.push(build_card(app, snap, p));
    if app.building() || !app.build_log().is_empty() || app.built().is_some() {
        left = left.push(log_card(app, p));
    }
    let left = container(scrollable(left.padding(iced::Padding::default().right(12))))
        .width(Length::Fill)
        .height(Length::Fill);
    let mut body = row![left].spacing(14).height(Length::Fill);
    if let Some(right) = right {
        body = body.push(right);
    }
    body.into()
}

fn empty<'a>(app: &'a App, p: &Palette, why: Option<&'a String>) -> Element<'a, Message> {
    let mut state = empty_state("tardigrade")
        .blurb("Small binaries: tune a project's release flags, then pack it with UPX.")
        .action(button::primary("Open project…", Message::OpenProject))
        .hint("A Rust, Go, Zig or CMake project, or any folder in one. You can also drop it on the window.");
    if app.busy() {
        state = state.push(caption("Reading the project…"));
    }
    if let Some(why) = why {
        state = state.push(
            container(text(printable(why)).size(13).color(p.danger))
                .max_width(520)
                .center_x(Length::Fill),
        );
    }
    state.into()
}

fn folder_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn project_card<'a>(snap: &'a Snapshot, p: &Palette) -> Element<'a, Message> {
    let project = &snap.project;
    card(
        column![
            row![
                section(&printable(&project.name)),
                Space::new().width(Length::Fill),
                pill(project.language.label(), p.accent),
            ]
            .align_y(Alignment::Center),
            caption(&printable(&format!(
                "{} in {}",
                project.language.manifest(),
                folder_name(&project.root)
            ))),
        ]
        .spacing(6),
    )
}

/// What the manifest holds for each setting, and what Install would write.
fn manifest_card<'a>(snap: &'a Snapshot, p: &Palette) -> Element<'a, Message> {
    let mono = |s: String, color| {
        text(printable(&s))
            .font(Font::MONOSPACE)
            .size(13)
            .color(color)
    };
    let head = |s: &str| text(s.to_string()).size(12).color(p.muted);
    let mut rows = column![row![
        head("Setting").width(150),
        head("In Cargo.toml now").width(Length::Fill),
    ]]
    .spacing(6);
    let states = snap.flags.clone().unwrap_or_default();
    for (knob, state) in KNOBS.iter().zip(states) {
        let mut now = row![match &state.current {
            Some(v) => mono(v.clone(), p.ink),
            None => mono("default".into(), p.muted),
        }]
        .spacing(8)
        .align_y(Alignment::Center);
        if state.managed {
            now = now.push(pill("tardigrade", p.success));
        }
        rows = rows.push(
            row![
                mono(knob.key.to_string(), p.ink).width(150),
                now.width(Length::Fill)
            ]
            .align_y(Alignment::Center),
        );
    }
    card(column![section("[profile.release]"), rows].spacing(10))
}

fn preview_card<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let mut col = column![section("After Install")].spacing(8);
    match app.flags_preview() {
        Some(Ok(table)) => {
            col = col.push(
                text(printable(table))
                    .font(Font::MONOSPACE)
                    .size(12)
                    .color(p.ink),
            );
            col = col.push(caption(if app.tuning().chosen().next().is_none() {
                "Choose a setting on the right to install."
            } else if app.can_install() || app.busy() {
                "Each line tardigrade writes is marked, and Remove flags puts back what it replaced."
            } else {
                "Cargo.toml already has these settings."
            }));
        }
        Some(Err(why)) => col = col.push(text(printable(why)).size(13).color(p.danger)),
        None => {}
    }
    card(col)
}

/// A language whose flags are passed to the build, not installed.
fn flags_card<'a>(language: Language, p: &Palette) -> Element<'a, Message> {
    let mut col = column![
        section(&format!("{} build flags", language.label())),
        caption(&report::no_install(language)),
    ]
    .spacing(8);
    for &(flag, what) in language.flags() {
        col = col.push(
            column![
                text(flag).font(Font::MONOSPACE).size(13).color(p.ink),
                caption(what),
            ]
            .spacing(2),
        );
    }
    card(col)
}

/// A choice in the target picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TargetChoice {
    /// The platform's name; none for this machine.
    name: Option<&'static str>,
    label: &'static str,
}

impl std::fmt::Display for TargetChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label)
    }
}

fn target_choices() -> Vec<TargetChoice> {
    std::iter::once(TargetChoice {
        name: None,
        label: "This machine",
    })
    .chain(target::PLATFORMS.iter().map(|p| TargetChoice {
        name: Some(p.name),
        label: p.label,
    }))
    .collect()
}

/// What Build runs, how to change it, and the button.
fn build_card<'a>(app: &'a App, snap: &'a Snapshot, p: &Palette) -> Element<'a, Message> {
    let language = snap.project.language;
    let mut col = column![row![
        section("Build"),
        Space::new().width(Length::Fill),
        button::ghost_compact("Copy", Message::CopyBuild),
        button::secondary(
            if app.building() {
                "Building…"
            } else {
                "Build now"
            },
            Message::Build
        )
        .on_press_maybe(
            (!app.building() && matches!(app.build(), Some(Ok(_)))).then_some(Message::Build)
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(10);
    // CMake's target is a toolchain file, which a list of platforms cannot
    // name; the command line takes one with --target.
    if language != Language::CMake {
        let choices = target_choices();
        let chosen = choices
            .iter()
            .copied()
            .find(|c| c.name == app.target())
            .unwrap_or(choices[0]);
        col = col.push(labeled(
            "Build for",
            select(choices, Some(chosen), |c: TargetChoice| {
                Message::Target(c.name.map(String::from))
            })
            .width(Length::Fill),
        ));
    }
    if language == Language::Rust {
        col = col.push(toggle(
            "Rebuild the standard library for size (nightly)",
            app.nightly(),
            Message::Nightly(!app.nightly()),
        ));
        if app.nightly() {
            col = col.push(
                text("Needs a nightly toolchain with rust-src. Panics abort at once, with no message, and the result is often several times smaller.")
                    .size(12)
                    .color(p.warn),
            );
        }
    }
    match app.build() {
        Some(Ok(b)) => {
            col = col
                .push(
                    text(printable(&b.command_line()))
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(p.ink),
                )
                .push(caption(
                    "Run in the project folder, with the settings chosen here, for that build only: nothing in the project changes. tardigrade build runs the same.",
                ));
        }
        Some(Err(why)) => col = col.push(text(printable(why)).size(13).color(p.danger)),
        None => {}
    }
    card(col)
}

/// The build's output as it runs, then what it made.
fn log_card<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let mut col = column![section(if app.building() {
        "Building…"
    } else {
        "Last build"
    })]
    .spacing(8);
    if let Some(result) = app.built() {
        match result {
            Ok(exes) => {
                for (exe, size) in exes {
                    col = col.push(
                        row![
                            text(printable(&folder_name(exe)))
                                .font(Font::MONOSPACE)
                                .size(13)
                                .color(p.ink),
                            text(report::size(*size)).size(13).color(p.muted),
                        ]
                        .spacing(12),
                    );
                }
                if !exes.is_empty() {
                    col = col.push(button::primary("Pack with UPX", Message::PackBuilt));
                }
            }
            Err(why) => col = col.push(text(printable(why)).size(13).color(p.danger)),
        }
    }
    // The newest lines, as a terminal would show them.
    let tail: Vec<&String> = app.build_log().iter().rev().take(LOG_LINES).collect();
    let text_log: String = tail
        .into_iter()
        .rev()
        .map(|l| printable(l))
        .collect::<Vec<_>>()
        .join("\n");
    if !text_log.is_empty() {
        col = col.push(text(text_log).font(Font::MONOSPACE).size(11).color(p.muted));
    }
    card(col)
}

/// How many lines of build output the log card shows.
const LOG_LINES: usize = 40;

/// A CMake project's preset: whether it is installed, and what it is.
fn preset_card<'a>(app: &'a App, snap: &'a Snapshot, p: &Palette) -> Element<'a, Message> {
    let installed = snap.preset == Some(true);
    let mut col = column![row![
        section(tardigrade_core::project::presets::FILE),
        Space::new().width(Length::Fill),
        if installed {
            pill("installed", p.success)
        } else {
            pill("not installed", p.fill(2.0))
        },
    ]
    .align_y(Alignment::Center)]
    .spacing(8);
    col = col.push(caption(&if installed {
        report::preset_usage()
    } else {
        "Install preset adds a tardigrade-min-size configure and build preset (the file is made if there is none); Remove preset takes out exactly that.".to_string()
    }));
    if let Some(Ok(preview)) = app.flags_preview() {
        col = col.push(
            text(printable(preview))
                .font(Font::MONOSPACE)
                .size(12)
                .color(p.ink),
        );
    }
    card(col)
}

/// The settings pane: each release setting, on or off, and its value.
fn knobs<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let mut col = column![
        section("Settings to install"),
        caption("Written into [profile.release] of the workspace's Cargo.toml."),
    ]
    .spacing(12);
    for (i, knob) in KNOBS.iter().enumerate() {
        let pick = app.tuning().picks[i];
        let mut body = column![toggle(knob.label, pick.is_some(), Message::Knob(i))].spacing(8);
        if let (Some(pick), true) = (pick, knob.choices.len() > 1) {
            let options: Vec<(&str, usize)> = knob
                .choices
                .iter()
                .enumerate()
                .map(|(c, choice)| (choice.label, c))
                .collect();
            body = body.push(segmented(&options, pick, move |c| {
                Message::KnobChoice(i, c)
            }));
        }
        // Aborting on panic changes how a program behaves, not just its
        // size: say so in the warning color once it is on.
        let warn = knob.key == "panic" && pick.is_some();
        body = body.push(
            text(knob.help)
                .size(12)
                .color(if warn { p.warn } else { p.muted }),
        );
        col = col.push(card(body));
    }
    container(scrollable(col.padding(iced::Padding::default().right(12))))
        .width(SETTINGS_WIDTH)
        .height(Length::Fill)
        .into()
}

pub(crate) fn status(app: &App) -> Element<'_, Message> {
    let (left, right) = match app.project() {
        Some(Ok(snap)) => {
            let managed = snap
                .flags
                .as_ref()
                .map(|f| f.iter().filter(|k| k.managed).count())
                .unwrap_or(0);
            (
                format!(
                    "{} · {} · {}",
                    snap.project.name,
                    snap.project.language.label(),
                    snap.project.language.manifest()
                ),
                match (snap.project.language, managed) {
                    (l, _) if !l.installs() => "Flags are passed at build time".to_string(),
                    (_, 0) => "No settings from tardigrade".to_string(),
                    (_, 1) => "1 setting from tardigrade".to_string(),
                    (_, n) => format!("{n} settings from tardigrade"),
                },
            )
        }
        _ => (String::new(), String::new()),
    };
    status_bar(&printable(&left), &right)
}
