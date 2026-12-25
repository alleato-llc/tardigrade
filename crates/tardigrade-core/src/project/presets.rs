//! CMake: a size preset in `CMakePresets.json`, written in and taken back
//! out exactly, as Rust's release flags are in `Cargo.toml`.
//!
//! JSON has no comments to mark a line with, so the edit is textual and
//! exact instead: install inserts a fixed block of text (the presets below,
//! at a fixed indentation) into the `configurePresets` and `buildPresets`
//! arrays, adding an array, or the whole file, if there is none; remove
//! deletes exactly that text, and a file tardigrade made goes when its
//! presets do. Everything else in the file keeps its bytes. If the block
//! was edited by hand it no longer matches, and remove refuses rather than
//! guess. Every result is parsed back before it is returned.
//!
//! Use the preset with
//! `cmake --preset tardigrade-min-size && cmake --build --preset tardigrade-min-size`.

/// The presets file, in the project root.
pub const FILE: &str = "CMakePresets.json";
/// The presets' name.
pub const NAME: &str = "tardigrade-min-size";

/// The configure preset, as inserted (four spaces in, inside its array).
const CONFIGURE: &str = r#"    {
      "name": "tardigrade-min-size",
      "displayName": "Small binaries (tardigrade)",
      "description": "Added by tardigrade: MinSizeRel with link-time optimization. tardigrade flags remove takes it out.",
      "binaryDir": "${sourceDir}/build-tardigrade",
      "cacheVariables": {
        "CMAKE_BUILD_TYPE": "MinSizeRel",
        "CMAKE_INTERPROCEDURAL_OPTIMIZATION": "ON"
      }
    }"#;

/// The build preset, as inserted.
const BUILD: &str = r#"    {
      "name": "tardigrade-min-size",
      "description": "Added by tardigrade. tardigrade flags remove takes it out.",
      "configurePreset": "tardigrade-min-size",
      "configuration": "MinSizeRel"
    }"#;

/// The arrays and what goes in each.
const ARRAYS: [(&str, &str); 2] = [("configurePresets", CONFIGURE), ("buildPresets", BUILD)];

/// The file tardigrade writes when there is none.
fn new_file() -> String {
    format!(
        "{{\n  \"version\": 3,\n  \"configurePresets\": [\n{CONFIGURE}\n  ],\n  \"buildPresets\": [\n{BUILD}\n  ]\n}}\n"
    )
}

/// The ways a block can have been inserted into one array, most specific
/// first: with the array itself, into an empty array, before other items.
fn insertions(key: &str, block: &str) -> [String; 3] {
    [
        format!("\n  \"{key}\": [\n{block}\n  ],"),
        format!("\n{block}\n  "),
        format!("\n{block},"),
    ]
}

/// The presets as they would be inserted, for showing.
pub fn preview() -> String {
    format!("\"configurePresets\": [\n{CONFIGURE}\n]\n\"buildPresets\": [\n{BUILD}\n]")
}

/// Whether `file` (the presets file's text, if there is one) holds
/// tardigrade's configure preset.
pub fn installed(file: Option<&str>) -> Result<bool, String> {
    let Some(text) = file else {
        return Ok(false);
    };
    Ok(names(&parse(text)?, "configurePresets")
        .iter()
        .any(|n| n == NAME))
}

