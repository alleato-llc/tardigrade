//! Rust: the release-profile settings that make a binary small, written
//! into (and taken back out of) a workspace's `Cargo.toml`, or passed to
//! one build with `--config`.
//!
//! Installing writes each chosen setting into `[profile.release]` with a
//! comment that says tardigrade put it there and what it replaced:
//!
//! ```toml
//! [profile.release] # tardigrade: added
//! opt-level = "z" # tardigrade: was 3 # keep it fast
//! lto = true # tardigrade: added
//! ```
//!
//! Removing undoes exactly those lines: a replaced value comes back as it
//! was written (its own comment included), an added one goes, and a table
//! tardigrade added goes once it is empty. Nothing else in the manifest is
//! touched: it is edited with `toml_edit`, which keeps comments, order and
//! layout.

use toml_edit::{DocumentMut, Item, Table, Value};

/// The comment that marks a line as tardigrade's.
pub const MARK: &str = "# tardigrade:";

/// One value a setting can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What it is called in the window and on the command line.
    pub label: &'static str,
    /// The value as TOML.
    pub toml: &'static str,
}

/// One release-profile setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Knob {
    /// The key in `[profile.release]`.
    pub key: &'static str,
    /// A short label.
    pub label: &'static str,
    /// What it costs and buys.
    pub help: &'static str,
    /// The values it can take; the first is the usual one.
    pub choices: &'static [Choice],
    /// Whether it is chosen unless the user says otherwise.
    pub default: bool,
}

/// Every setting tardigrade knows, in the order they are written.
pub const KNOBS: [Knob; 5] = [
    Knob {
        key: "opt-level",
        label: "Optimize for size",
        help: "\"z\" makes the smallest code; \"s\" keeps loop vectorization; 3 is Cargo's own release level, for speed.",
        choices: &[
            Choice { label: "z", toml: "\"z\"" },
            Choice { label: "s", toml: "\"s\"" },
            Choice { label: "3", toml: "3" },
        ],
        default: true,
    },
    Knob {
        key: "lto",
        label: "Link-time optimization",
        help: "Optimizes across crates at link time: smaller and often faster, slower to build. Thin is quicker, fat is smaller.",
        choices: &[
            Choice { label: "fat", toml: "true" },
            Choice { label: "thin", toml: "\"thin\"" },
        ],
        default: true,
    },
    Knob {
        key: "codegen-units",
        label: "One codegen unit",
        help: "Lets the optimizer see each crate whole: smaller, but no parallel code generation, so slower to build.",
        choices: &[Choice { label: "1", toml: "1" }],
        default: true,
    },
    Knob {
        key: "strip",
        label: "Strip symbols",
        help: "Removes the symbol table: smaller, but backtraces and profilers lose function names. Debuginfo strips only debug information.",
        choices: &[
            Choice { label: "symbols", toml: "true" },
            Choice { label: "debuginfo", toml: "\"debuginfo\"" },
        ],
        default: true,
    },
    Knob {
        key: "panic",
        label: "Abort on panic",
        help: "Drops the unwinding machinery: smaller, but a panic ends the process at once, destructors do not run, and catch_unwind stops working. Off unless you choose it.",
        choices: &[Choice { label: "abort", toml: "\"abort\"" }],
        default: false,
    },
];

/// Which settings to write, and with which value: one pick per [`KNOBS`]
/// entry, an index into its choices, or none to leave it alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// The pick for each knob, in [`KNOBS`] order.
    pub picks: [Option<usize>; KNOBS.len()],
}

impl Default for Tuning {
    fn default() -> Self {
        let mut picks = [None; KNOBS.len()];
        for (pick, knob) in picks.iter_mut().zip(KNOBS) {
            *pick = knob.default.then_some(0);
        }
        Tuning { picks }
    }
}

impl Tuning {
    /// No setting chosen.
    pub fn none() -> Tuning {
        Tuning {
            picks: [None; KNOBS.len()],
        }
    }

    /// The knob with `key`, by index.
    pub fn index(key: &str) -> Option<usize> {
        KNOBS.iter().position(|k| k.key == key)
    }

    /// Pick `choice` for the knob with `key` (none: leave it alone).
    /// Fails when there is no such knob or choice.
    pub fn pick(&mut self, key: &str, choice: Option<&str>) -> Result<(), String> {
        let i =
            Tuning::index(key).ok_or_else(|| format!("{key} is not a setting tardigrade knows"))?;
        self.picks[i] = match choice {
            None => None,
            Some(label) => Some(
                KNOBS[i]
                    .choices
                    .iter()
                    .position(|c| c.label == label)
                    .ok_or_else(|| {
                        let labels: Vec<&str> = KNOBS[i].choices.iter().map(|c| c.label).collect();
                        format!("{key} takes {}, not {label}", labels.join(", "))
                    })?,
            ),
        };
        Ok(())
    }

    /// The chosen settings, in order.
    pub fn chosen(&self) -> impl Iterator<Item = (&'static Knob, &'static Choice)> + '_ {
        KNOBS
            .iter()
            .zip(self.picks)
            .filter_map(|(k, p)| p.map(|p| (k, &k.choices[p])))
    }

    /// The chosen settings as `--config` arguments for one `cargo build`.
    pub fn config_args(&self) -> Vec<String> {
        self.chosen()
            .flat_map(|(k, c)| {
                [
                    "--config".to_string(),
                    format!("profile.release.{}={}", k.key, c.toml),
                ]
            })
            .collect()
    }
}

