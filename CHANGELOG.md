# Changelog

## Unreleased

- Cross-compiling: `--target linux-x64` (and other platforms) for Rust,
  Go and Zig, or the tool's own spelling; a toolchain file for CMake. The
  window has a "Build for" picker.
- The size report: `tardigrade build --compare` builds plain, with each
  setting alone and all together, and tabulates every executable's size.
- The nightly tier: `--nightly` rebuilds Rust's standard library for size
  (`-Z build-std`, `-Cpanic=immediate-abort`).
- CMake presets: `tardigrade flags install` writes a `tardigrade-min-size`
  preset into `CMakePresets.json` (making the file if needed), and
  `remove` takes out exactly that.
- The window builds: Build now, with the tools' output as it comes, then
  Pack with UPX hands the executables to the UPX tool.
- Packing a macOS program for Apple silicon is refused before UPX runs, as
  UPX's output cannot start there; an Intel one gets a warning.
- Zig and CMake: `tardigrade build` builds Zig projects with
  `-Doptimize=ReleaseSmall` and CMake projects as MinSizeRel with
  link-time optimization in `build-tardigrade/`, finding the executables in
  Zig's prefix and through CMake's File API; the window shows their flags
  and build. Neither installs: their project files are code.
- `tardigrade`, the command line: `build` detects a Rust or Go project and
  builds it with size flags (Rust: opt-level "z", fat LTO, one codegen
  unit, strip, optionally panic = "abort", passed as `--config`; Go:
  `-trimpath -ldflags="-s -w"`), lists the executables, and with `--upx`
  packs them; `flags status|install|remove` manage a Rust project's
  `[profile.release]`, every line marked and exactly reversible.
- The window is now `tardigrade-gui`, with two tools: Release flags (open a
  project, choose settings, preview, install, remove; Go shows its build)
  and UPX.
- The UPX tool: compress, decompress, test, list and inspect programs;
  level, method, output and overlay choices; every documented switch and
  the Windows PE settings on an Advanced page; extra arguments typed as in
  a terminal; the exact command shown and copyable; per-file results with
  UPX's full output; a choice of UPX in Settings.
- The landing page in `web/`.
