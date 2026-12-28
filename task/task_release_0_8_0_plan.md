Task: Release v0.8.0 Wave (All 5 Workspace Crates)

# Overview

Execute the coordinated v0.8.0 release wave across all 5 workspace crates using `/release`
(`.agents/skills/release-crate/SKILL.md`) so crates.io and docs.rs pick up the new
documentation, READMEs, `[package.metadata.docs.rs]` configs, and v0.8.0 changes across
the workspace. Phase 1 completes the First-Class Docs & Real-Code Testing manifesto,
landing pages, release tooling alignment, and standalone release notes before publishing
crates in DAG order across Phases 2–6.

Out of scope for this wave:

- `self_upgrade` Phases 3–8 (`task/task_binaries_self_upgrade_support.md`, deferred to
  `0.8.x` / `0.9.x`; `pub mod self_upgrade` stays in `r3bl-cmdr` as-is, unwired in
  binaries, omitted from user-facing `v0.0.27` notes).
- PR #497 (decoupled to `r3bl-rust-analyzer-mcp-server 1.3.0` in
  `task/land-pr-497-mcp-server.md`).

## Dependency DAG & Release Matrix

```text
Level 0 (no workspace deps):
  r3bl_analytics_schema (0.0.3 -> 0.0.4)     r3bl_tui (0.7.8 -> 0.8.0)
               \                                 /   |    \
                \                               /    |     \
                 v                             v     |      \
Level 1:         r3bl-cmdr (0.0.26 -> 0.0.27)        |       \
                    /                \               |        \
                   v                  v              v         v
Level 2:  r3bl-build-infra      r3bl-rust-analyzer-mcp-server
          (0.0.5 -> 0.0.6)       (1.1.4 -> 1.2.0)
```

- **Phase 2 — `r3bl_analytics_schema`** (`0.0.3` → `0.0.4`, tag `v0.0.4-analytics_schema`)
    - Toolchain: **Nightly**
    - `[package] exclude`: _(none)_
    - `cargo readme`: Yes | Local install: No
- **Phase 3 — `r3bl_tui`** (`0.7.8` → `0.8.0`, tag `v0.8.0-tui`)
    - Toolchain: **Nightly**
    - `[package] exclude`: `["*.perf-folded", "**/AGENTS.md"]`
    - `cargo readme`: Yes | Local install: No
- **Phase 4 — `r3bl-cmdr`** (`0.0.26` → `0.0.27`, tag `v0.0.27-cmdr`)
    - Toolchain: **Nightly**
    - `[package] exclude`: `["videos/", "systemd-nspawn/"]`
    - `cargo readme`: Yes | Local install: Yes
- **Phase 5 — `r3bl-build-infra`** (`0.0.5` → `0.0.6`, tag `v0.0.6-build-infra`)
    - Toolchain: **Nightly**
    - `[package] exclude`: `["**/AGENTS.md"]` + `git rm build-infra/Cargo.lock`
    - `cargo readme`: Yes | Local install: Yes
- **Phase 6 — `r3bl-rust-analyzer-mcp-server`** (`1.1.4` → `1.2.0`, tag
  `v1.2.0-rust-analyzer-mcp-server`)
    - Toolchain: **Nightly**
    - `[package] exclude`: `["AGENTS.md", "package.json"]`
    - `cargo readme`: Yes | Local install: Yes

## Decisions & Invariants

- **Nightly-Rust across all 5 workspace crates:** All 5 workspace crates target **Rust
  nightly** (pinned to `nightly-2026-12-20` in `rust-toolchain.toml`), with `r3bl_tui`
  (`custom_inner_attributes`, `adt_const_params`, `associated_type_defaults`), `r3bl-cmdr`
  (`custom_inner_attributes` + `r3bl_tui`), `r3bl-build-infra`
  (`custom_inner_attributes` + `r3bl_tui`/`r3bl-cmdr`), and
  `r3bl-rust-analyzer-mcp-server` (`r3bl_tui` + `r3bl-cmdr`) requiring nightly features.
  To keep the workspace uniform, `r3bl_analytics_schema` also targets nightly. Document
  this prominently across `CHANGELOG.md` entries, standalone release notes, crate
  READMEs/lib docs, root `README.md`, `cmdr` runtime upgrade prompts (`ui_str.rs`),
  `docs/release-guide.md`, and `.agents/skills/release-crate/SKILL.md`
  (`cargo +nightly install ... --force` for binaries; nightly toolchain note for library
  crates).
- **Single-branch, clean-tree & task-file hygiene:** Execute all phases on clean `main` in
  `/home/nazmul/repos/roc`. Start Phase 1 on clean `main` (committing any final plan edits
  first). Keep `git status` clean through every publish phase (Phases 2–6): obtain manual
  review approval _before_ commit/tag/publish, and write `[x]` checkbox updates into
  `task/task_release_0_8_0_plan.md` only _after_ `cargo publish` + push (committing them
  in dedicated `[task]` commits between phases, or deferring to Phase 6 housekeeping).
  Never run `cargo publish` with `--allow-dirty`.
