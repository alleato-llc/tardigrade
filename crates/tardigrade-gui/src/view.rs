//! Drawing the [`App`]: a pure function of its state, built from rime's
//! components. A header switches between the two tools; this file draws
//! the frame and the UPX tool, `flags_view.rs` the release-flags tool. Only
//! file and folder names are shown, never where they are, which also keeps
//! headless renders the same from machine to machine.

use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Font, Length};
use rime::theme::{self, Palette};
use rime::widgets::{
    button, caption, card, empty_state, labeled, notice, path_field, pill, section, segmented,
    select, settings, status_bar, table, text_field, toggle, TableColumn,
};
use tardigrade_core::report::{self, grouped, printable};
use tardigrade_core::{Group, Icons, Level, Method, Mode, Output, Overlay, Status, Switch, Tri};

use crate::app::{ids, App, Appearance, Message, Pane, State, Tool};
use crate::flags_view;

/// The width of the options pane.
const OPTIONS_WIDTH: f32 = 390.0;
/// The most of UPX's output the detail card shows; Copy log has it all.
const MAX_LOG: usize = 4000;

fn id(name: &'static str) -> iced::advanced::widget::Id {
    iced::advanced::widget::Id::new(name)
}

/// The whole window.
pub fn view(app: &App) -> Element<'_, Message> {
    let p = app.palette();
    let _scope = theme::enter(p);

    let (bar, body, status) = match app.tool() {
        Tool::Pack => {
            let left: Element<'_, Message> = if app.files().is_empty() {
                empty(app, &p)
            } else {
                work(app, &p)
            };
            let body: Element<'_, Message> = row![
                container(left).width(Length::Fill).height(Length::Fill),
                options(app, &p),
            ]
            .spacing(14)
            .height(Length::Fill)
            .into();
            (toolbar(app), body, status(app))
        }
        Tool::Flags => (
            flags_view::toolbar(app),
            flags_view::body(app, &p),
            flags_view::status(app),
        ),
    };

    let mut page = column![header(app), bar].spacing(10).padding(14);
    if let Some((tone, lines)) = app.notice() {
        let lines: Vec<String> = lines.iter().map(|l| printable(l)).collect();
        page = page.push(notice(tone, &lines, Message::DismissNotice));
    }
    page = page.push(body).push(status);
    let base: Element<'_, Message> = container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::background(p.bg))
        .into();
    overlay(app, base)
}

/// The tool switch, and what both tools share.
fn header(app: &App) -> Element<'_, Message> {
    row![
        segmented(
            &[("Release flags", Tool::Flags), ("UPX", Tool::Pack)],
            app.tool(),
            Message::Tool,
        ),
        Space::new().width(Length::Fill),
        button::ghost("Settings", Message::Settings),
    ]
    .align_y(Alignment::Center)
    .into()
}

fn toolbar(app: &App) -> Element<'_, Message> {
    let running = app.running();
    let modes: Vec<(&str, Mode)> = Mode::ALL.iter().map(|&m| (m.label(), m)).collect();
    let mut bar = row![button::secondary("Add files…", Message::AddFiles)]
        .spacing(8)
        .align_y(Alignment::Center);
    if !app.files().is_empty() {
        bar = bar.push(
            button::ghost("Clear", Message::Clear)
                .on_press_maybe((!running).then_some(Message::Clear)),
        );
    }
    bar = bar
        .push(Space::new().width(Length::Fill))
        .push(segmented(&modes, app.options().mode, Message::Mode))
        .push(Space::new().width(Length::Fill));
    let run = if running {
        let label = if app.stopping() {
            "Stopping…"
        } else {
            "Stop"
        };
        button::danger(label, Message::Stop)
            .on_press_maybe((!app.stopping()).then_some(Message::Stop))
    } else {
        let label = match app.files().len() {
            0 => app.options().mode.verb().to_string(),
            n => format!("{} {}", app.options().mode.verb(), report::files(n)),
        };
        button::primary(&label, Message::Run).on_press_maybe(app.can_run().then_some(Message::Run))
    };
    bar.push(run).into()
}

fn empty<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let mut state = empty_state("tardigrade")
        .blurb("Pack, unpack, test and inspect executables with UPX.")
        .action(button::primary("Add files…", Message::AddFiles))
        .hint("Or drop programs on the window. Choose what to do above, and how on the right.");
    if let Some(Err(why)) = app.upx() {
        state = state
            .push(
                container(text(printable(why)).size(13).color(p.danger))
                    .max_width(460)
                    .center_x(Length::Fill),
            )
            .push(button::bordered("Choose UPX…", Message::Settings));
    }
    state.into()
}

