# CLAUDE.md

tardigrade: small binaries. Build Rust, Go, Zig and CMake projects with the
flags that shrink them, keep a project's size settings in its `Cargo.toml` or
`CMakePresets.json`, and, where the platform allows, pack executables with
UPX. Docs lead with the techniques; UPX is one of them, optional and last. A Cargo workspace of one engine and two
frontends, built the way the siblings `../katydid` and `../silverfish` are.
`README.md` is the user-facing description.

## Map

- `crates/tardigrade-core`: everything that is not drawing or argument
  parsing. Two halves:
  - `project/`: projects. `mod.rs`: `Language`, `detect` (nearest manifest;
    for Rust, the workspace root only when the package is a member, asked
    of `cargo metadata`), `snapshot`/`read`, and the services `install` /
    `remove` (read, edit, atomic write; `--dry-run` aware) returning a
    `Change` with its `diff`. `rust.rs`: the release-profile `KNOBS`, the
    `Tuning` chosen from them, and `status`/`install`/`remove` on manifest
    text (toml_edit; the marking scheme). `go.rs`, `zig.rs`, `cmake.rs`:
    each language's fixed size flags, arguments and name parsing;
    `cmake.rs` also reads CMake's File API reply. `presets.rs`: CMake's
    size preset, installed and removed as exact text. `target.rs`:
    friendly platform names spelled for each tool. `compare.rs`: the size
    report's variants and builds. `build.rs`: `plan` (a `Build` of one or
    more `Step`s, each with its environment additions, for a project and
    `Request`: target, plain, nightly; or why not) and `run_with` (runs
    the steps, streaming every line to a sink, then finds the executables the way the tool
    vouches for: Cargo's JSON messages, files go build just wrote to its
    output folder, executables in Zig's prefix `bin`, CMake's codemodel).
    **To add a language:** a `Language` variant with its manifest,
    `no_install` reason and `flags`, a module, arms in `detect`,
    `build::plan` and `build::run`; only a language whose flags are
    settings (not code) may `install`.
  - `pack/`: UPX. `options.rs` (every choice as data, `Options::args`),
    `plan.rs` (**the only place a pack request is validated**), `upx.rs`
    (find, version, run), `outcome.rs` (reading UPX's text), `macho.rs`
    (a Mach-O's processors, from its first bytes, for the plan's macOS
    guard).
  - Shared: `report.rs` (every sentence a frontend shows), `words.rs`
    (shell-style splitting, quoting for show), `storage.rs` (`Probe` for
    the plan, `write_atomic`), `settings.rs` (which UPX).
- `crates/tardigrade-cli`: binary `tardigrade`. `args.rs` (clap grammar;
  `TuneArgs` -> `Tuning`) -> `main.rs` (route, print the core's sentences,
  one-line errors on stderr; exit 0, 1, or 2 for usage).
- `crates/tardigrade-gui`: binary `tardigrade-gui`, on `../rime/rime` (read
  `../rime/ICED.md` before writing iced code). Two tools (`Tool`):
  release flags and UPX. `App::step` (`app.rs`) is a pure transition
  returning `Effect`s (open a project, install/remove flags, find UPX, run
  a job, copy); `view.rs` draws the frame and the UPX tool,
  `flags_view.rs` the flags tool; `main.rs` runs effects off the window's
  thread (`app::flags_work` is the flags effect, shared with the tests)
  and supplies the native dialogs (rfd).
- `scripts/screenshots.sh`: the landing page's six captures, headless.
- `web`: the landing page (Astro, copied from silverfish's), with its own
  `web/CLAUDE.md`. `.github/workflows/deploy-site.yml` deploys it to
  `tardigrade.alleato.dev` with salpa (`salpa.yaml`).

## Gate

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`.github/workflows/ci.yml` runs exactly this on macOS (toolchain 1.99.1,
pinned; bump it on purpose) with UPX, Go, Zig and CMake installed, so the
real builds and the real UPX round trips run, plus `npm run build` for `web/`. Tests
that need cargo, go, zig, cmake, upx, or a nightly toolchain with
rust-src skip with a note when one is missing.

## The GUI is checked headless

Tests and captures render through `iced_test`'s simulator with the software
renderer, by way of rime's `testing` feature: `rime::testing::render`, and
the `Harness` trait the test session implements for clicking and typing
(`tests/support/headless.rs` adds tardigrade's theme and `settle`, running
effects as the host does). The notice and the empty states are rime's
`notice` and `empty_state`; a widget another app could use goes to rime. The window draws everything itself: no native
window material or title bar. To look at a state:
`TARDIGRADE_SHOT=/tmp/x.png cargo run -p tardigrade-gui --example shot -- <project folder | programs>`
(options in `examples/shot.rs`). Look at the picture after any change to
the view.

**Never make a sample project inside this repository** (not even under
`target/`): `cargo new` there adds it to this workspace's `members`, and
Cargo then treats it as part of this workspace. Use a temporary folder, as
`scripts/screenshots.sh` does.

## Invariants

- **Frontends do not decide anything.** They map input to core calls and
  show `report`'s sentences. A new rule, flag, check or sentence goes in
  the core.
- **What is shown is what runs.** `Build::command_line` and
  `Job::command_line` are the commands that run. Build tools and UPX are
  run with argument vectors, never through a shell; UPX without the `UPX`
  environment variable, its file after `--`.
- **Build output paths are relative to the project** in commands (`-o
  bin/`, `--prefix zig-out`, `-B build-tardigrade`), since every step runs
  there; the `Build`'s `out` stays absolute for finding executables.
- **The view does no I/O.** The host measures built executables
  (`app::measured`) and sends the sizes with the result.
- **A build never changes the project.** `tardigrade build` passes Rust
  settings as `--config` for that build; only `install` writes them.
- **Never pack what cannot run.** The pack plan refuses a Mach-O with an
  arm64 slice (UPX's output is a static executable, which Apple silicon
  will not start) and warns about an x86_64 one. `--force-macos` does not
  get past it; that flag only tells UPX to try.
- **A CMake preset is removed exactly.** `presets::remove` keeps only a
  candidate that `presets::install` turns back into the file byte for
  byte; anything else is refused as edited by hand.
- **Install is reversible, exactly.** Every value `install` writes carries
  `# tardigrade: added` or `# tardigrade: was <old line>`; `remove` undoes
  only marked lines (restoring the old line with its comment) and drops a
  table only if tardigrade added it and it is empty. `remove(install(x)) ==
  x` byte for byte; the tests hold this. The manifest is edited with
  toml_edit, never re-serialized from data, and written atomically.
- **Never edit code.** Only settings files are written (`Cargo.toml`,
  `CMakePresets.json`).
  `build.zig` and `CMakeLists.txt` are programs; their flags go to the
  build.
- **Executables come from the tool's own account**, never from guessing
  at names: Cargo's messages, CMake's File API, the folders go build and
  zig build were told to write to.
- **Write to the right manifest.** For Rust, the workspace root's, and
  only when Cargo lists the package as a member; otherwise the package's
  own. Never a manifest of a project the user did not open.
- **tardigrade never writes an executable.** The build tools and UPX do.
- **Extra arguments cannot take over what tardigrade sets**: `--release`,
  `--profile`, `--message-format` for cargo; `-o`, `-ldflags` for go;
  `-Doptimize`, `--release`, `--prefix` for zig; `-S`, `-B`,
  `-DCMAKE_BUILD_TYPE` for CMake; `-o`, `-k`, `--backup`, `--no-backup` for
  UPX. Each is refused with the option
  to use instead.
- **Stop never kills UPX.** It waits for the current file.
- **Untrusted text** (UPX's output, file and project names) is drawn and
  printed through `report::printable`.
- **No home folders in captures.** Names only in the window; relative
  paths in the CLI's output when under the current folder.

## Conventions

- Tests live in each crate's `tests/` directory, never inline. The GUI's
  find controls by label or by `app::ids`; the UPX table draws its own
  cells, so tests read them through `view::row_cells`.
- UPX output samples in `tests/outcome.rs` are copied from real runs: add
  new samples rather than editing old ones.
- Comments explain why. No fabricated numbers in docs: sizes in the README
  and on the site come from real runs.
- Record user-visible changes in `CHANGELOG.md` under Unreleased.
