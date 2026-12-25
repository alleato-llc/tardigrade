#!/bin/sh
# Regenerate the app screenshots in web/public/screenshots/.
#
# Renders the window headless through crates/tardigrade-gui/examples/shot.rs
# (iced's simulator and software renderer: no window opens, no display or
# permission is needed), in light and dark:
#
# - flags: the release-flags tool on a sample Rust project made with
#   `cargo new` in a temporary folder (outside this workspace, so cargo
#   does not take it for a member), with a hand-set opt-level to show what
#   Install records.
# - run, advanced: the UPX tool, packing a Go hello world that tardigrade
#   build cross-compiles for Linux and for Windows (made here, so no
#   third-party program is ever captured; and not for macOS, whose programs
#   UPX's output cannot run as, so tardigrade refuses to pack them). The
#   files are given as relative paths, so no home folder shows.
#
# Everything intermediate goes under target/sample/, which git ignores.
#
# macOS only: the downscale uses `sips`. Needs `upx` and `go` installed.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
work="target/sample"
shots="$root/web/public/screenshots"
cd "$root"
mkdir -p "$work" "$shots"

cargo build --quiet -p tardigrade-cli -p tardigrade-gui --bins --example shot
shot="$root/target/debug/examples/shot"
tardigrade="$root/target/debug/tardigrade"

hello=$(mktemp -d)/hello
mkdir -p "$hello"
printf 'module example.com/hello\n\ngo 1.21\n' > "$hello/go.mod"
printf 'package main\n\nimport "fmt"\n\nfunc main() { fmt.Println("hello") }\n' > "$hello/main.go"
"$tardigrade" build "$hello" --target linux-x64 --out linux >/dev/null 2>&1
"$tardigrade" build "$hello" --target windows-x64 --out windows >/dev/null 2>&1

fresh() {
    rm -f "$work"/*
    cp "$hello/linux/hello" "$work/hello-linux"
    cp "$hello/windows/hello.exe" "$work/hello.exe"
}

sample=$(mktemp -d)/sample-app
cargo new --quiet --vcs none "$sample"
printf '\n[profile.release]\nopt-level = 3 # keep it fast\n' >> "$sample/Cargo.toml"

for appearance in light dark; do
    TARDIGRADE_SHOT="$shots/flags-$appearance.png" TARDIGRADE_SHOT_THEME=$appearance \
        TARDIGRADE_SHOT_PANIC=1 "$shot" "$sample" >/dev/null
    fresh
    TARDIGRADE_SHOT="$shots/run-$appearance.png" TARDIGRADE_SHOT_THEME=$appearance \
        TARDIGRADE_SHOT_LEVEL=9 TARDIGRADE_SHOT_RUN=1 TARDIGRADE_SHOT_ROW=0 \
        "$shot" "$work/hello-linux" "$work/hello.exe" >/dev/null
    fresh
    TARDIGRADE_SHOT="$shots/advanced-$appearance.png" TARDIGRADE_SHOT_THEME=$appearance \
        TARDIGRADE_SHOT_SWITCHES=--exact,--no-time \
        TARDIGRADE_SHOT_EXTRA="--no-env" TARDIGRADE_SHOT_PANE=advanced \
        TARDIGRADE_SHOT_ROW=0 "$shot" "$work/hello-linux" "$work/hello.exe" >/dev/null
done

# Rendered at twice the window's size; 1620 wide is plenty for a web page.
rm -rf "$(dirname "$sample")" "$(dirname "$hello")"

for name in flags-light flags-dark run-light run-dark advanced-light advanced-dark; do
    sips --resampleWidth 1620 "$shots/$name.png" >/dev/null
done
ls -l "$shots"