/// The file table, the selected file's result, and the command.
fn work<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let rows: Vec<[String; 6]> = app.files().iter().map(row_cells).collect();
    let colors: Vec<Option<iced::Color>> = app
        .files()
        .iter()
        .map(|e| match &e.state {
            State::Running => Some(p.accent),
            State::Finished(_, o) => Some(match o.status {
                Status::Done => p.success,
                Status::Unchanged(_) => p.warn,
                Status::Failed(_) => p.danger,
            }),
            _ => None,
        })
        .collect();
    let columns = vec![
        TableColumn::fill("File"),
        TableColumn::fixed("Status", 104.0),
        TableColumn::fixed("Before", 104.0),
        TableColumn::fixed("After", 104.0),
        TableColumn::fixed("Ratio", 70.0),
        TableColumn::fixed("Format", 120.0),
    ];
    let grid = table(rows.len(), columns, move |r, c| rows[r][c].clone())
        .cell_color(move |r, c| if c == 1 { colors[r] } else { None })
        .selected(app.selected())
        .offset(app.scroll())
        .on_scroll(Message::Scroll)
        .on_select(Message::Select);

    let heading = row![
        section(&format!("Files · {}", report::files(app.files().len()))),
        Space::new().width(Length::Fill),
        button::ghost_compact("Remove", Message::Remove).on_press_maybe(
            (!app.running() && app.selected().is_some()).then_some(Message::Remove)
        ),
    ]
    .align_y(Alignment::Center);

    column![
        heading,
        container(grid).height(Length::FillPortion(2)),
        container(scrollable(
            column![detail(app, p), command(app, p)]
                .spacing(10)
                .padding(iced::Padding::default().right(12))
        ))
        .height(Length::FillPortion(3)),
    ]
    .spacing(10)
    .into()
}

/// A row of the file table: name, status, before, after, ratio, format.
/// The table draws its cells itself, so the tests read them here.
pub fn row_cells(entry: &crate::app::Entry) -> [String; 6] {
    let name = printable(&entry.name());
    match &entry.state {
        State::Waiting => [name, "Waiting".into(), dash(), dash(), dash(), dash()],
        State::Queued => [name, "Queued".into(), dash(), dash(), dash(), dash()],
        State::Running => [name, "Running…".into(), dash(), dash(), dash(), dash()],
        State::Finished(mode, outcome) => {
            let status = match outcome.status {
                Status::Done => "Done",
                Status::Unchanged(_) => "Unchanged",
                Status::Failed(_) => "Failed",
            };
            match &outcome.sizes {
                Some(s) => {
                    // Before and after the run: unpacking goes the other way.
                    let (before, after) = if *mode == Mode::Decompress {
                        (s.packed, s.unpacked)
                    } else {
                        (s.unpacked, s.packed)
                    };
                    [
                        name,
                        status.into(),
                        grouped(before),
                        grouped(after),
                        format!("{:.1}%", s.ratio),
                        s.format.clone(),
                    ]
                }
                None => [name, status.into(), dash(), dash(), dash(), dash()],
            }
        }
    }
}

fn dash() -> String {
    "–".into()
}

/// The selected file: where it is, and what UPX said.
fn detail<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let Some(entry) = app.current() else {
        return caption("Select a file to see what UPX said about it.");
    };
    let mut body = column![
        row![
            section(&printable(&entry.name())),
            Space::new().width(Length::Fill),
            state_pill(&entry.state, p),
        ]
        .align_y(Alignment::Center),
        text(printable(&entry.path.display().to_string()))
            .size(12)
            .color(p.muted),
    ]
    .spacing(8);
    match entry.outcome() {
        None => {
            body = body.push(caption(match entry.state {
                State::Running => "UPX is working on it.",
                State::Queued => "Waiting for its turn.",
                _ => "Not run yet.",
            }));
        }
        Some((mode, outcome)) => {
            let color = match outcome.status {
                Status::Failed(_) => p.danger,
                _ => p.ink,
            };
            body = body.push(
                text(printable(&report::summary(mode, outcome)))
                    .size(14)
                    .color(color),
            );
            if let Some(hint) = report::hint(outcome) {
                body = body.push(caption(hint));
            }
            for line in &outcome.details {
                body = body.push(
                    text(printable(line))
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(p.ink),
                );
            }
            let log: String = printable(&tardigrade_core::pack::outcome::without_banner(
                &outcome.log,
            ))
            .chars()
            .take(MAX_LOG)
            .collect();
            body = body.push(
                row![
                    caption("UPX output"),
                    Space::new().width(Length::Fill),
                    button::ghost_compact("Copy log", Message::CopyLog),
                ]
                .align_y(Alignment::Center),
            );
            body = body.push(text(log).font(Font::MONOSPACE).size(11).color(p.muted));
        }
    }
    card(body)
}

