//! Turning files and [`Options`] into the UPX runs that will happen, or a
//! sentence saying why not. This is the only place a request is validated:
//! the window shows what [`plan`] returns and runs exactly those jobs.
//!
//! One job per file. UPX takes many files at once, but `-o` names a single
//! output, and one run per file also gives each file its own result.

use std::path::{Path, PathBuf};

use crate::pack::options::{Options, Output, Switch};
use crate::storage::Probe;
use crate::words;

/// One UPX run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// The file UPX is given.
    pub file: PathBuf,
    /// Where the result is written, when it is not the file itself.
    pub output: Option<PathBuf>,
    /// The arguments, without the program: the options, `--`, the file.
    pub args: Vec<String>,
    /// Something to know before relying on the result.
    pub warning: Option<String>,
}

impl Job {
    /// The command as a line a POSIX shell would run the same way, with
    /// `program` as the program.
    pub fn command_line(&self, program: &str) -> String {
        let mut words = vec![program.to_string()];
        words.extend(self.args.iter().cloned());
        words::join(&words)
    }
}

/// The jobs for `files` under `options`, checking the filesystem through
/// `fs`. Refused, with a sentence for the user, when:
///
/// - there are no files;
/// - compressing, a file is a macOS program for Apple silicon (arm64),
///   which UPX's output cannot run as ([`super::macho`] says why);
/// - the extra arguments do not split, hold a word that is not an option,
///   or choose the output themselves (`-o`, `-k`, `--backup`,
///   `--no-backup`), which is what the Output choice is for;
/// - copying to a folder, and the folder is not chosen or not a folder, a
///   copy would land on its original, two files share a name, or a copy
///   exists and replacing it was not asked for.
pub fn plan(files: &[PathBuf], options: &Options, fs: &dyn Probe) -> Result<Vec<Job>, String> {
    if files.is_empty() {
        return Err("Add a file to work on.".into());
    }
    let extra = words::split(&options.extra)
        .map_err(|why| format!("The extra arguments do not read: {why}."))?;
    for word in &extra {
        check_extra(word)?;
    }
    let base = options
        .args()
        .map_err(|why| format!("The extra arguments do not read: {why}."))?;

    let mode = options.mode;
    let output = if mode.writes() {
        options.output
    } else {
        Output::InPlace
    };
    let folder = PathBuf::from(options.folder.trim());
    if output == Output::Folder {
        if options.folder.trim().is_empty() {
            return Err("Choose a folder for the copies.".into());
        }
        if !fs.is_dir(&folder) {
            return Err(format!("{} is not a folder.", folder.display()));
        }
    }

    let mut jobs = Vec::with_capacity(files.len());
    let mut names = std::collections::HashSet::new();
    for file in files {
        let mut warning = None;
        if mode == crate::pack::Mode::Compress {
            warning = macos_check(file, fs)?;
        }
        let mut args = base.clone();
        let mut target = None;
        match output {
            Output::InPlace => {}
            Output::Backup => args.push("-k".into()),
            Output::Folder => {
                let name = file
                    .file_name()
                    .ok_or_else(|| format!("{} is not a file.", file.display()))?;
                if !names.insert(name.to_os_string()) {
                    return Err(format!(
                        "Two files are named {}, and their copies would land on each other in the folder.",
                        name.to_string_lossy()
                    ));
                }
                let copy = folder.join(name);
                if fs.same_file(&copy, file) {
                    return Err(format!(
                        "{} is already in that folder: its copy would replace it. Choose another folder, or In place.",
                        name.to_string_lossy()
                    ));
                }
                if fs.exists(&copy) && !options.on(Switch::ForceOverwrite) {
                    return Err(format!(
                        "{} already exists. Turn on \u{201c}Replace an output file that already exists\u{201d} to replace it.",
                        copy.display()
                    ));
                }
                args.push("-o".into());
                args.push(path_arg(&copy)?);
                target = Some(copy);
            }
        }
        // Everything after `--` is a file, so a file named `-9` is a file.
        args.push("--".into());
        args.push(path_arg(file)?);
        jobs.push(Job {
            file: file.clone(),
            output: target,
            args,
            warning,
        });
    }
    Ok(jobs)
}

/// Refuse a macOS program UPX's output cannot run as; warn about one it
/// probably cannot.
fn macos_check(file: &Path, fs: &dyn Probe) -> Result<Option<String>, String> {
    use crate::pack::macho;
    let Some(types) = fs
        .head(file, macho::HEAD)
        .and_then(|h| macho::cpu_types(&h))
    else {
        return Ok(None);
    };
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| file.display().to_string());
    if types.contains(&macho::ARM64) {
        return Err(format!(
            "{name} is a macOS program for Apple silicon, and packed by UPX it would not run: UPX makes a static executable of it, which Apple silicon refuses to start. Leave it unpacked, or pack a Linux or Windows build (build one with --target)."
        ));
    }
    if types.contains(&macho::X86_64) {
        return Ok(Some(format!(
            "{name} is an Intel macOS program. Packed by UPX, such programs crashed at launch under Rosetta in tardigrade's tests: run it before relying on it."
        )));
    }
    Ok(None)
}

/// One extra word, refused if it is not an option or if it takes over a
/// choice tardigrade makes per file.
fn check_extra(word: &str) -> Result<(), String> {
    if !word.starts_with('-') || word == "-" || word == "--" {
        return Err(format!(
            "The extra arguments are for options, and {} is not one. Add files with Add files.",
            words::quote(word)
        ));
    }
    let takes_output = word.starts_with("-o")
        || word.starts_with("--output")
        || matches!(word, "-k" | "--backup" | "--no-backup");
    if takes_output {
        return Err(format!(
            "Choose where the result goes with Output, not {}: tardigrade runs UPX once per file and names each output itself.",
            words::quote(word)
        ));
    }
    // A bundle of short flags (`-kq`) could hide `-k` or `-o`.
    let bundle = !word.starts_with("--")
        && word.len() > 2
        && word[1..].chars().all(|c| c.is_ascii_alphabetic());
    if bundle && word[1..].contains(['k', 'o']) {
        return Err(format!(
            "Write {} as separate flags: a -k or -o in it would take over the Output choice.",
            words::quote(word)
        ));
    }
    if matches!(
        word,
        "-h" | "--help" | "-L" | "--license" | "-V" | "--version"
    ) {
        return Err(format!(
            "{} prints UPX's own text instead of working on the files.",
            words::quote(word)
        ));
    }
    Ok(())
}

/// A path as an argument. UPX takes its arguments as text, and a path that
/// is not valid UTF-8 would be shown to the user as something else than
/// what runs, so it is refused rather than mangled.
fn path_arg(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_string)
        .ok_or_else(|| format!("{} has a name that is not valid UTF-8.", path.display()))
}
