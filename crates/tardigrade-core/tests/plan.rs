//! The arguments options become, and what `plan` runs or refuses.

use std::path::PathBuf;

use tardigrade_core::storage::Memory;
use tardigrade_core::{
    plan, words, Icons, Level, Method, Mode, Options, Output, Overlay, Switch, Tri,
};

fn files(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn disk() -> Memory {
    Memory::new(
        &["/in/app", "/in/tool.exe", "/out/existing"],
        &["/in", "/out"],
    )
}

#[test]
fn the_defaults_keep_a_backup_and_pass_the_file_after_double_dash() {
    let jobs = plan(&files(&["/in/app"]), &Options::default(), &disk()).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].args, ["-k", "--", "/in/app"]);
    assert_eq!(jobs[0].output, None);
    assert_eq!(jobs[0].command_line("upx"), "upx -k -- /in/app");
}

#[test]
fn every_typed_choice_becomes_its_flag_in_a_fixed_order() {
    let mut o = Options {
        level: Level::UltraBrute,
        method: Method::Lzma,
        overlay: Overlay::Strip,
        output: Output::InPlace,
        compress_exports: Tri::Off,
        compress_icons: Icons::All,
        strip_relocs: Tri::On,
        keep_resource: " 3,4 ".into(),
        extra: "--no-env  --filter=0x49".into(),
        ..Options::default()
    };
    for s in Switch::ALL {
        o.set(s, true);
    }
    let args = o.args().unwrap();
    assert_eq!(
        args,
        [
            "--ultra-brute",
            "--lzma",
            "--overlay=strip",
            "-f",
            "--exact",
            "--all-methods",
            "--all-filters",
            "--force-overwrite",
            "--link",
            "--no-mode",
            "--no-owner",
            "--no-time",
            "--force-macos",
            "--preserve-build-id",
            "--8086",
            "--no-reloc",
            "--compress-resources=0",
            "--compress-exports=0",
            "--compress-icons=3",
            "--strip-relocs=1",
            "--keep-resource=3,4",
            "--no-env",
            "--filter=0x49",
        ]
    );
}

#[test]
fn levels_become_their_flags() {
    let flags: Vec<Option<String>> = Level::ALL.iter().map(|l| l.flag()).collect();
    assert_eq!(flags[0], None);
    assert_eq!(flags[1].as_deref(), Some("-1"));
    assert_eq!(flags[9].as_deref(), Some("-9"));
    assert_eq!(flags[10].as_deref(), Some("--best"));
    assert_eq!(flags[11].as_deref(), Some("--brute"));
}

#[test]
fn modes_other_than_compress_drop_what_does_not_apply() {
    let mut o = Options {
        mode: Mode::Decompress,
        level: Level::Fixed(9),
        method: Method::Lzma,
        overlay: Overlay::Skip,
        compress_icons: Icons::None,
        ..Options::default()
    };
    o.set(Switch::Force, true);
    o.set(Switch::NoTime, true);
    assert_eq!(o.args().unwrap(), ["-d", "--no-time"]);

    o.mode = Mode::Test;
    let jobs = plan(&files(&["/in/app"]), &o, &disk()).unwrap();
    // Test writes nothing, so no output choice applies either.
    assert_eq!(jobs[0].args, ["-t", "--", "/in/app"]);
    o.mode = Mode::List;
    assert_eq!(o.args().unwrap(), ["-l"]);
    o.mode = Mode::Info;
    assert_eq!(o.args().unwrap(), ["--fileinfo"]);
}

#[test]
fn one_job_per_file_in_order() {
    let o = Options {
        output: Output::InPlace,
        ..Options::default()
    };
    let jobs = plan(&files(&["/in/app", "/in/tool.exe"]), &o, &disk()).unwrap();
    let files: Vec<_> = jobs.iter().map(|j| j.file.clone()).collect();
    assert_eq!(
        files,
        [PathBuf::from("/in/app"), PathBuf::from("/in/tool.exe")]
    );
    assert_eq!(jobs[1].args, ["--", "/in/tool.exe"]);
}

#[test]
fn copies_go_into_the_folder_under_their_own_names() {
    let o = Options {
        output: Output::Folder,
        folder: "/out".into(),
        ..Options::default()
    };
    let jobs = plan(&files(&["/in/app", "/in/tool.exe"]), &o, &disk()).unwrap();
    assert_eq!(jobs[0].args, ["-o", "/out/app", "--", "/in/app"]);
    assert_eq!(jobs[0].output, Some(PathBuf::from("/out/app")));
    assert_eq!(jobs[1].output, Some(PathBuf::from("/out/tool.exe")));
}

fn refusal(files_: &[&str], o: &Options) -> String {
    plan(&files(files_), o, &disk()).unwrap_err()
}

#[test]
fn refuses_with_a_reason() {
    assert_eq!(refusal(&[], &Options::default()), "Add a file to work on.");

    let folder = |f: &str| Options {
        output: Output::Folder,
        folder: f.into(),
        ..Options::default()
    };
    assert_eq!(
        refusal(&["/in/app"], &folder("  ")),
        "Choose a folder for the copies."
    );
    assert!(refusal(&["/in/app"], &folder("/nowhere")).contains("is not a folder"));
    assert!(refusal(&["/in/app"], &folder("/in")).contains("its copy would replace it"));
    assert!(refusal(&["/in/app", "/out/app"], &folder("/out")).contains("Two files are named app"));
    assert!(refusal(&["/x/existing"], &folder("/out")).contains("already exists"));
    let mut overwrite = folder("/out");
    overwrite.set(Switch::ForceOverwrite, true);
    assert!(plan(&files(&["/x/existing"]), &overwrite, &disk()).is_ok());
}