fn state_pill<'a>(state: &State, p: &Palette) -> Element<'a, Message> {
    match state {
        State::Waiting => pill("Waiting", p.fill(2.0)),
        State::Queued => pill("Queued", p.fill(2.0)),
        State::Running => pill("Running", p.accent),
        State::Finished(_, o) => match o.status {
            Status::Done => pill("Done", p.success),
            Status::Unchanged(_) => pill("Unchanged", p.warn),
            Status::Failed(_) => pill("Failed", p.danger),
        },
    }
}

/// The command lines Run will run, exactly; or why it cannot run.
fn command<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let mut body = column![row![
        section("Command"),
        Space::new().width(Length::Fill),
        button::ghost_compact("Copy", Message::CopyCommand)
            .on_press_maybe(app.plan().is_ok().then_some(Message::CopyCommand)),
    ]
    .align_y(Alignment::Center)]
    .spacing(8);
    match app.plan() {
        Ok(jobs) => {
            let program = app.program_shown();
            if let Some(first) = jobs.first() {
                body = body.push(
                    text(printable(&first.command_line(&program)))
                        .font(Font::MONOSPACE)
                        .size(12)
                        .color(p.ink),
                );
            }
            if jobs.len() > 1 {
                body = body.push(caption(&format!(
                    "and {} more like it, one run per file.",
                    jobs.len() - 1
                )));
            }
        }
        Err(why) => body = body.push(text(printable(why)).size(13).color(p.danger)),
    }
    card(body)
}

/// The options pane: what the chosen mode can be told.
fn options<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let o = app.options();
    let mode = o.mode;
    let mut col = column![].spacing(12);
    if mode.writes() {
        col = col.push(segmented(
            &[("Basic", Pane::Basic), ("Advanced", Pane::Advanced)],
            app.pane(),
            Message::Pane,
        ));
    }
    let advanced = mode.writes() && app.pane() == Pane::Advanced;
    if advanced {
        col = col.push(switches(app, Group::Packing, "Packing"));
        col = col.push(switches(app, Group::Files, "Files"));
        if mode == Mode::Compress {
            col = col.push(platform(app));
        }
    } else {
        if mode == Mode::Compress {
            col = col.push(compression(app));
        }
        if mode.writes() {
            col = col.push(output(app, p));
        } else {
            col = col.push(card(
                column![
                    section(mode.label()),
                    caption(match mode {
                        Mode::Test => "Checks that each packed file unpacks correctly. Nothing is written.",
                        Mode::List => "Shows each packed file's packed and unpacked sizes. Nothing is written.",
                        _ => "Shows the parameters each file was packed with. Nothing is written.",
                    }),
                ]
                .spacing(8),
            ));
        }
        if mode == Mode::Compress {
            col = col.push(overlay_card(app, p));
        }
        col = col.push(card(
            column![
                section("Extra arguments"),
                text_field("--no-env --filter=0x49", &o.extra, Message::Extra).id(id(ids::EXTRA)),
                caption("Any other UPX option, as you would type it in a terminal. Options only: the files come from the list, and where the results go from Output."),
            ]
            .spacing(8),
        ));
    }
    container(scrollable(col.padding(iced::Padding::default().right(12))))
        .width(OPTIONS_WIDTH)
        .height(Length::Fill)
        .into()
}

fn compression(app: &App) -> Element<'_, Message> {
    let o = app.options();
    let mut col = column![
        section("Compression"),
        labeled(
            "Level",
            select(&Level::ALL[..], Some(o.level), Message::Level).width(Length::Fill)
        ),
    ]
    .spacing(8);
    if o.level.slow() {
        col = col.push(caption("Slow: this can take minutes on a large program."));
    }
    col = col.push(labeled(
        "Method",
        select(&Method::ALL[..], Some(o.method), Message::Method).width(Length::Fill),
    ));
    card(col)
}

fn output<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let o = app.options();
    let choices: Vec<(&str, Output)> = Output::ALL.iter().map(|&c| (c.label(), c)).collect();
    let mut col = column![
        section("Output"),
        segmented(&choices, o.output, Message::Output)
    ]
    .spacing(8);
    col = col.push(match o.output {
        Output::InPlace => text("Replaces each file. There is no copy of the original.")
            .size(13)
            .color(p.warn)
            .into(),
        Output::Backup => caption("Replaces each file and keeps the original beside it: name.~, or name.ex~ for name.exe."),
        Output::Folder => caption("Writes each result into the folder under the same name. The originals are not touched."),
    });
    if o.output == Output::Folder {
        col = col.push(path_field(
            "Folder",
            &o.folder,
            Message::Folder,
            "Choose…",
            Message::BrowseFolder,
        ));
    }
    card(col)
}

