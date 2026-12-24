# Repo Guides, Release Notes, and Assets (`docs/`)

Most documentation in `r3bl-open-core` lives **inline in the Rust source code** as rustdoc
comments (`//!` and `///`), built with `--document-private-items` and published to
`docs.rs` so the compiler verifies intra-doc links and runs doctests alongside the code.

This `docs/` folder only holds the small set of repo-level guides, standalone release
notes, rustdoc styling, and media assets that do not belong inside a single `.rs` file.

## Guides and References

- [`why-good-docs-and-tests-matter.md`](why-good-docs-and-tests-matter.md): Why good docs
  and testing real code (not mocks) are core to how we build software at
  [R3BL](https://r3bl.com).
- [`boxes.md`](boxes.md): Approved font safe Unicode box drawing glyphs for ASCII diagrams
  in rustdoc.
- [`release-guide.md`](release-guide.md): Step-by-step release process for workspace
  crates.

## Folders

- [`release-notes/`](release-notes/): Standalone per-crate GitHub Release notes
  (`vX_Y_Z.md`) for `r3bl_analytics_schema`, `r3bl_tui`, `r3bl-cmdr`, `r3bl-build-infra`,
  and `r3bl-rust-analyzer-mcp-server`.
- [`rustdoc/`](rustdoc/): Custom rustdoc stylesheet ([`custom.css`](rustdoc/custom.css)),
  applied via `--extend-css` in `check_docs.fish`.
- [`image/`](image/): Platform screenshots (`screenshot_linux.png`,
  `screenshot_macos_iterm_app.png`, `screenshot_macos_terminal_app.png`,
  `screenshot_windows.png`) and [`inception.gif`](image/inception.gif).
- [`video/`](video/): Terminal async demo clip
  ([`r3bl_terminal_async_clip_ffmpeg.gif`](video/r3bl_terminal_async_clip_ffmpeg.gif)).

## Related Guides Outside `docs/`

- [`CONTRIBUTING.md`](../CONTRIBUTING.md): Branch naming, commit style, local checks, and
  PR workflow.
- [`AGENTS.md`](../AGENTS.md): AI agent workflow guardrails, skills, and crate rules.
- [`task/`](../task/) & [`task/done/`](../task/done/): Active and completed task plans
  (see [`task/AGENTS.md`](../task/AGENTS.md)).

## Updating Crate Documentation

1. For all 5 workspace crates (`r3bl_analytics_schema`, `r3bl_tui`, `r3bl-cmdr`,
   `r3bl-build-infra`, and `r3bl-rust-analyzer-mcp-server`), edit each crate's
   `src/lib.rs` rustdocs and regenerate its `README.md` with `cargo readme > README.md`
   (details in [`release-guide.md`](release-guide.md)).

2. For documentation rendered on crates.io and docs.rs:
    - `README.md` files use absolute `https://` URLs for links and assets that must
      resolve on crates.io.
    - `src/lib.rs` files use reference-style intra-doc links for crate symbols and
      absolute `https://` URLs for external assets.

## Archived Content

Deprecated documentation and crates live in
[r3bl-open-core-archive](https://github.com/r3bl-org/r3bl-open-core-archive).
