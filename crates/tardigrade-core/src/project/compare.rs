//! The size report: build a project several ways and measure what each
//! build made, so the cost of every size flag (slower builds, no unwinding,
//! nightly) can be weighed against the bytes it saves.
//!
//! Every row is a real build, measured right after it finishes (the builds
//! write to the same places, so a later one replaces an earlier one's
//! executables). For Rust: the plain release build, then each chosen
//! setting on its own, then all of them, then the nightly tier if asked.
//! For the other languages: plain, then with the size flags. Each Rust row
//! rebuilds every dependency, since the profile changes: on a large project
//! the report takes as long as that many clean builds.

use super::build::{self, Request};
use super::rust::Tuning;
use super::{Language, Project};

/// One build and what it made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// What was built: `plain`, a setting such as `opt-level = "z"`,
    /// `all`, or `nightly`.
    pub label: String,
    /// Each executable's file name and size in bytes, in the order built.
    pub sizes: Vec<(String, u64)>,
}

/// The rows, plain first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    /// The project's language, for the plain row's name.
    pub language: Language,
    /// The builds, in the order run.
    pub rows: Vec<Row>,
}

/// The variants to build for `request`: label and request.
pub fn variants(project: &Project, request: &Request) -> Vec<(String, Request)> {
    let plain = Request {
        plain: true,
        nightly: false,
        ..request.clone()
    };
    let tuned = Request {
        nightly: false,
        ..request.clone()
    };
    let mut out = vec![("plain".to_string(), plain)];
    if project.language == Language::Rust {
        let chosen: Vec<_> = request.tuning.chosen().collect();
        // A single setting is worth its own row only when there are others
        // to tell it apart from.
        if chosen.len() > 1 {
            for (knob, choice) in chosen {
                let mut alone = Tuning::none();
                let index = Tuning::index(knob.key).expect("a known knob");
                alone.picks[index] = request.tuning.picks[index];
                out.push((
                    format!("{} = {}", knob.key, choice.toml),
                    Request {
                        tuning: alone,
                        ..tuned.clone()
                    },
                ));
            }
        }
    }
    out.push(("all".to_string(), tuned));
    if request.nightly {
        out.push(("nightly".to_string(), request.clone()));
    }
    out
}

/// Build every variant of `request` for `project`, in order, handing the
/// tools' output to `log`, and measure what each made. Stops at the first
/// build that fails.
pub fn compare(
    project: &Project,
    request: &Request,
    log: &(dyn Fn(&str) + Sync),
) -> Result<Comparison, String> {
    let mut rows = Vec::new();
    for (label, variant) in variants(project, request) {
        let b = build::plan(project, &variant)?;
        log(&format!("--- {label}"));
        let executables = build::run_with(&b, log)?;
        let sizes = executables
            .iter()
            .map(|path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                (name, size)
            })
            .collect();
        rows.push(Row { label, sizes });
    }
    Ok(Comparison {
        language: project.language,
        rows,
    })
}