fn overlay_card<'a>(app: &'a App, p: &Palette) -> Element<'a, Message> {
    let o = app.options();
    let mut col = column![
        section("Overlay"),
        labeled(
            "Data appended after the program",
            select(&Overlay::ALL[..], Some(o.overlay), Message::Overlay).width(Length::Fill)
        ),
    ]
    .spacing(8);
    if o.overlay == Overlay::Strip {
        col = col.push(
            text("UPX calls this dangerous: installers, self-extracting archives and many games read their overlay, and break without it.")
                .size(13)
                .color(p.danger),
        );
    }
    card(col)
}

fn switches<'a>(app: &'a App, group: Group, title: &str) -> Element<'a, Message> {
    let o = app.options();
    let mut col = column![section(title)].spacing(6);
    for switch in Switch::ALL {
        if switch.group() == group && switch.applies(o.mode) {
            col = col.push(toggle(
                switch.label(),
                o.on(switch),
                Message::Switch(switch),
            ));
        }
    }
    card(col)
}

fn platform(app: &App) -> Element<'_, Message> {
    let o = app.options();
    let mut col = column![section("Platform")].spacing(6);
    for switch in Switch::ALL {
        if switch.group() == Group::Platform {
            col = col.push(toggle(
                switch.label(),
                o.on(switch),
                Message::Switch(switch),
            ));
        }
    }
    col = col
        .push(Space::new().height(4))
        .push(labeled(
            "Windows: compress exports",
            select(&Tri::ALL[..], Some(o.compress_exports), Message::Exports).width(Length::Fill),
        ))
        .push(labeled(
            "Windows: compress icons",
            select(&Icons::ALL[..], Some(o.compress_icons), Message::Icons).width(Length::Fill),
        ))
        .push(labeled(
            "Windows: strip relocations",
            select(&Tri::ALL[..], Some(o.strip_relocs), Message::Relocs).width(Length::Fill),
        ))
        .push(labeled(
            "Windows: resources to keep uncompressed",
            text_field("e.g. 3,4,5", &o.keep_resource, Message::KeepResource).id(id(ids::KEEP)),
        ));
    card(col)
}

fn status(app: &App) -> Element<'_, Message> {
    let left = match app.upx() {
        None => "Looking for UPX…".to_string(),
        Some(Ok(upx)) => format!("UPX {} · {}", upx.version, upx.path.display()),
        Some(Err(_)) => "UPX not found: choose it in Settings".to_string(),
    };
    let finished = app.files().iter().filter(|e| e.outcome().is_some()).count();
    let right = if app.files().is_empty() {
        String::new()
    } else {
        format!("{} · {finished} finished", report::files(app.files().len()))
    };
    status_bar(&printable(&left), &right)
}

fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(page) = app.settings_page() else {
        return base;
    };
    let p = app.palette();
    let content: Element<'a, Message> = match page {
        0 => {
            let found: Element<'a, Message> = match app.upx() {
                None => caption("Looking for UPX…"),
                Some(Ok(upx)) => caption(&format!(
                    "Using UPX {} at {}.",
                    upx.version,
                    upx.path.display()
                )),
                Some(Err(why)) => text(printable(why)).size(13).color(p.danger).into(),
            };
            column![
                section("UPX"),
                labeled(
                    "The UPX program",
                    path_field(
                        "Found automatically",
                        app.upx_input(),
                        Message::UpxInput,
                        "Choose…",
                        Message::BrowseUpx,
                    ),
                ),
                row![
                    caption("Leave it empty to find upx on PATH, or where Homebrew, MacPorts and Linux packages put it."),
                    button::secondary("Use", Message::ApplyUpx),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
                found,
            ]
            .spacing(12)
            .into()
        }
        _ => column![
            section("Appearance"),
            segmented(
                &[
                    ("System", Appearance::System),
                    ("Light", Appearance::Light),
                    ("Dark", Appearance::Dark),
                ],
                app.appearance(),
                Message::Appearance,
            ),
        ]
        .spacing(12)
        .into(),
    };
    settings(
        base,
        &["UPX", "Appearance"],
        page,
        Message::SettingsPage,
        content,
        None,
        Message::Cancel,
    )
}
