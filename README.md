# tardigrade

Small binaries. tardigrade makes Rust, Go, Zig and CMake (C and C++)
programs smaller by combining the techniques that fit the language and the
platform, shows what the Rust settings save, and can take the settings it
installs back out exactly.

- **`tardigrade`**, the command line: build a project small, compare what
  each setting saves, and show, install or remove a project's size settings.
- **`tardigrade-gui`**, the window, with two tools: **Release flags** (see,
  install and remove a project's size settings, and build) and **UPX** (pack,
  unpack, test and inspect executables).

## Techniques

| Technique | Rust | Go | Zig | CMake | When |
|---|---|---|---|---|---|
| **Compile for size** | `opt-level = "z"` | | `ReleaseSmall` | `MinSizeRel` | Default |
| **Optimize the whole program** | fat LTO, one codegen unit | | | link-time optimization | Default |
| **Drop the symbols** | `strip = true` | `-ldflags="-s -w"` | | | Default |
| **Drop the unwinding** | `panic = "abort"` | | | | `--panic-abort` |
| **Rebuild the standard library** | nightly `-Z build-std` | | | | `--nightly` |
| **Pack the executable** | UPX | UPX | UPX | UPX | `--upx`, by platform |

The compiler does most of the work, on every platform. Packing is an
optional last step that depends on the platform the program is for:

