//! The tardigrade engine: everything the frontends do that is not drawing
//! or parsing a command line. Two halves:
//!
//! - [`project`]: what language a folder is, building it with the flags
//!   that make a small binary ([`project::build`]), and writing those flags
//!   into a Rust project and taking them back out ([`project::rust`]).
//! - [`pack`]: packing executables with UPX: the options, the plan (the
//!   only place a pack request is validated), running it, reading UPX's
//!   output.
//!
//! Shared: [`report`] (every sentence a frontend shows), [`words`]
//! (splitting typed arguments, quoting commands for show), [`storage`]
//! (the filesystem questions the plan asks, and atomic writes), and
//! [`settings`] (which UPX to use).
//!
//! UPX and the build tools are never run through a shell. The only files
//! tardigrade writes itself are its settings and, when asked, a Rust
//! project's `Cargo.toml`.

#![forbid(unsafe_code)]

pub mod pack;
pub mod project;
pub mod report;
pub mod settings;
pub mod storage;
pub mod words;

pub use pack::{
    plan, upx, Group, Icons, Job, Level, Method, Mode, Options, Outcome, Output, Overlay, Sizes,
    Status, Switch, Tri, Upx,
};
pub use project::{Language, Project};