/// The presets file with tardigrade's presets in it; `file` is its text,
/// none if there is no file yet.
pub fn install(file: Option<&str>) -> Result<String, String> {
    let Some(text) = file else {
        return Ok(new_file());
    };
    let json = parse(text)?;
    let version = json["version"].as_u64().unwrap_or(0);
    if version < 3 {
        return Err(format!(
            "{FILE} is version {version}; tardigrade's preset needs version 3 (CMake 3.21) or later, where a preset may leave out its generator."
        ));
    }
    let mut out = text.to_string();
    for (key, block) in ARRAYS {
        if names(&json, key).iter().any(|n| n == NAME) {
            if out.contains(block) {
                continue; // already installed
            }
            return Err(format!(
                "{FILE} has a {key} entry named {NAME} that tardigrade did not write (or that was edited); rename or remove it first."
            ));
        }
        let [with_array, into_empty, before_items] = insertions(key, block);
        out = match array_start(&out, key)? {
            Some(at) => {
                let rest = out[at + 1..].trim_start();
                let insert = if rest.starts_with(']') {
                    into_empty
                } else {
                    before_items
                };
                format!("{}{insert}{}", &out[..at + 1], &out[at + 1..])
            }
            None => {
                let at = out
                    .find('{')
                    .ok_or_else(|| format!("{FILE} is not a JSON object"))?;
                format!("{}{with_array}{}", &out[..at + 1], &out[at + 1..])
            }
        };
    }
    check(&out, true)?;
    Ok(out)
}

/// The presets file without tardigrade's presets: none if tardigrade made
/// the file and nothing else is in it (so it goes).
///
/// The same text can come from more than one insertion (into an empty
/// array, or with the array itself), so remove does not guess: of every
/// way of taking the blocks out, it keeps the one that installing into
/// gives back exactly this file. Remove is then the inverse of install by
/// construction, and a file edited in a way install could not have made is
/// refused.
pub fn remove(file: Option<&str>) -> Result<Option<String>, String> {
    let Some(text) = file else {
        return Ok(None);
    };
    if text == new_file() {
        return Ok(None);
    }
    if !installed(Some(text))? {
        return Ok(Some(text.to_string()));
    }
    let [(key_a, block_a), (key_b, block_b)] = ARRAYS;
    for a in insertions(key_a, block_a) {
        let Some(first) = without(text, &a) else {
            continue;
        };
        for b in insertions(key_b, block_b) {
            let Some(candidate) = without(&first, &b) else {
                continue;
            };
            if install(Some(&candidate)).ok().as_deref() == Some(text) {
                return Ok(Some(candidate));
            }
        }
    }
    Err(format!(
        "{FILE}'s {NAME} preset was edited by hand, so tardigrade cannot tell exactly what it wrote; remove it by hand"
    ))
}

/// `text` without the first `piece`, if it is there.
fn without(text: &str, piece: &str) -> Option<String> {
    text.contains(piece).then(|| text.replacen(piece, "", 1))
}

/// Parse `text` and require tardigrade's presets to be there or not.
fn check(text: &str, present: bool) -> Result<(), String> {
    let json = parse(text)?;
    for (key, _) in ARRAYS {
        let there = names(&json, key).iter().any(|n| n == NAME);
        if there != present {
            return Err(if present {
                format!("adding the preset to {FILE} did not work; the file is left as it was")
            } else {
                format!(
                    "{FILE}'s {NAME} preset in {key} was edited by hand, so tardigrade cannot tell exactly what it wrote; remove it by hand"
                )
            });
        }
    }
    Ok(())
}

fn parse(text: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(text).map_err(|e| format!("{FILE} does not read as JSON: {e}"))
}

fn names(json: &serde_json::Value, key: &str) -> Vec<String> {
    json[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str().map(String::from))
        .collect()
}

/// The byte offset of the `[` that opens the top-level `key`'s array, if
/// the key is there; an error if it is there but not an array.
fn array_start(text: &str, key: &str) -> Result<Option<usize>, String> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let start = i + 1;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let string = &text[start..i.min(text.len())];
                if depth == 1 && string == key {
                    // A key when a colon follows.
                    let after = text[i + 1..].trim_start();
                    if let Some(value) = after.strip_prefix(':') {
                        let value = value.trim_start();
                        let at = text.len() - value.len();
                        return if value.starts_with('[') {
                            Ok(Some(at))
                        } else {
                            Err(format!("{key} in {FILE} is not a list"))
                        };
                    }
                }
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    Ok(None)
}
