//! Reading UPX's output. The samples are UPX 5.3.1's, copied from real runs.

use std::path::Path;

use tardigrade_core::report::{grouped, hint, size, summary, tally};
use tardigrade_core::{Mode, Outcome, Status};

const BANNER: &str = "                       Ultimate Packer for eXecutables
                          Copyright (C) 1996 - 2026
UPX 5.3.1       Markus Oberhumer, Laszlo Molnar & John Reiser   Nov 26th 2026
";

const TABLE: &str = "
        File size         Ratio      Format      Name
   --------------------   ------   -----------   -----------
";

fn read(name: &str, code: i32, body: &str) -> Outcome {
    Outcome::read(Path::new(name), Some(code), &format!("{BANNER}{body}"))
}

#[test]
fn a_packed_file() {
    let o = read(
        "rf",
        0,
        &format!("{TABLE}   4474088 ->   2621456   58.59%   macho/arm64   rf\n\nPacked 1 file.\n"),
    );
    assert_eq!(o.status, Status::Done);
    let s = o.sizes.as_ref().unwrap();
    assert_eq!(
        (s.unpacked, s.packed, s.format.as_str()),
        (4474088, 2621456, "macho/arm64")
    );
    assert!((s.ratio - 58.59).abs() < 1e-9);
    assert!(o.details.is_empty(), "{:?}", o.details);
    assert_eq!(
        summary(Mode::Compress, &o),
        "Packed: 4,474,088 to 2,621,456 bytes (58.6% of the original, 1.9 MB smaller)."
    );
}

#[test]
fn an_unpacked_file_reads_its_sizes_the_other_way() {
    let o = read(
        "rf.upx",
        0,
        &format!(
            "{TABLE}   3506176 <-   2621456   74.77%   macho/arm64   rf.back\n\nUnpacked 1 file.\n"
        ),
    );
    let s = o.sizes.as_ref().unwrap();
    assert_eq!((s.unpacked, s.packed), (3506176, 2621456));
    assert_eq!(
        summary(Mode::Decompress, &o),
        "Unpacked: 2,621,456 to 3,506,176 bytes."
    );
}

#[test]
fn test_and_fileinfo() {
    let o = read("rf.upx", 0, "\ntesting rf.upx [OK]\n\nTested 1 file.\n");
    assert_eq!(o.status, Status::Done);
    assert!(o.details.is_empty());
    assert_eq!(summary(Mode::Test, &o), "Tested: it unpacks correctly.");

    let o = read(
        "rf.upx",
        0,
        "\nrf.upx [arm64-darwin.macho, macho/arm64]\n   2621456 bytes, compressed by UPX 13, method 2, level 1, filter 0x52/0x00\n",
    );
    assert_eq!(
        o.details,
        [
            "rf.upx [arm64-darwin.macho, macho/arm64]",
            "2621456 bytes, compressed by UPX 13, method 2, level 1, filter 0x52/0x00"
        ]
    );
}

#[test]
fn nothing_to_do_is_not_a_failure() {
    let o = read(
        "hello",
        1,
        &format!("{TABLE}upx: hello: NotCompressibleException\n\nPacked 1 file: 0 ok, 1 error.\n"),
    );
    assert_eq!(
        o.status,
        Status::Unchanged("UPX could not make it any smaller.".into())
    );
    let o = read(
        "rf2",
        2,
        &format!("{TABLE}upx: rf2: AlreadyPackedException\n\nPacked 0 files.\n"),
    );
    assert_eq!(
        o.status,
        Status::Unchanged("It is already packed by UPX.".into())
    );
    let o = read(
        "hello",
        2,
        &format!("{TABLE}upx: hello: NotPackedException: not packed by UPX\n\nUnpacked 0 files.\n"),
    );
    assert_eq!(
        o.status,
        Status::Unchanged("It is not packed by UPX.".into())
    );
}

#[test]
fn failures_say_why_and_some_have_a_hint() {
    let o = read(
        "/a/hello",
        1,
        &format!("{TABLE}upx: /a/hello: CantPackException: macOS is currently not supported (try --force-macos)\n\nPacked 0 files.\n"),
    );
    assert_eq!(
        o.status,
        Status::Failed("macOS is currently not supported (try --force-macos)".into())
    );
    assert!(hint(&o).unwrap().contains("macOS: pack macOS programs"));

    let o = read(
        "rf",
        1,
        &format!("{TABLE}upx: rf: FileAlreadyExistsException: rf.upx: File exists\n"),
    );
    assert_eq!(o.status, Status::Failed("rf.upx: File exists".into()));
    assert!(hint(&o).unwrap().contains("Replace an output file"));

    let o = read("x", 1, "upx: x: UnknownExecutableFormatException\n");
    assert_eq!(
        o.status,
        Status::Failed("UPX does not know this kind of file.".into())
    );
    assert_eq!(hint(&o), None);

    // No message at all: the exit status is all there is.
    assert_eq!(
        read("x", 1, "").status,
        Status::Failed("UPX stopped with exit status 1.".into())
    );
    assert_eq!(
        Outcome::read(Path::new("x"), None, "").status,
        Status::Failed("UPX was stopped by a signal.".into())
    );
}

#[test]
fn warnings_are_details_and_do_not_fail_the_file() {
    let o = read(
        "w",
        2,
        &format!("{TABLE}upx: w: Warning: something to know\n     100 ->        50   50.00%   linux/amd64   w\n"),
    );
    assert_eq!(o.status, Status::Done);
    assert_eq!(o.details, ["Warning: something to know"]);
}

#[test]
fn tallies_and_sizes() {
    let packed = read(
        "a",
        0,
        "  2000000 ->   1000000   50.00%   linux/amd64   a\n",
    );
    let same = read("b", 1, "upx: b: NotCompressibleException\n");
    let bad = read("c", 1, "upx: c: CantPackException: no\n");
    assert_eq!(
        tally(Mode::Compress, &[&packed, &same, &bad], false),
        "Finished 3 files: 1 packed, 1 unchanged, 1 failed. 1.0 MB smaller in all."
    );
    assert_eq!(
        tally(Mode::Test, &[&packed], true),
        "Stopped after 1 file: 1 passed."
    );
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(1234567), "1,234,567");
    assert_eq!(size(999), "999 bytes");
    assert_eq!(size(1_500), "1.5 KB");
    assert_eq!(size(2_621_456), "2.6 MB");
    assert_eq!(size(3_000_000_000), "3.0 GB");
}

#[test]
fn the_banner_is_left_out_when_shown() {
    let log = format!("{BANNER}\ntesting a [OK]\n\nTested 1 file.\n");
    assert_eq!(
        tardigrade_core::pack::outcome::without_banner(&log),
        "testing a [OK]\n\nTested 1 file."
    );
}