/// What a manifest says about one knob.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnobState {
    /// The value as written, if the key is there.
    pub current: Option<String>,
    /// Whether tardigrade wrote it.
    pub managed: bool,
}

/// What `manifest` says about every knob, in [`KNOBS`] order.
pub fn status(manifest: &str) -> Result<Vec<KnobState>, String> {
    let doc = parse(manifest)?;
    let release = doc
        .get("profile")
        .and_then(|p| p.get("release"))
        .and_then(Item::as_table_like);
    Ok(KNOBS
        .iter()
        .map(
            |k| match release.and_then(|r| r.get(k.key)).and_then(Item::as_value) {
                Some(v) => KnobState {
                    current: Some(bare(v)),
                    managed: mark(v).is_some(),
                },
                None => KnobState {
                    current: None,
                    managed: false,
                },
            },
        )
        .collect())
}

/// Whether any line in `manifest` is tardigrade's.
pub fn installed(manifest: &str) -> Result<bool, String> {
    Ok(status(manifest)?.iter().any(|s| s.managed))
}

/// `manifest` with `tuning` written into `[profile.release]`.
pub fn install(manifest: &str, tuning: &Tuning) -> Result<String, String> {
    let mut doc = parse(manifest)?;
    let release = release_table(&mut doc)?;
    for (knob, choice) in tuning.chosen() {
        let new: Value = choice
            .toml
            .parse()
            .map_err(|e| format!("{}: {e}", knob.key))?;
        // What the line holds now, unless tardigrade wrote it: reinstalling
        // keeps the record of what the user had.
        let was = match release.get(knob.key).and_then(Item::as_value) {
            Some(v) => match mark(v) {
                Some(record) => record,
                None => format!("was {}", v.to_string().trim()),
            },
            None => match release.get(knob.key) {
                Some(_) => {
                    return Err(format!(
                        "{} in [profile.release] is not a plain value; change it by hand",
                        knob.key
                    ))
                }
                None => "added".to_string(),
            },
        };
        release.insert(
            knob.key,
            Item::Value(new.decorated(" ", format!(" {MARK} {was}"))),
        );
    }
    Ok(doc.to_string())
}

/// `manifest` with every line tardigrade wrote taken back out.
pub fn remove(manifest: &str) -> Result<String, String> {
    let mut doc = parse(manifest)?;
    let Some(profile) = doc.get_mut("profile").and_then(Item::as_table_mut) else {
        return Ok(manifest.to_string());
    };
    let Some(release) = profile.get_mut("release").and_then(Item::as_table_mut) else {
        return Ok(manifest.to_string());
    };
    let keys: Vec<String> = release.iter().map(|(k, _)| k.to_string()).collect();
    for key in keys {
        let Some(record) = release.get(&key).and_then(Item::as_value).and_then(mark) else {
            continue;
        };
        match record.strip_prefix("was ") {
            Some(old) => {
                // Read back as a line of TOML, so its own comment returns
                // with it.
                let line: DocumentMut = format!("x = {old}\n")
                    .parse()
                    .map_err(|e| format!("the record of {key} does not read: {e}"))?;
                release.insert(&key, line["x"].clone());
            }
            None => {
                release.remove(&key);
            }
        }
    }
    let added = table_mark(release).is_some();
    if added && release.is_empty() {
        profile.remove("release");
    }
    if profile.is_empty() {
        doc.remove("profile");
    }
    Ok(doc.to_string())
}

/// The `[profile.release]` table of `manifest` as text, for showing.
pub fn release_text(manifest: &str) -> Option<String> {
    let doc: DocumentMut = manifest.parse().ok()?;
    let release = doc.get("profile")?.get("release")?.as_table()?;
    let mut lone = DocumentMut::new();
    let mut profile = Table::new();
    profile.set_implicit(true);
    profile.insert("release", Item::Table(release.clone()));
    lone.insert("profile", Item::Table(profile));
    Some(lone.to_string().trim().to_string())
}

fn parse(manifest: &str) -> Result<DocumentMut, String> {
    manifest
        .parse()
        .map_err(|e| format!("Cargo.toml does not read as TOML: {e}"))
}

/// The `[profile.release]` table, made (and marked) if there is none.
fn release_table(doc: &mut DocumentMut) -> Result<&mut Table, String> {
    let profile = doc.entry("profile").or_insert_with(|| {
        let mut t = Table::new();
        t.set_implicit(true);
        Item::Table(t)
    });
    let profile = profile
        .as_table_mut()
        .ok_or("[profile] is not a table; change it by hand")?;
    let release = profile.entry("release").or_insert_with(|| {
        let mut t = Table::new();
        t.decor_mut().set_suffix(format!(" {MARK} added"));
        Item::Table(t)
    });
    release
        .as_table_mut()
        .ok_or_else(|| "[profile.release] is written inline; change it by hand".to_string())
}

/// The value without its comment or spacing.
fn bare(v: &Value) -> String {
    let mut v = v.clone();
    v.decor_mut().clear();
    v.to_string()
}

/// tardigrade's record on a value (`was 3`, `added`), if it wrote it.
fn mark(v: &Value) -> Option<String> {
    let suffix = v.decor().suffix()?.as_str()?.trim();
    suffix.strip_prefix(MARK).map(|r| r.trim().to_string())
}

fn table_mark(t: &Table) -> Option<String> {
    let suffix = t.decor().suffix()?.as_str()?.trim();
    suffix.strip_prefix(MARK).map(|r| r.trim().to_string())
}
