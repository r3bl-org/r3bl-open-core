Task: Fix Color Degradation and NoColor

# Overview

Fix four related color-degradation and `ColorSupport::NoColor` bugs in `r3bl_tui` ahead of
the `r3bl_tui 0.8.0` release (tracked as the first prerequisite in Phase 3 of
`task/task_release_0_8_0_plan.md`).

Today, whenever `ColorSupport::NoColor` is active (`NO_COLOR=1`, `TERM=dumb`,
`FORCE_COLOR=0`, or piped non-TTY output such as `<bin> --help | cat`), `r3bl_tui` does
**not** omit ANSI escape sequences — it actively emits explicit black foreground codes
(`\x1b[38;5;0m`), unconditional SGR text attributes (`\x1b[1m`), or 24-bit RGB escapes. In
addition, `global_color_support::detect()` hardcodes `Stream::Stdout`, so cooked-mode CLI
code writing to `stderr` receives `stdout`'s wrong `ColorSupport`.

## Root Causes

1. **`degrade_color` conflates `NoColor` with black (`Ansi(0)`)**: In
   `tui/src/core/tui_style/color_degradation.rs`, `degrade_color()` returns `TuiColor`
   instead of `Option<TuiColor>`. Because `TuiColor` has no "omit color" variant, all
   three `ColorSupport::NoColor` arms return `TuiColor::Ansi(0)`. Downstream,
   `PixelCharRenderer::color_to_sgr()` turns `Ansi(0)` into `\x1b[38;5;0m` (explicit black
   foreground — invisible on dark terminals and leaking escapes into pipes), and
   `crossterm_color_converter.rs` turns it into `crossterm::style::Color::Black` instead
   of `Color::Reset`.
2. **Duplicate / bypassed color sinks across display drivers**:
    - `direct_to_ansi_paint_render_op_impl.rs` (`set_fg_color` / `set_bg_color`) calls
      `color_ops::fg_color` / `bg_color` directly without calling `degrade_color()` at all
      (meaning standalone `SetFgColor` / `SetBgColor` ops never degraded for `Ansi256`,
      `Grayscale`, or `NoColor`).
    - `CliStyle::write_to_buf` in `tui/src/core/ansi/generator/cli_text.rs` bypasses
      `degrade_color()` with its own helper whose `_` wildcard arm catches both
      `Truecolor` and `NoColor`, emitting 24-bit RGB (`\x1b[38;2;r;g;bm`) under `NoColor`.
3. **`PixelCharRenderer` is the final byte-emitting layer ("display driver") and ignores
   `NoColor`**: `PixelCharRenderer` sits at the bottom of both pipelines
   (`RenderOpOutputVec → PixelCharRenderer → bytes` and
   `CliTextInline → PixelChar[] → PixelCharRenderer → bytes`). Nothing strips ANSI below
   it, yet `apply_style()` emits SGR text attributes (`Bold`, `Dim`, `Italic`,
   `Underline`, etc.) unconditionally and always calls `apply_fg_color()` /
   `apply_bg_color()`.
4. **`global_color_support::detect()` hardcodes `Stream::Stdout` in one global cache**: In
   `tui/src/core/ansi/detect_color/detect_color_support.rs`, `detect()` inspects only
   `Stream::Stdout` and stores one cached atomic. In cooked-mode CLI usage where `stdout`
   and `stderr` point to different destinations, `stderr` receives `stdout`'s wrong
   `ColorSupport` — losing terminal color when `stdout` is piped
   (`env-source ... | source`) and leaking ANSI escapes into a redirected log file when
   `stdout` is a TTY (`<bin> ... 2> err.log`).

## Architecture & Invariants

- **Make "no color" representable without extra wrapper types**:
    - Change `degrade_color(color, color_support)` to return `Option<TuiColor>` — `None`
      for `ColorSupport::NoColor`, `Some(degraded)` for `Truecolor`, `Ansi256`, and
      `Grayscale` (no extra public `DegradedColor` witness type; keep `SgrCode` and
      `SgrColorSequence` as pure VT-100 protocol types).
    - Centralize all ANSI color-SGR conversion into **one** shared helper
      (`(TuiColor, ColorTarget, ColorSupport) -> Option<SgrCode>`, backed by
      `degrade_color()`), deleting the duplicate helpers in `PixelCharRenderer` and
      `CliStyle` and routing `direct_to_ansi_paint_render_op_impl` (`set_fg_color` /
      `set_bg_color`) through it.
