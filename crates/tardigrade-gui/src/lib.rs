//! The tardigrade window, with two tools: a project's release flags (see,
//! install and remove a Rust project's size settings; see what a Go build
//! gets), and UPX (a list of programs, what to do with them, how, and what
//! UPX said).
//!
//! Built on iced through `rime`. The split that matters is in [`app`]:
//! [`App::step`](app::App::step) is the whole behaviour as a pure state
//! transition that returns the work to do ([`Effect`](app::Effect)), so the
//! tests run whole sessions with no window, no dialog and no UPX. `main.rs`
//! is the adapter to iced. The window draws everything itself (no native
//! chrome), so a headless render is what a user sees.

#![forbid(unsafe_code)]

pub mod app;
mod flags_view;
pub mod view;

pub use app::{
    ids, App, Appearance, Dialogs, Effect, Entry, FlagAction, Message, Pane, State, Tone, Tool,
};
