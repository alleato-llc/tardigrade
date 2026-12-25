//! Zig: `zig build` in ReleaseSmall. `build.zig` is a program, not
//! settings, so tardigrade never edits it: the mode is passed to the build.
//!
//! `-Doptimize` exists only when `build.zig` asks for it with
//! `b.standardOptimizeOption` (as `zig init`'s does); a build that does not
//! fails with Zig's own message, which is passed through.

/// The flags, with what each does, for showing.
pub const FLAGS: [(&str, &str); 2] = [
    (
        "-Doptimize=ReleaseSmall",
        "Optimizes for size, with runtime safety checks off and no debug information.",
    ),
    (
        "--prefix zig-out",
        "Where the executables are installed (zig-out/bin), and found.",
    ),
];

/// The `zig build` arguments, installing into `prefix`, for `target` when
/// given, with `extra` (already checked) after. `plain` builds
/// ReleaseFast, Zig's speed release, for comparing against.
pub fn args(prefix: &str, extra: &[String], plain: bool, target: Option<&str>) -> Vec<String> {
    let mode = if plain { "ReleaseFast" } else { "ReleaseSmall" };
    let mut args = vec![
        "build".to_string(),
        format!("-Doptimize={mode}"),
        "--prefix".to_string(),
        prefix.to_string(),
    ];
    if let Some(t) = target {
        args.push(format!("-Dtarget={t}"));
    }
    args.extend(extra.iter().cloned());
    args
}

/// The project's name from `build.zig.zon` (`.name = .demo`, or
/// `.name = "demo"` before Zig 0.14), if it says.
pub fn name(zon: &str) -> Option<String> {
    zon.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(".name")?.trim_start();
        let value = rest.strip_prefix('=')?.trim().trim_end_matches(',').trim();
        let value = value
            .strip_prefix('.')
            .unwrap_or(value)
            .trim_matches('"')
            .trim_start_matches("@\"")
            .trim_end_matches('"');
        (!value.is_empty()).then(|| value.to_string())
    })
}