| Built for | Packing with [UPX](https://upx.github.io) |
|---|---|
| Linux, Windows | Yes, for the formats UPX supports |
| macOS, Apple silicon | Refused: the packed program would not start |
| macOS, Intel | Allowed with `--force-macos`, with a warning: packed programs crashed under Rosetta in tests |

![The release-flags tool](web/public/screenshots/flags-light.png)

## Languages

| | Build flags | Kept in the project |
|---|---|---|
| **Rust** | `cargo build --release` with `opt-level = "z"`, fat LTO, one codegen unit, `strip = true` (and, if chosen, `panic = "abort"`), passed as `--config` | Yes: `[profile.release]` of the workspace's `Cargo.toml`, with `tardigrade flags install` or the window |
| **Go** | `go build -trimpath -ldflags="-s -w" -o bin/ ./...` | No: Go keeps no build flags in `go.mod` |
| **Zig** | `zig build -Doptimize=ReleaseSmall --prefix zig-out` | No: `build.zig` is a program, and tardigrade does not edit programs |
| **CMake** | `cmake -S . -B build-tardigrade -DCMAKE_BUILD_TYPE=MinSizeRel -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON`, then `cmake --build build-tardigrade --config MinSizeRel` | Yes: a `tardigrade-min-size` preset in `CMakePresets.json` (never in `CMakeLists.txt`, which is a script) |

The project is found from any folder in it: the nearest of `Cargo.toml`,
`go.mod`, `build.zig` and `CMakeLists.txt` (in that order within one
folder, so a crate vendoring a C library is still a Rust project). The
executables are found the way each tool reports them: Cargo's JSON
messages, go build's output folder, Zig's install prefix, CMake's File API.
For scale: `zig init`'s sample is 2,047,632 bytes in Debug and 165,216 in
ReleaseSmall (Apple silicon, Zig 0.16).

A language is one module in `tardigrade-core` (`project/`); others can be
added the same way.

## The command line

```console
$ tardigrade flags install --dry-run
+
+ [profile.release] # tardigrade: added
+ opt-level = "z" # tardigrade: added
+ lto = true # tardigrade: added
+ codegen-units = 1 # tardigrade: added
+ strip = true # tardigrade: added
Dry run: Cargo.toml would change as above; nothing was written.

```

- `tardigrade build [DIR]`: detects the language, builds with the size
  flags for this build only, and lists the executables. `--opt-level`,
  `--lto`, `--strip`, `--panic-abort`, `--skip SETTING` choose the Rust
  settings; `--ldflags` and `--package` shape a Go build; `--out` chooses
  where Go, Zig and CMake write; anything after `--` goes to the build tool
  (for CMake, to the configure step, where a later `-D` wins over
  tardigrade's). `--upx` packs the results in place
  (`--upx-level`, `--force-macos`, `--upx-args`). `--dry-run` prints the
  commands.
- `tardigrade flags status|install|remove [DIR]`: what the project holds
  of each setting; write them in; take them out (Rust: `Cargo.toml`;
  CMake: the preset). `--dry-run` shows the change without writing.

### Cross-compiling: `--target`

`--target linux-x64` (or `linux-arm64`, `windows-x64`, `windows-arm64`,
`macos-x64`, `macos-arm64`) is spelled for each tool: a Rust triple
(`x86_64-unknown-linux-musl`), Go's `GOOS=linux GOARCH=amd64`, a Zig triple
(`x86_64-linux-musl`). Anything else is passed in the tool's own spelling,
and for CMake the target is a toolchain file. Linux targets are static
(musl), one file for any distribution. Go and Zig cross-compile with
nothing else installed; Rust needs a linker for the target.

### What each setting buys: `--compare`

`tardigrade build --compare` builds the project plain, with each chosen
setting on its own, with all of them, and (with `--nightly`) with the
nightly tier, and reports every executable's size each way. On a
`cargo new` hello world (Apple silicon, Rust 1.99, nightly of 2026-11-27):

```console
$ tardigrade build --compare --panic-abort --nightly
                                             hello
release, no size settings                  434,976
only opt-level = "z"               434,976 (+0.0%)
only lto = true                   375,776 (-13.6%)
only codegen-units = 1             434,976 (+0.0%)
only strip = true                 342,672 (-21.2%)
only panic = "abort"               434,144 (-0.2%)
all chosen settings               285,920 (-34.3%)
all + nightly std (-Z build-std)   52,144 (-88.0%)
```

Most of a small Rust program is the precompiled standard library, which
the stable settings cannot shrink; that is what the nightly tier is for.
Every row is a full build, so on a large project the report is slow.

### Smallest Rust: `--nightly`

Rebuilds the standard library for size with `cargo +nightly build`,
`-Z build-std=std,panic_abort` and `-Cpanic=immediate-abort` (the older
`-Z build-std-features=panic_immediate_abort` no longer builds on current
nightlies). It needs a nightly toolchain with `rust-src`
(`rustup component add rust-src --toolchain nightly`), and a panic then
aborts at once with no message. Build-only: it is never installed.

## Release flags are reversible

Every line `install` writes is marked, with what it replaced:

```toml
[profile.release]
opt-level = "z" # tardigrade: was 3 # keep it fast
lto = true # tardigrade: added
```

`remove` puts back exactly what was there, comments included; a table
tardigrade added goes once it is empty. Nothing else in the manifest is
touched (it is edited with `toml_edit`), the write is atomic, and in a
workspace the settings go into the root manifest, since Cargo ignores a
member's profiles. A package under another workspace's folder that is not
one of its members is treated as its own project.

## The window

`tardigrade-gui`'s **Release flags** tool opens a project (or drop its
folder on the window), shows what it holds and what Install would write,
installs and removes, and builds: pick the platform, turn on the nightly
tier for Rust, press **Build now**, and watch the tools' output as it
comes. When it finishes, **Pack with UPX** puts the executables on the UPX
tool's list.

## Packing

On the command line, `--upx` packs what a build made. A Go hello world,
built on a Mac for Linux (the tools' own progress, on stderr, is left out):

```console
$ tardigrade build --target linux-x64 --upx --upx-level best
Built 1 executable:
  bin/hi  1.4 MB
bin/hi: Packed: 1,433,784 to 631,264 bytes (44.0% of the original, 802.5 KB smaller).
```

The window's UPX tool covers every UPX command that works on files
(compress, decompress, test, list, info), the standard options (level,
method, output, overlay), every other documented switch, and anything else
as typed. The exact command is shown before it runs. The default keeps the
original beside the packed file; mistakes it can see (a copy over its
original, `-o` in the extra arguments) are refused before UPX starts.

## Safety

- Build tools and UPX run directly, never through a shell; what is shown
  is what runs.
- tardigrade never writes an executable itself. The only files it writes
  are its own settings and, when asked, a project's `Cargo.toml` or
  `CMakePresets.json`.
- A UPX run is never interrupted mid-file.

## Limits

- `panic = "abort"` changes behaviour (no unwinding, no `catch_unwind`),
  which is why it is off unless chosen.
- Only Rust and CMake install: Go and Zig flags are passed at build time.
- Zig's `-Doptimize` exists only when `build.zig` calls
  `standardOptimizeOption` (as `zig init`'s does); otherwise zig build
  fails with its own message.
- CMake builds are not stripped: there is no portable flag (`-s` is
  obsolete in Apple's linker). Link-time optimization needs compiler
  support; turn it off with `-- -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=OFF`.
- **UPX on macOS:** tardigrade refuses to pack a macOS program for Apple
  silicon, `--force-macos` or not, and warns about an Intel one. UPX makes
  a macOS program into a static executable (`LC_UNIXTHREAD`, no `dyld`),
  and Apple silicon does not start static executables that Apple did not
  make: the kernel rejects them at `exec`, signed or not. (A
  four-instruction static program built without UPX is killed the same
  way; the same code linked through `dyld` runs.) Packed Intel programs
  crashed under Rosetta in the same tests. Pack Linux and Windows builds:
  `--target` makes them on a Mac.
- UPX has no machine-readable output; tardigrade reads its text and always
  shows the full log.
- A CMake preset is written as exact text, so it can be removed exactly; if
  you edit tardigrade's preset by hand, remove refuses and says so.
- Not released yet.

## Build

```sh
brew install upx              # optional, for packing: or apt install upx-ucl, or upx.github.io
cargo build --release         # target/release/tardigrade and tardigrade-gui
```

The window depends on [rime](../rime), the house component kit, by path:
check it out beside this repository. Settings (which UPX) are kept in
`~/.config/tardigrade/settings`, or `$TARDIGRADE_SETTINGS`.

## Development

See [CLAUDE.md](CLAUDE.md). The gate:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The landing page is in [`web/`](web).

## License

MIT
