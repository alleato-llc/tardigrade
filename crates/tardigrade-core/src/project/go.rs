//! Go: the build flags that make a binary small. Go keeps no build flags
//! in `go.mod`, so these are only ever passed to one `go build`.

/// The flags, with what each does, for showing.
pub const FLAGS: [(&str, &str); 2] = [
    (
        "-trimpath",
        "Leaves the build machine's folders out of the binary.",
    ),
    (
        "-ldflags=-s -w",
        "Strips the symbol table (-s) and the DWARF debug information (-w): smaller, but debuggers and stack traces see less.",
    ),
];

/// The `go build` arguments, with `ldflags` added to the linker flags,
/// `extra` (already checked) after the flags, then `packages` (`./...`
/// when none). `plain` leaves out the size flags (the user's `ldflags`
/// stay), for comparing against.
pub fn args(
    out: &str,
    ldflags: &str,
    extra: &[String],
    packages: &[String],
    plain: bool,
) -> Vec<String> {
    let mut link = if plain {
        String::new()
    } else {
        "-s -w".to_string()
    };
    if !ldflags.trim().is_empty() {
        if !link.is_empty() {
            link.push(' ');
        }
        link.push_str(ldflags.trim());
    }
    let mut args = vec!["build".to_string()];
    if !plain {
        args.push("-trimpath".to_string());
    }
    if !link.is_empty() {
        args.push(format!("-ldflags={link}"));
    }
    args.extend(["-o".to_string(), out.to_string()]);
    args.extend(extra.iter().cloned());
    if packages.is_empty() {
        args.push("./...".into());
    } else {
        args.extend(packages.iter().cloned());
    }
    args
}