- **Tarball verification enabled by default (drop `--no-verify`):** `.cargo/config.toml`
  now uses bundled `rust-lld` instead of `wild`. Run `cargo package --list --allow-dirty`
  and `cargo publish --dry-run --allow-dirty` **without** `--no-verify` (and clean-tree
  `cargo publish` without `--no-verify`) so every newly added `[package] exclude` list is
  verified by compiling the unpacked `.crate` tarball. Only re-introduce `--no-verify` if
  an empirically verified Cargo/toolchain blocker occurs.
- **Pre-commit / pre-publish manual review gate:** `git diff` audit and Mandatory Manual
  Review MUST complete **before** `git push` (Phase 1) and **before** commit, tag, and
  irreversible `cargo publish` (Phases 2–6).
- **Shared-ethos framing (not derivative):** Never describe ROC's documentation or
  real-code testing philosophy as "inspired by SQLite" or "SQLite-inspired." Cite Richard
  Hipp's [Reliability Lessons From SQLite](https://youtu.be/V_qzqY1bb7I) as **independent
  convergence**.
- **Single consolidated manifesto:** Rename `docs/why-good-docs-matter.md` via `git mv` to
  `docs/why-good-docs-and-tests-matter.md` (no redirect stub) and verify zero remaining
  `why-good-docs-matter` references (`rg "why-good-docs-matter"`). Follow
  `write-documentation` style rules.
- **Scoped `lychee.toml` exclusion, tag-pinned links, `vX_Y_Z.md` filenames &
  bi-directional linking:** Temporarily exclude only the 5 unreleased wave tags in
  `lychee.toml` during Phase 1B and remove that temporary rule in Phase 6 post-wave
  housekeeping. Standardize all standalone release note filenames to underscores
  (`docs/release-notes/<crate>/vX_Y_Z.md`, renaming existing `vX.Y.Z.md` files via
  `git mv`) so VS Code tab titles render cleanly while keeping SemVer dots in git tags and
  GitHub Release titles (`vX.Y.Z-<crate>`). Synchronize `CHANGELOG.md` headers
  (`### vX.Y.Z (YYYY-MM-DD)`), format (`prettier --write CHANGELOG.md`), and update bottom
  anchors in `docs/release-notes/<crate>/vX_Y_Z.md` to actual release dates. Always pin
  repo file/asset URLs (`blob/`/`tree/`/`raw.githubusercontent.com/`) inside standalone
  release notes to their crate's release tag (`vX.Y.Z-<crate>`) rather than `main` (only
  `CHANGELOG.md` anchor links stay on `main`), and codify both rules in
  `.agents/skills/release-crate/SKILL.md` and `docs/release-guide.md`.

## Wave-Specific Protocol Deltas (extends `/release`)

Once Phase 1B aligns `.agents/skills/release-crate/SKILL.md`, Phases 2–6 follow `/release`
directly with these wave-specific rules:

1. **Upgrade deps → Format → README → Validate order:** Before finalizing each crate,
   inspect upgradable external dependencies from the workspace root via
   `cargo upgrade --dry-run --incompatible --verbose` (from `cargo-edit`; note that
   `cargo upgrade` always scans the whole workspace and `-p <PKGID>` upgrades that
   _dependency_ crate across the entire workspace rather than a single workspace member),
   bump `<crate>/Cargo.toml` to the **latest versions including breaking major releases**
   (`--incompatible` / `latest` column) and adapt our code for any breaking API changes,
   refresh `Cargo.lock` with `cargo update -p <deps...>` / `cargo update --workspace`
   (honoring Cargo's `min-publish-age` cooldown), sync any version numbers cited in
   `CHANGELOG.md` / release notes, run `./check.fish --fmt`, regenerate `README.md` via
   `cargo readme` uniformly across all 5 crates, _then_ run `/check-code-quality`
   (`./check.fish --full`, which covers clippy, docs, tests, doctests, and lychee; Phase 3
   `r3bl_tui` also runs `/test-cross-platform`).
2. **Review before irreversible actions:** Run `cargo package --list --allow-dirty` +
   `cargo publish --dry-run --allow-dirty` (without `--no-verify`), audit `git diff`,
   review every file in the phase's Mandatory Manual Review list, and get explicit user
   approval _before_ staging/committing (`git commit -m "vX.Y.Z-<crate>"`, no `-S`),
   tagging, publishing (`cargo publish` on a clean tree), pushing, and creating the GitHub
   Release. Record `[x]` checkbox updates in `task/task_release_0_8_0_plan.md` _after_
   publish/push so `git status` stays clean during commit, tag, and publish.
3. **Propagation & local install:** Confirm `cargo search <crate>` shows the new version
   before starting downstream phases, and run `cargo install --path <crate> --force` for
   binary crates (`cmdr`, `build-infra`, `rust-analyzer-mcp-server`).

# Implementation plan

## Phase 1: Pre-Release Docs Manifesto, Tooling Alignment & Release Notes Prep

Consolidate ROC's **First-Class Documentation** and **Real-Code Testing, Not Mocks**
pillars across the manifesto and landing pages, align release tooling (`SKILL.md`,
`docs/release-guide.md`, `lychee.toml`, `run.fish`), reconcile all 5 standalone release
notes on disk, and push the doc-prep commit to `origin/main` before publishing any crate.

### 1A. Consolidated Philosophy Manifesto, Landing Pages & `run.fish`

- [x] Inventory all references (`rg "why-good-docs-matter"`), then
      `git mv docs/why-good-docs-matter.md docs/why-good-docs-and-tests-matter.md`.
- [x] Restructure `docs/why-good-docs-and-tests-matter.md` into a unified manifesto:
    - **Opening thesis:** Documentation and real-code testing as twin pillars of ROC's
      engineering ethos, citing Richard Hipp's SQLite talk as independent convergence.
    - **Part 1 — Why Good Docs Matter:** Preserve existing empirical research and add
      v0.8.0 doc engineering (`cargo-rustdoc-fmt` lossless CST formatter, doctests,
      `--document-private-items`, `lychee`, Pedagogical Links, `docs/boxes.md`,
      architecture-as-prose).
    - **Part 2 — Why Real-Code Tests Matter (Not Mocks):** Real PTYs (Unix PTY & Windows
      ConPTY), hermetic subprocesses, local TCP `mockito`, Linux `ETXTBSY` proofs, 3-tier
      protocol conformance, golden/visual UI snapshots, Zero Test Bloat + surgical
      `cargo-llvm-cov`, unconditional `test_fixtures`, and cross-platform fleet testing
      (measure the empirical test count directly with `cargo test --all-targets -q` +
      `cargo test --doc -q`—since `./check.fish --test` suppresses `N passed` summaries—
      before locking any headline figure into prose, and sync both the count and command
      into `task/task_v0_8_0_community_launch_posts.md`).
    - **Summary Table:** Map principles to concrete mechanisms and commands.
- [x] Update `docs/README.md`: link `docs/why-good-docs-and-tests-matter.md`, fix the
      blanket `cargo readme` statement + `.lib.rs` typo, and prune/repair its dead
      relative links (`docs/task_*.md` and non-existent `docs/done/` paths ignored by
      `lychee` via `^file://`).
- [x] Update `tui/src/lib.rs`, run `cargo rustdoc-fmt`, and regenerate `tui/README.md` via
      `cargo readme`: upgrade `## Automated Headless Testing & Benchmarking` (fixing the
      `environment.H` typo), add peer `## First-Class Documentation`, fix
      `scan_osc_sequence` → `OscScanResult::scan` drift, and verify legacy
      `r3bl-rs-utils`/`r3bl-cmdr` links at the bottom of `tui/src/lib.rs`. Keep
      `r3bl_tui = "0.7.8"` until Phase 3.
- [x] Update root `README.md`: upgrade `### Automated Headless Testing & Benchmarking`,
      add peer `### First-Class Documentation`, update doc/reference links to
      `docs/why-good-docs-and-tests-matter.md`, remove unshipped `spawny`, and remove
      stale `rc` from the `fish run.fish binaries` row. Keep `r3bl_tui = "0.7.8"` until
      Phase 3.
- [x] Update `run.fish`: remove all stale `rc` mentions (help text, `install-cargo-tools`
      / `update-cargo-tools` comments, and `set binaries`).
- [x] Confirm zero remaining `why-good-docs-matter` references across the repository.

### 1B. Release Notes Reconciliation, Tooling Alignment & Doc-Prep Commit

- [x] Reconcile all 5 standalone release notes on disk against `git diff <prev-tag>..HEAD`
      and current CLI schemas (dates/anchors final-synced at each crate's publish phase):
    - Create `docs/release-notes/r3bl_analytics_schema/v0_0_4.md` (stable-Rust cleanup,
      `docs.rs` metadata + fixed `documentation` URL, `Debug` derives, `const fn`
      constructor, dropped `smallstr`, `serde_json` moved to `[dev-dependencies]`,
      `[lints] workspace = true`, updated README/docs).
    - Reconcile `docs/release-notes/r3bl_tui/v0_8_0.md`: add nightly-Rust breaking change
      notice, upgraded testing + docs highlights, `why-good-docs-and-tests-matter.md`
      link, accurate OSC migration guidance (`core::ansi::osc` is `pub(crate)` — direct
      external imports to `r3bl_tui::*` / `r3bl_tui::core::ansi::*` and note removed
      `core::osc` path), typed-error/`try_*`/OSC migration fixes (including missed
      `setup_full_screen_tui()?` → `try_setup_full_screen_tui()` and unused snippet
      imports), `osc_diagnostics.rs` in examples (16 total), and pin `blob/main/` /
      `tree/main/` links to `v0.8.0-tui`.
    - Reconcile `docs/release-notes/r3bl-cmdr/v0_0_27.md`: add nightly-Rust breaking
      change notice (`cargo +nightly install r3bl-cmdr --force`), fix `env-source`
      long-only flags, document breaking CLI removals (`-l`/`-n`/`rc`, `--log-file`
      requiring `--enable-logging`) and `e73cdee5` highlights, list both bumped workspace
      deps (`r3bl_analytics_schema = "0.0.4"` and `r3bl_tui = "0.8.0"`), and omit unwired
      `self_upgrade`.
    - Reconcile `docs/release-notes/r3bl-build-infra/v0_0_6.md`: add nightly-Rust breaking
      change notice (`cargo +nightly install r3bl-build-infra --force`), document breaking
      CLI removals (`-c`/`-w`/`-d`/`--verbose`/`-v`, stale `--dry-run (-d)` and deleted
      `Verbosity` removed; `--dry-run`/`--skip-cargo-fmt` not new), frame the 54-term
      auto-linker as net-new since `v0.0.5` (removing inaccurate `49` /
      `19 New Seed Terms` framing), fix the `Cargo.toml` dependency diff (including new
      `r3bl-cmdr 0.0.27`, dropping false `once_cell`/`serde_json` claim), and add
      `e73cdee5` highlights.
    - Reconcile `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md`: add
      nightly-Rust breaking change notice
      (`cargo +nightly install r3bl-rust-analyzer-mcp-server --force`), document
      `e73cdee5` breaking CLI/library changes, `r3bl_tui 0.8.0` + `r3bl-cmdr 0.0.27`, and
      `docs.rs` updates (omit PR #497).
- [x] Update `lychee.toml`: remove `"docs/release-notes/.*"` (so all 5 standalone release
      notes are validated), remove stale entries (legacy `v[0-9].*-tui/CHANGELOG.md` regex
      and deleted `link_converter.rs`/`technical_term_linker.rs` paths), and add a
      temporary scoped regex excluding only the 5 unreleased wave tags
      (`v0\.0\.4-analytics_schema|v0\.8\.0-tui|v0\.0\.27-cmdr|v0\.0\.6-build-infra|v1\.2\.0-rust-analyzer-mcp-server`).
- [x] Update `.agents/skills/release-crate/SKILL.md`:
    - Add `r3bl_analytics_schema` Discoverability Intro block, fix malformed Markdown code
      fences, align `r3bl-cmdr` emojis (`😺 giti`, `🦜 edi`, `📜 env-source`), and update
      the 4 nightly crates' install/usage snippets (`cargo +nightly install ...`).
    - Add `analytics_schema` to the `cargo readme` list and move `cargo readme` _before_
      validation checks (`--clippy`/`--quick-doc`/`--test`/`cargo test --doc -q`).
    - Move `git diff` + manual review strictly _before_ commit/tag/publish; drop stale
      `wild` note, `--no-verify`, and `--allow-dirty` on clean-tree publish.
- [x] Clean up `docs/release-guide.md`: remove the manual `mktoc` TOC, remove stale `wild`
      / `--no-verify` / `git commit -S` / `git add -A` / `git push --tags` /
      `~/github/r3bl-open-core/` references across the prose overview, bash workflow, and
      `Deprecated workflow for archived crates` sections (collapsing the deprecated
      archived-crates section to a brief link to `r3bl-open-core-archive` and stripping
      `#` comments from its fence), remove stale `spawny` TODOs, update the release-notes
      install template to `cargo +nightly install <crate> --force`, and align with
      `SKILL.md`.
- [x] Format modified Markdown (`prettier --write`), run `./check.fish --quick` and
      `./check.fish --quick-doc` (validating `tui/src/lib.rs` intra-doc links including
      `OscScanResult::scan`), run `lychee` on all Phase 1 files (including the 5 release
      notes) _before_ committing (expecting only not-yet-pushed
      `blob/main/docs/why-good-docs-and-tests-matter.md` links to fail prior to push), and
      audit `git diff`.
- [x] **Mandatory manual review (before commit & push):** Verify every Phase 1 file.
    - [x] `docs/why-good-docs-and-tests-matter.md` _(renamed from
          `docs/why-good-docs-matter.md`)_
    - [x] `docs/README.md`
    - [x] `task/done/dd_parser_conformance.md` _(moved from `docs/`)_
    - [x] `task/done/ril.md` _(moved from `docs/`)_
    - [x] `README.md`
    - [x] `run.fish`
    - [x] `tui/src/lib.rs`
    - [x] `tui/README.md`
    - [x] `analytics_schema/src/lib.rs` & `analytics_schema/README.md` _(TOC removed +
          split docblock merged)_
    - [x] `cmdr/src/lib.rs` & `cmdr/README.md` _(TOC removed)_
    - [x] `build-infra/src/lib.rs` & `build-infra/README.md` _(TOC removed)_
    - [x] `tui/src/tui/terminal_lib_backends/crossterm_backend/mod.rs` _(stray blank line
          removed)_
    - [x] `CONTRIBUTING.md`, `cmdr/systemd-nspawn/README.md` _(TOCs removed)_
    - [x] `CHANGELOG.md` _(TOC removed, all 5 wave crate entries reconciled to
          `2026-12-24`, historical dead links fixed)_
    - [x] `cmdr/src/` binary emoji & name constants (`constants.rs`, `edi/app_main.rs`,
          `edi/clap_config.rs`, `env_source/clap_config.rs`, `giti/clap_config.rs`)
    - [x] Active `task/*.md` TOC cleanup _(18 additional files alongside
          `task_cleanup_miette_error_sloppiness.md`)_
    - [x] `task/task_v0_8_0_community_launch_posts.md`
    - [x] `task/land-pr-497-mcp-server.md` _(updated to `v1_3_0.md`)_
    - [x] `task/task_cleanup_miette_error_sloppiness.md` _(updated to `v0_8_0.md`)_
    - [x] `llms.txt` _(updated to `v0_8_0.md` and `v1_2_0.md`)_
    - [x] `lychee.toml`
    - [x] `.agents/skills/release-crate/SKILL.md`
    - [x] `docs/release-guide.md`
    - [x] `rust-analyzer-mcp-server/src/lib.rs` & `rust-analyzer-mcp-server/README.md`
          _(unified onto `cargo readme`)_
    - [x] `analytics_schema/Cargo.toml`, `AGENTS.md`, & `task/` scrub _(removed private
          repo references)_
    - [x] `docs/release-notes/` _(22 existing `vX.Y.Z.md` files renamed to `vX_Y_Z.md`)_
    - [x] `docs/release-notes/r3bl_analytics_schema/v0_0_4.md`
    - [x] `docs/release-notes/r3bl_tui/v0_8_0.md`
    - [x] `docs/release-notes/r3bl-cmdr/v0_0_27.md`
    - [x] `docs/release-notes/r3bl-build-infra/v0_0_6.md`
    - [x] `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md`
- [x] Explicitly stage, commit, and push **only** Phase 1 files to `origin/main` (leaving
      `git status` clean). Run `lychee` explicitly on all committed Phase 1 files
      (including the 5 release notes, since `check_lychee_changed_files` only scans
      `git diff --name-only HEAD`) and spot-check `https://youtu.be/V_qzqY1bb7I` outside
      `lychee`.

## Phase 2: Release `r3bl_analytics_schema` `0.0.4`

- [x] Redesign `r3bl_analytics_schema` as a clean-sheet 2-domain schema: replace
      `analytics_data.rs` (`AnalyticsRecord`, `AnalyticsEventNoTimestamp`,
      `TinyVecBackingStore`, `DEFAULT_TINY_VEC_SIZE`, `smallvec`) with private modules
      `client_event.rs` (`ClientAnalyticsEvent` with
      `maybe_proxy_user_id: Option<String>`) and `server_event.rs` (`ServerEventMetadata`
      with `chrono::DateTime<Utc>` + synced `UUIDv7` `event_id`, composed into nested-JSON
      `AnalyticsEvent { client, server }`), barrel re-exported from `lib.rs` alongside
      `chrono::{DateTime, Utc}` and `uuid::Uuid`. Update `cmdr` analytics call sites to
      `ClientAnalyticsEvent::new(...)` and `None`, and mark Phase 2 done in
      `task/task_remove_smallvec_and_smallstr.md`.
- [x] Finish `analytics_schema/src/lib.rs` doc updates before `cargo readme`: reorder
      sections (`# Why R3BL?` → `# Introduction` / `Core Types` / `Features` / `Usage`
      with Nightly Rust callout → `# Changelog` → `# Learn how these crates are built`
      with `docs/why-good-docs-and-tests-matter.md`), using plain backticks for the new
      crate types so `cargo readme` emits zero broken links in `README.md`.
- [x] Bump `version = "0.0.4"` in `analytics_schema/Cargo.toml` (adding `authors`,
      `keywords`, `categories`, and `chrono`, switching `uuid` to `v7` + `serde`, dropping
      `smallvec`, and bumping all external deps to latest respecting `min-publish-age`:
      `chrono 0.4.46`, `serde 1.0.230`, `uuid 1.29.3`, `serde_json 1.0.157`) and update
      `r3bl_analytics_schema` version in `cmdr/Cargo.toml`.
- [x] Update `CHANGELOG.md` (`### v0.0.4 (2026-12-24)`),
      `docs/release-notes/r3bl_analytics_schema/v0_0_4.md` (syncing breaking changes,
      Rust + nested JSON snippet, and `#v004-2026-12-24` anchor), and
      `docs/release-guide.md`. Fix pre-existing Phase 1 clippy/doc issues in
      `cmdr/src/env_source/clap_config.rs` and `rust-analyzer-mcp-server/src/lib.rs` /
      `README.md` (narrowing MCP config docs to Google Antigravity + generic MCP agents).
- [x] Update release tooling & scripts for latest-dependency upgrades: document the
      `cargo upgrade --dry-run --incompatible --verbose` + `cargo update`
      (`min-publish-age`) workflow in `.agents/skills/release-crate/SKILL.md` and
      `docs/release-guide.md`, add `cargo-edit` to `install-cargo-tools` and simplify
      `upgrade-deps` in `run.fish` (single workspace pass with `--incompatible` +
      `cargo update`), map `cargo-edit` → `cargo-upgrade` and `cargo-update` →
      `cargo-install-update` in `script_lib.fish`, and verify
      `fish run.fish install-cargo-tools`.
- [x] Run `/release` prep & verification per `Wave-Specific Protocol Deltas`
      (`./check.fish --full`, `cargo package --list`, and `cargo publish --dry-run`).
- [x] **Mandatory manual review (before commit, tag & publish):**
    - [x] `analytics_schema/src/lib.rs`
    - [x] `analytics_schema/src/client_event.rs` _(added)_
    - [x] `analytics_schema/src/server_event.rs` _(added)_
    - [x] `analytics_schema/src/analytics_data.rs` _(deleted)_
    - [x] `analytics_schema/Cargo.toml` _(re-review: external deps bumped to latest
          respecting `min-publish-age`)_
    - [x] `analytics_schema/README.md`
    - [x] `cmdr/Cargo.toml`
    - [x] `cmdr/src/analytics_client/report_analytics.rs`
    - [x] `cmdr/src/analytics_client/proxy_machine_id.rs`
    - [x] `cmdr/src/bin/giti.rs`
    - [x] `cmdr/src/bin/edi.rs`
    - [x] `cmdr/src/edi/state.rs`
    - [x] `cmdr/src/giti/branch/branch_delete_command.rs`
    - [x] `Cargo.lock` _(re-review: bumped `analytics_schema` deps)_
    - [x] `CHANGELOG.md` _(re-review: 23 entries trimmed + GH Release links per
          `task/task_fix_changelog.md`)_
    - [x] `docs/release-notes/r3bl_analytics_schema/v0_0_4.md` _(re-review: synced bumped
          dep versions + `shuttle.rs` bullet)_
    - [x] `docs/release-notes/r3bl_tui/v0_8_0.md` _(migrated unique bug fixes +
          `copypasta`/`emacs` note from `CHANGELOG.md`)_
    - [x] `docs/release-notes/r3bl-build-infra/v0_0_6.md` _(migrated 3 unique Fixed
          bullets from `CHANGELOG.md`)_
    - [x] `docs/release-guide.md` _(re-review: latest-dep + single-source-of-truth
          policy)_
    - [x] `.agents/skills/release-crate/SKILL.md` _(latest-dep + single-source-of-truth
          policy)_
    - [x] `run.fish` _(`cargo-edit` in `install-cargo-tools`, single-pass `upgrade-deps`)_
    - [x] `script_lib.fish` _(`cargo-edit` / `cargo-update` binary name mappings)_
    - [x] `.github/assets/star-history.svg` _(updated by `./check.fish --full`)_
    - [x] `task/task_remove_smallvec_and_smallstr.md`
    - [x] `task/task_cmdr_notify_binary.md` _(added — Phase 4 plan)_
    - [x] `task/task_fix_changelog.md` _(added — Phase 2 changelog deduplication plan)_
    - [x] `task/task_release_0_8_0_plan.md` _(updated Phase 2 + Phases 3–6 dep-bump
          protocol)_
    - [x] `cmdr/src/env_source/clap_config.rs` _(Phase 1 clippy fix)_
    - [x] `rust-analyzer-mcp-server/src/lib.rs` _(Phase 1 clippy/doc cleanup)_
    - [x] `rust-analyzer-mcp-server/README.md` _(regenerated)_
- [x] Complete `task/task_fix_changelog.md` (codify Single-Source-of-Truth split between
      `CHANGELOG.md` and `docs/release-notes/` in `.agents/skills/release-crate/SKILL.md`
      and `docs/release-guide.md`, migrate any unique details into release notes, and trim
      all 23 `CHANGELOG.md` entries with uniform bi-directional GitHub Release links).
- [ ] Obtain user publish approval, commit & tag `v0.0.4-analytics_schema`, run
      `cargo publish` on a clean tree, push + create GitHub Release, and verify
      `cargo search r3bl_analytics_schema` reports `0.0.4`.

## Phase 3: Release `r3bl_tui` `0.8.0`

- [ ] Complete `task/task_fix_degrade_color.md` (change `degrade_color()` to return
      `Option<TuiColor>`, centralize SGR color emission, zero-ANSI `ColorSupport::NoColor`
      rendering across `PixelCharRenderer` / `CliTextInline` / `CliStyle` / `DirectToAnsi`
      / `Crossterm`, and cached per-stream `Stdout` / `Stderr` color detection).
- [ ] Bump `version = "0.8.0"`, `[package] exclude`, and external dependencies in
      `tui/Cargo.toml` (plus refresh `Cargo.lock`), and update `r3bl_tui` version in
      `cmdr/Cargo.toml`, `build-infra/Cargo.toml`, and
      `rust-analyzer-mcp-server/Cargo.toml`.
- [ ] Update `tui/src/lib.rs` and root `README.md`: bump `r3bl_tui = "0.7.8"` → `"0.8.0"`,
      add the nightly-Rust toolchain requirement notice, and update all
      `cargo install r3bl-cmdr` snippets in `tui/src/lib.rs` to
      `cargo +nightly install r3bl-cmdr`.
- [ ] Verify `CHANGELOG.md` (`r3bl_tui` `### v0.8.0 (2026-12-24)`) and
      `docs/release-notes/r3bl_tui/v0_8_0.md` bottom anchor match the actual publish date
      (only update if published after `2026-12-24`), and update `docs/release-guide.md`
      (removing stale `r3bl_analytics_schema` dep note).
- [ ] Run `/release` prep & verification per `Wave-Specific Protocol Deltas`, using
      `./check.fish --full` (includes doctests) + `/test-cross-platform`.
- [ ] **Mandatory manual review (before commit, tag & publish):**
    - [ ] `tui/Cargo.toml`
    - [ ] `tui/src/lib.rs`
    - [ ] `tui/README.md`
    - [ ] `README.md`
    - [ ] `cmdr/Cargo.toml`
    - [ ] `build-infra/Cargo.toml`
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md` _(if publish date changed)_
    - [ ] `docs/release-notes/r3bl_tui/v0_8_0.md` _(if publish date changed)_
    - [ ] `docs/release-guide.md`
    - [ ] `.github/assets/star-history.svg` _(if updated by `--full`)_
- [ ] Obtain user publish approval; if `.github/assets/star-history.svg` was updated by
      `--full`, commit it (reviewed) before tagging so `git status` is clean. Commit & tag
      `v0.8.0-tui`, run `cargo publish` on a clean tree, push + create GitHub Release, and
      verify `cargo search r3bl_tui` reports `0.8.0`.

## Phase 4: Release `r3bl-cmdr` `0.0.27`

Execute after `r3bl_analytics_schema 0.0.4` and `r3bl_tui 0.8.0` are live on crates.io.

- [ ] Complete `task/task_modernize_cli_arg_help_text.md` (purge `clap` across the
      workspace with a native zero-dep R3BL CLI engine in `cmdr/src/common/cli/`,
      cross-referenced `r3bl_tui` ANSI-256 help styling + mandatory trailing `Examples:`,
      `giti` stub cleanup, and global `design-cli-args` skill rewrite).
- [ ] Complete `task/task_cmdr_notify_binary.md` (implement, cross-platform test, and
      manually review the new `notify` binary in `r3bl-cmdr` along with its `run.fish`,
      `systemd-nspawn`, `cmdr/src/lib.rs`, `README.md`, `CHANGELOG.md`,
      `docs/release-notes/r3bl-cmdr/v0_0_27.md`, and `docs/release-guide.md` updates) so
      `v0.0.27` ships with `giti`, `edi`, `env-source`, and `notify`.
- [ ] Bump `version = "0.0.27"`, `[package] exclude`, and external dependencies in
      `cmdr/Cargo.toml` (verifying `r3bl_analytics_schema = "0.0.4"` and
      `r3bl_tui = "0.8.0"`, plus refresh `Cargo.lock`), and update `r3bl-cmdr` version in
      `build-infra/Cargo.toml` and `rust-analyzer-mcp-server/Cargo.toml`.
- [ ] Update nightly install instructions and links across `r3bl-cmdr` touchpoints:
    - `cmdr/src/lib.rs`: update fenced and inline `cargo install r3bl-cmdr` instructions
      to `cargo +nightly install r3bl-cmdr --force` (with nightly toolchain note), add a
      brief link to `docs/why-good-docs-and-tests-matter.md`, and add
      ``[`r3bl_tui`]: https://crates.io/crates/r3bl_tui`` so `cargo readme` renders
      clickable links instead of bare ``[`r3bl_tui`]`` text.
    - `cmdr/src/analytics_client/ui_str.rs`: update doc comments and runtime upgrade
      prompt strings to `cargo +nightly install`.
    - Root `README.md`: update all `cargo install r3bl-cmdr` snippets to
      `cargo +nightly install r3bl-cmdr`.
- [ ] Verify `CHANGELOG.md` (`r3bl-cmdr` `### v0.0.27 (2026-12-24)`) and
      `docs/release-notes/r3bl-cmdr/v0_0_27.md` bottom anchor match the actual publish
      date (only update if published after `2026-12-24`), and update
      `docs/release-guide.md`.
- [ ] Run `/release` prep & verification per `Wave-Specific Protocol Deltas`.
- [ ] **Mandatory manual review (before commit, tag & publish):**
    - [ ] `cmdr/Cargo.toml`
    - [ ] `cmdr/src/lib.rs`
    - [ ] `cmdr/src/analytics_client/ui_str.rs`
    - [ ] `cmdr/README.md`
    - [ ] `README.md`
    - [ ] `build-infra/Cargo.toml`
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md` _(if publish date changed)_
    - [ ] `docs/release-notes/r3bl-cmdr/v0_0_27.md` _(if publish date changed)_
    - [ ] `docs/release-guide.md`
- [ ] Obtain user publish approval, commit & tag `v0.0.27-cmdr`, run `cargo publish` on a
      clean tree, push + create GitHub Release, verify `cargo search r3bl-cmdr` reports
      `0.0.27`, and run `cargo install --path cmdr --force`.

## Phase 5: Release `r3bl-build-infra` `0.0.6`

Execute after `r3bl-cmdr 0.0.27` is live on crates.io.

- [ ] Bump `version = "0.0.6"`, `[package] exclude`, and external dependencies in
      `build-infra/Cargo.toml` (verifying `r3bl_tui = "0.8.0"` and `r3bl-cmdr = "0.0.27"`,
      plus refresh `Cargo.lock`), and remove stale lockfile
      (`git rm build-infra/Cargo.lock`).
- [ ] Update `build-infra/src/lib.rs` and root `README.md`: fix `FileChunk::NonDoc` →
      `FileChunk::Code` drift in `build-infra/src/lib.rs`, add a brief link to
      `docs/why-good-docs-and-tests-matter.md`, and update `r3bl-build-infra` install
      instructions in `build-infra/src/lib.rs` and root `README.md` to
      `cargo +nightly install r3bl-build-infra --force` (note: `build-infra/src/lib.rs`
      has `// rustdoc-fmt: skip`, so format edits manually or via `--lines-force`).
- [ ] Verify `CHANGELOG.md` (`r3bl-build-infra` `### v0.0.6 (2026-12-24)`) and
      `docs/release-notes/r3bl-build-infra/v0_0_6.md` bottom anchor match the actual
      publish date (only update if published after `2026-12-24`), and update
      `docs/release-guide.md` (adding `r3bl-cmdr` to its dependency note).
- [ ] Run `/release` prep & verification per `Wave-Specific Protocol Deltas`.
- [ ] **Mandatory manual review (before commit, tag & publish):**
    - [ ] `build-infra/Cargo.toml`
    - [ ] `build-infra/Cargo.lock` (deleted)
    - [ ] `build-infra/src/lib.rs`
    - [ ] `build-infra/README.md`
    - [ ] `README.md`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md` _(if publish date changed)_
    - [ ] `docs/release-notes/r3bl-build-infra/v0_0_6.md` _(if publish date changed)_
    - [ ] `docs/release-guide.md`
- [ ] Obtain user publish approval, commit & tag `v0.0.6-build-infra`, run `cargo publish`
      on a clean tree, push + create GitHub Release, and run
      `cargo install --path build-infra --force`.

## Phase 6: Release `r3bl-rust-analyzer-mcp-server` `1.2.0` & Post-Wave Housekeeping

Execute after `r3bl-cmdr 0.0.27` is live on crates.io.

- [ ] Bump `version = "1.2.0"`, `[package] exclude`, and external dependencies in
      `rust-analyzer-mcp-server/Cargo.toml` (verifying `r3bl_tui = "0.8.0"` and
      `r3bl-cmdr = "0.0.27"`, refreshing `Cargo.lock`, and scrubbing any remaining
      `Claude`/`Cursor` mentions in `Cargo.toml` and `v1_2_0.md` to match `lib.rs`).
- [ ] Update `rust-analyzer-mcp-server/src/lib.rs` install instructions to
      `cargo +nightly install r3bl-rust-analyzer-mcp-server --force` (with nightly
      toolchain note) and add a brief link to `docs/why-good-docs-and-tests-matter.md`,
      then regenerate `rust-analyzer-mcp-server/README.md` via `cargo readme`.
- [ ] Verify `CHANGELOG.md` (`r3bl-rust-analyzer-mcp-server` `### v1.2.0 (2026-12-24)`)
      and `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md` bottom anchor match
      the actual publish date (only update if published after `2026-12-24`), and add
      `r3bl-rust-analyzer-mcp-server` to `docs/release-guide.md`.
- [ ] Run `/release` prep & verification per `Wave-Specific Protocol Deltas`.
- [ ] **Mandatory manual review (before commit, tag & publish):**
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `rust-analyzer-mcp-server/src/lib.rs`
    - [ ] `rust-analyzer-mcp-server/README.md`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md` _(if publish date changed)_
    - [ ] `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md` _(if publish date
          changed)_
    - [ ] `docs/release-guide.md`
- [ ] Obtain user publish approval, commit & tag `v1.2.0-rust-analyzer-mcp-server`, run
      `cargo publish` on a clean tree, push + create GitHub Release, and run
      `cargo install --path rust-analyzer-mcp-server --force`.
- [ ] **Post-wave housekeeping:** Remove the temporary 5-tag exclusion from `lychee.toml`
      and re-run `lychee` across `CHANGELOG.md` and `docs/release-notes/` to verify all 5
      published tags resolve, move `task/task_release_0_8_0_plan.md` →
      `task/done/task_release_0_8_0_plan.md`, check off and update its link
      (`done/task_release_0_8_0_plan.md`) in `task/task_prepare_v0_8_0_meta_task.md`,
      audit `git diff`, and review before committing/pushing a final `[task]` housekeeping
      commit so `main` ends clean:
    - [ ] `lychee.toml`
    - [ ] `task/done/task_release_0_8_0_plan.md` _(moved from
          `task/task_release_0_8_0_plan.md`)_
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