- **Zero ANSI escape bytes under `ColorSupport::NoColor`**:
    - `PixelCharRenderer` short-circuits all style, color, and reset SGR emission under
      `ColorSupport::NoColor`, emitting pure plain UTF-8 characters (`\x1b` count == `0`)
      so `TERM=dumb`, `NO_COLOR=1`, `FORCE_COLOR=0`, and piped output (`| grep`,
      `> file.txt`) are 100% clean plain text.
    - `CliStyle` routes colors through the shared `Option<SgrCode>` helper and emits
      nothing (neither colors nor attributes) under `ColorSupport::NoColor`.
    - `From<TuiColor> for crossterm::style::Color` maps `degrade_color(...) == None` to
      `crossterm::style::Color::Reset` (never `Color::Black`), and standalone crossterm /
      direct-to-ansi `set_fg_color` / `set_bg_color` / `apply_colors` ops skip emitting
      color commands on `None`.
- **Per-stream cached detection + explicit `ColorSupport` rendering**:
    - Cache `Stream::Stdout` and `Stream::Stderr` independently in `global_color_support`
      (keeping `detect()` delegating to `Stream::Stdout`, `set_override()` overriding both
      streams, and `clear_cache()` clearing both caches).
    - Allow `PixelCharRenderer` and `CliTextInline` rendering to accept an explicit
      `ColorSupport` (in addition to the default `Stdout`-cached path) so cooked-mode
      `stderr` callers and parallel unit tests never mutate global statics.
- **Keep `r3bl_tui` scope focused**: Touch only `tui/` color degradation, rendering,
  detection, tests, and release docs; do not introduce CLI parsing into `r3bl_tui`.

# Implementation plan

## Phase 1: `Option<TuiColor>` & Centralized SGR Sink

Change `degrade_color()` to return `Option<TuiColor>`, add one centralized
`(TuiColor, ColorTarget, ColorSupport) -> Option<SgrCode>` helper, and route all backend
color sinks through it.

- [ ] Update `degrade_color()` (and `degrade_basic_color()`) in
      `tui/src/core/tui_style/color_degradation.rs` to return `Option<TuiColor>` (`None`
      for `ColorSupport::NoColor` across basic, extended, and RGB arms) and add a single
      centralized color-to-`Option<SgrCode>` helper; update rustdoc and unit tests.
- [ ] Route `direct_to_ansi_paint_render_op_impl.rs` (`set_fg_color` / `set_bg_color`)
      through `degrade_color()` / the centralized helper (skipping output on `None`), and
      update
      `direct_to_ansi_output_integration_tests/{color_operations.rs,state_optimization.rs}`
      (which previously passed under piped `cargo test` only because `set_fg_color`
      bypassed `degrade_color()`) to set explicit `ColorSupport` / cover `NoColor`.
- [ ] Update `From<TuiColor> for crossterm::style::Color`
      (`tui/src/core/tui_style/crossterm_color_converter.rs`) to map `None` to
      `crossterm::style::Color::Reset` (not `Color::Black`), skip queuing color commands
      on `None` in `crossterm_paint_render_op_impl.rs` (`set_fg_color` / `set_bg_color` /
      `apply_colors`), and add a unit test for `NoColor`.
- [ ] Update `PixelCharRenderer`
      (`tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs`)
      to use the centralized `Option<SgrCode>` helper (skipping SGR color output on
      `None`), removing its duplicate `color_to_sgr` match.
- [ ] Run `./check.fish --quick` and targeted `cargo test -p r3bl_tui` on
      `color_degradation`, `crossterm_color_converter`, `color_operations`, and
      `state_optimization`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `tui/src/core/tui_style/color_degradation.rs`
    - [ ] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/direct_to_ansi_paint_render_op_impl.rs`
    - [ ] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/direct_to_ansi_output_integration_tests/color_operations.rs`
    - [ ] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/direct_to_ansi_output_integration_tests/state_optimization.rs`
    - [ ] `tui/src/core/tui_style/crossterm_color_converter.rs`
    - [ ] `tui/src/tui/terminal_lib_backends/crossterm_backend/crossterm_paint_render_op_impl.rs`
    - [ ] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs`

