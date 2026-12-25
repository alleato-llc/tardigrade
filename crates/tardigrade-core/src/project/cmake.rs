//! CMake: configure a MinSizeRel build with link-time optimization in a
//! folder of tardigrade's own, build it, and ask CMake which executables
//! it made. `CMakeLists.txt` is a script, not settings, so tardigrade never
//! edits it: the build type and options are passed to the configure step.
//!
//! The executables come from CMake's File API: a query file in the build
//! folder asks the configure step to describe its targets, and the reply
//! names each executable's path. That is CMake's own account, for every
//! generator, so nothing is guessed from file names or times.
//!
//! No strip flag is passed: there is no portable one (`-s` is obsolete in
//! Apple's linker), and CMake has none of its own outside `install`.

use std::path::{Path, PathBuf};

/// The build folder, in the project root, unless chosen.
pub const BUILD_DIR: &str = "build-tardigrade";
/// The plain (Release) build's folder, for comparing against: its own,
/// since a CMake build folder remembers its build type.
pub const PLAIN_DIR: &str = "build-tardigrade-plain";

/// The flags, with what each does, for showing.
pub const FLAGS: [(&str, &str); 3] = [
    (
        "-DCMAKE_BUILD_TYPE=MinSizeRel",
        "CMake's size build type: -Os, and no debug information.",
    ),
    (
        "-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON",
        "Link-time optimization, where the compiler supports it. Turn it off with -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF after --.",
    ),
    (
        "-B build-tardigrade",
        "A build folder of its own, so an existing build is left alone.",
    ),
];

/// The configure step's arguments, with `toolchain` for cross-compiling
/// and `extra` (already checked) last, so a `-D` there wins over
/// tardigrade's. `plain` configures CMake's Release, without link-time
/// optimization, for comparing against.
pub fn configure_args(
    build_dir: &str,
    extra: &[String],
    plain: bool,
    toolchain: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "-S".to_string(),
        ".".to_string(),
        "-B".to_string(),
        build_dir.to_string(),
    ];
    if plain {
        args.push("-DCMAKE_BUILD_TYPE=Release".to_string());
    } else {
        args.push("-DCMAKE_BUILD_TYPE=MinSizeRel".to_string());
        args.push("-DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON".to_string());
    }
    if let Some(t) = toolchain {
        args.extend(["--toolchain".to_string(), t.to_string()]);
    }
    args.extend(extra.iter().cloned());
    args
}

/// The build step's arguments. `--config` picks the build type for the
/// generators that hold several (Xcode, Visual Studio); others ignore it.
pub fn build_args(build_dir: &str, plain: bool) -> Vec<String> {
    vec![
        "--build".to_string(),
        build_dir.to_string(),
        "--config".to_string(),
        if plain { "Release" } else { "MinSizeRel" }.to_string(),
    ]
}

/// The project's name from `project(NAME ...)` in `CMakeLists.txt`.
pub fn name(lists: &str) -> Option<String> {
    lists.lines().find_map(|line| {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        let rest = lower.strip_prefix("project")?.trim_start();
        rest.strip_prefix('(')?;
        let start = line.len() - rest.len() + 1;
        let name = line[start..]
            .split(|c: char| c.is_whitespace() || c == ')')
            .find(|w| !w.is_empty())?;
        Some(name.trim_matches('"').to_string())
    })
}

/// Ask the configure step to describe its targets (CMake's File API).
pub fn ask_for_codemodel(build_dir: &Path) -> std::io::Result<()> {
    let query = build_dir.join(".cmake/api/v1/query");
    std::fs::create_dir_all(&query)?;
    std::fs::write(query.join("codemodel-v2"), b"")
}

/// The executables CMake's reply names for the MinSizeRel configuration
/// (or the only one there is), as absolute paths.
pub fn executables(build_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let reply = build_dir.join(".cmake/api/v1/reply");
    let read = |name: &str| -> Result<serde_json::Value, String> {
        let path = reply.join(name);
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("CMake's reply {}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("CMake's reply {}: {e}", path.display()))
    };
    // The newest index is the reply to this configure.
    let mut indexes: Vec<String> = std::fs::read_dir(&reply)
        .map_err(|e| {
            format!(
                "CMake did not describe the build ({}): {e}",
                reply.display()
            )
        })?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("index-") && n.ends_with(".json"))
        .collect();
    indexes.sort();
    let index = read(indexes.last().ok_or("CMake did not describe the build")?)?;
    let codemodel = index["objects"]
        .as_array()
        .and_then(|o| o.iter().find(|o| o["kind"] == "codemodel"))
        .and_then(|o| o["jsonFile"].as_str())
        .ok_or("CMake's reply has no codemodel")?;
    let codemodel = read(codemodel)?;
    let configs = codemodel["configurations"]
        .as_array()
        .ok_or("CMake's codemodel has no configurations")?;
    let config = configs
        .iter()
        .find(|c| c["name"] == "MinSizeRel" || c["name"] == "Release")
        .or_else(|| configs.first())
        .ok_or("CMake's codemodel has no configurations")?;
    let mut found = Vec::new();
    for target in config["targets"].as_array().into_iter().flatten() {
        let Some(file) = target["jsonFile"].as_str() else {
            continue;
        };
        let target = read(file)?;
        if target["type"] != "EXECUTABLE" {
            continue;
        }
        for artifact in target["artifacts"].as_array().into_iter().flatten() {
            if let Some(path) = artifact["path"].as_str() {
                let path = Path::new(path);
                found.push(if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    build_dir.join(path)
                });
            }
        }
    }
    found.sort();
    Ok(found)
}