#[test]
fn extra_arguments_are_options_and_leave_the_output_alone() {
    let with = |extra: &str| Options {
        extra: extra.into(),
        ..Options::default()
    };
    for bad in [
        "-o out",
        "-oout",
        "--output=x",
        "-k",
        "--backup",
        "--no-backup",
        "-qk",
        "-vo",
    ] {
        let why = refusal(&["/in/app"], &with(bad));
        assert!(
            why.contains("Output"),
            "{bad:?} should be refused for taking over the output: {why}"
        );
    }
    assert!(refusal(&["/in/app"], &with("other.exe")).contains("is not one"));
    assert!(refusal(&["/in/app"], &with("--")).contains("is not one"));
    assert!(refusal(&["/in/app"], &with("-V")).contains("prints UPX's own text"));
    assert!(refusal(&["/in/app"], &with("--filter='0x49")).contains("not closed"));
    // Short flags bundled without k or o, and attached values, are fine.
    let jobs = plan(&files(&["/in/app"]), &with("-qv --filter=0x49"), &disk()).unwrap();
    assert_eq!(
        jobs[0].args,
        ["-qv", "--filter=0x49", "-k", "--", "/in/app"]
    );
}

#[test]
fn words_split_like_a_shell_and_quote_back() {
    assert_eq!(words::split("").unwrap(), Vec::<String>::new());
    assert_eq!(
        words::split(r#"  a 'b c' "d \"e\" \\f" g\ h '' "#).unwrap(),
        ["a", "b c", r#"d "e" \f"#, "g h", ""]
    );
    assert_eq!(words::split(r#""a\nb""#).unwrap(), [r"a\nb"]);
    assert!(words::split("'open").is_err());
    assert!(words::split("\"open").is_err());
    assert!(words::split("end\\").is_err());

    for word in ["plain", "with space", "it's", "", "$HOME", "a\"b", "-o=x"] {
        let line = words::join(&[word, "next"]);
        assert_eq!(words::split(&line).unwrap(), [word, "next"], "{line}");
    }
    assert_eq!(
        words::quote("/opt/homebrew/bin/upx"),
        "/opt/homebrew/bin/upx"
    );
    assert_eq!(words::quote("My App"), "'My App'");
}

#[test]
fn a_file_that_looks_like_a_flag_is_still_a_file() {
    let fs = Memory::new(&["-9"], &[] as &[&str]);
    let o = Options {
        output: Output::InPlace,
        ..Options::default()
    };
    let jobs = plan(&files(&["-9"]), &o, &fs).unwrap();
    assert_eq!(jobs[0].args, ["--", "-9"]);
}

fn with_head(file: &str, head: Vec<u8>) -> Memory {
    let mut fs = disk();
    fs.files.insert(PathBuf::from(file));
    fs.heads.insert(PathBuf::from(file), head);
    fs
}

fn thin(cputype: u32) -> Vec<u8> {
    let mut h = vec![0xcf, 0xfa, 0xed, 0xfe];
    h.extend(cputype.to_le_bytes());
    h.extend([0; 24]);
    h
}

fn fat(cputypes: &[u32]) -> Vec<u8> {
    let mut h = vec![0xca, 0xfe, 0xba, 0xbe];
    h.extend((cputypes.len() as u32).to_be_bytes());
    for t in cputypes {
        h.extend(t.to_be_bytes());
        h.extend([0; 16]);
    }
    h
}

#[test]
fn macos_programs_for_apple_silicon_are_refused_and_intel_ones_warned_about() {
    use tardigrade_core::pack::macho::{ARM64, X86_64};
    let mut o = Options::default();
    o.set(Switch::ForceMacos, true);
    for head in [thin(ARM64), fat(&[X86_64, ARM64])] {
        let why = plan(&files(&["/in/mac"]), &o, &with_head("/in/mac", head)).unwrap_err();
        assert!(
            why.starts_with("mac is a macOS program for Apple silicon"),
            "{why}"
        );
        assert!(why.contains("--target"), "{why}");
    }
    let jobs = plan(
        &files(&["/in/mac"]),
        &o,
        &with_head("/in/mac", thin(X86_64)),
    )
    .unwrap();
    assert!(jobs[0]
        .warning
        .as_deref()
        .unwrap()
        .contains("crashed at launch under Rosetta"));
    // Only packing: testing or listing a macOS program is fine.
    let test = Options {
        mode: Mode::Test,
        ..Options::default()
    };
    assert!(plan(
        &files(&["/in/mac"]),
        &test,
        &with_head("/in/mac", thin(ARM64))
    )
    .is_ok());
    // Not Mach-O: a Java class file shares the universal magic number.
    let class = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52];
    let jobs = plan(
        &files(&["/in/A.class"]),
        &o,
        &with_head("/in/A.class", class),
    )
    .unwrap();
    assert_eq!(jobs[0].warning, None);
    let elf = b"\x7fELF\x02\x01\x01".to_vec();
    assert!(plan(&files(&["/in/app"]), &o, &with_head("/in/app", elf)).is_ok());
}