## Phase 2: Zero-ANSI `NoColor` in Renderer & `CliStyle`

Ensure zero ANSI escape bytes are emitted under `ColorSupport::NoColor` across both
`PixelCharRenderer` and `CliStyle`, and allow passing an explicit `ColorSupport`.

- [ ] Update
      `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs` so
      `render_line` (plus an explicit-`ColorSupport` entry point) short-circuits all SGR
      attribute, color, and reset emission under `ColorSupport::NoColor`, emitting pure
      plain UTF-8 text; add unit tests asserting zero `\x1b` bytes for styled bold/colored
      text under `NoColor`.
- [ ] Replace `CliStyle`'s duplicate `_ => RGB` helper in
      `tui/src/core/ansi/generator/cli_text.rs` with the centralized `Option<SgrCode>`
      helper and emit zero bytes (colors or attributes) under `ColorSupport::NoColor`; add
      an explicit-`ColorSupport` rendering helper on `CliTextInline` and unit tests
      verifying zero `\x1b` bytes under `NoColor`.
- [ ] Update stale `degrade_color(yellow, NoColor)` doc comments/tests in
      `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/direct_to_ansi_output_integration_tests/text_operations_rendered.rs`
      (and any other `tui/` tests expecting old `Ansi(0)` `NoColor` output).
- [ ] Run `./check.fish --quick` and targeted `cargo test -p r3bl_tui` on
      `pixel_char_renderer`, `cli_text`, and `text_operations_rendered`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs`
    - [ ] `tui/src/core/ansi/generator/cli_text.rs`
    - [ ] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/direct_to_ansi_output_integration_tests/text_operations_rendered.rs`

## Phase 3: Per-Stream Color Support Detection

Add independent cached detection for `Stream::Stdout` and `Stream::Stderr` so cooked-mode
CLI output detects each stream's TTY capability accurately without cross-contamination.

- [ ] Extend `global_color_support` in
      `tui/src/core/ansi/detect_color/detect_color_support.rs` with independent cached
      detection for `Stream::Stdout` and `Stream::Stderr` (e.g., `detect_for_stream`),
      keeping `detect()` delegating to `Stream::Stdout`, `set_override()` overriding both
      streams, and `clear_cache()` clearing both caches; update rustdoc and unit tests.
- [ ] Add integration/unit test coverage in
      `tui/src/core/ansi/detect_color/detect_color_integration_tests/pty_test_color_detection.rs`
      (and `detect_color_support.rs`) verifying independent cooked-mode stream states:
      `stdout` piped + `stderr` TTY (color preserved on `stderr`, `NoColor` on `stdout`)
      and `stdout` TTY + `stderr` piped (color on `stdout`, `NoColor` on `stderr`).
- [ ] Run `./check.fish --quick` and targeted `cargo test -p r3bl_tui` on `detect_color`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `tui/src/core/ansi/detect_color/detect_color_support.rs`
    - [ ] `tui/src/core/ansi/detect_color/detect_color_integration_tests/pty_test_color_detection.rs`

## Phase 4: Verification & Release Notes

Verify full `r3bl_tui` quality gates and record the breaking `degrade_color` / `NoColor`
fix in `r3bl_tui 0.8.0` release docs.

- [ ] Document the `degrade_color() -> Option<TuiColor>` fix, centralized SGR sink,
      zero-ANSI `NoColor` rendering across `PixelCharRenderer` / `CliTextInline` /
      `CliStyle` / `DirectToAnsi` / `Crossterm`, and per-stream `global_color_support`
      detection in `CHANGELOG.md` and `docs/release-notes/r3bl_tui/v0_8_0.md`.
- [ ] Run quality checks when approved by user (`./check.fish --clippy`,
      `./check.fish --quick-doc`, `./check.fish --test`, and `/test-cross-platform`).
- [ ] **Mandatory manual review:** Verify release doc updates, `git diff`, and green
      checks prior to `r3bl_tui 0.8.0` release.
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl_tui/v0_8_0.md`
