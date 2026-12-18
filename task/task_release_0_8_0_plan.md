Task: Release v0.8.0 Wave (`r3bl_tui`, `r3bl-cmdr`, `r3bl-build-infra`)

# Overview

Execute the coordinated v0.8.0 release wave across `r3bl_tui`, `r3bl-cmdr`, and
`r3bl-build-infra` using the `/release-crate` skill, decoupling `self_upgrade` Phases 3–8
(`0.8.x` / `0.9.x`) and decoupling PR #497 + the `r3bl-rust-analyzer-mcp-server 1.2.0`
release (tracked independently in `task/land-pr-497-mcp-server.md`).

## Publication Order & Target Versions

1. **`r3bl_tui`**: `0.7.8` → **`0.8.0`** (`v0.8.0-tui`) — includes
   `task/task_feature_docs_and_real_testing_in_roc_0_8_0.md`.
2. **`r3bl-cmdr`**: `0.0.26` → **`0.0.27`** (`v0.0.27-cmdr`) — depends on
   `r3bl_tui 0.8.0`; leaves `cmdr/src/self_upgrade/` as-is (unwired in binaries).
3. **`r3bl-build-infra`**: `0.0.5` → **`0.0.6`** (`v0.0.6-build-infra`) — depends on
   `r3bl_tui 0.8.0` and `r3bl-cmdr 0.0.27`.

> **Note on `r3bl-rust-analyzer-mcp-server`:** Phases 1 and 2 still update the workspace
> path/version dependencies (`r3bl_tui = "0.8.0"` and `r3bl-cmdr = "0.0.27"`) inside
> `rust-analyzer-mcp-server/Cargo.toml` (keeping its package version at `1.1.4`) so the
> workspace remains consistent. Landing PR #497 and releasing
> `r3bl-rust-analyzer-mcp-server 1.2.0` (`v1.2.0-rust-analyzer-mcp-server`) are tracked in
> `task/land-pr-497-mcp-server.md` after this wave completes.

## Worktree Execution Model

- **`~/github/roc` (`main` branch):** Execute **Phases 1, 2, and 3** here. The
  `/release-crate` workflow requires releasing, tagging, and pushing from a clean `main`
  branch.
- After Phase 3 completes, fast-forward linked worktrees (`~/github/roc-mcp-server` and
  `~/github/roc-binaries`) to `main` via `git -C <worktree> merge --ff-only main` so
  `task/land-pr-497-mcp-server.md` starts cleanly from `v0.0.6-build-infra`.

## Decisions & Invariants

- **Keep `self_upgrade` in `r3bl-cmdr` as-is (`pub mod self_upgrade`):** No binary flattens
  `UpgradeCLIArgs` or invokes `upgrade_journey!`, so `self_upgrade` is inert at runtime
  while remaining publicly exported (visible on `docs.rs` and available to external crates
  like `r3bl-base`). Omit it from user-facing `v0.0.27` changelog and release notes; keep
  `task/task_binaries_self_upgrade_support.md` in `task/task_prepare_v0_8_0_meta_task.md`
  for `0.8.x` / `0.9.x`.
- **Hold `r3bl_analytics_schema` at `0.0.3`:** Skip releasing `0.0.4` in this wave
  (`r3bl-cmdr 0.0.27` builds and publishes cleanly against `0.0.3`); revisit alongside the
  `r3bl-base` backend and `self_upgrade` rollout after `0.8.0`.
- **Trim crates.io tarballs:** Add per-crate `[package] exclude = [...]` lists in each
  crate's `Cargo.toml` (and `git rm build-infra/Cargo.lock`) so repo-internal flamegraphs,
  videos, nspawn scripts, and `AGENTS.md` files are excluded from `.crate` uploads.
- **`lychee` & `./check.fish --full` hygiene:** Exclude unreleased `/releases/tag/v.*`
  URLs in `lychee.toml` and push the Phase 1 doc-prep commit (renaming
  `docs/why-good-docs-and-tests-matter.md`) to `origin/main` before running
  `./check.fish --full` so `lychee` hits zero 404s. Also inspect `git status` after
  `--full` because `check_star_history` may modify `.github/assets/star-history.svg`.
- **Bi-directional release linking & tag pinning:** Keep `CHANGELOG.md` headers
  (`### vX.Y.Z (YYYY-MM-DD)`) and bottom anchors in `docs/release-notes/<crate>/vX.Y.Z.md`
  synchronized to the actual release date (re-running `mktoc CHANGELOG.md` and
  `prettier --write CHANGELOG.md`), and pin `blob/main/` / `tree/main/` links in
  `docs/release-notes/r3bl_tui/v0.8.0.md` to `v0.8.0-tui`.
- **README generation rule:** Run `cargo readme > README.md` for `tui`, `cmdr`, and
  `build-infra` *after* `./check.fish` formatting passes so rustdoc formatting never
  leaves `README.md` out of sync with `src/lib.rs`.
- **Separate `./check.fish` invocations:** `check.fish` only parses `$argv[1]`, so run
  `--fmt`, `--clippy`, `--quick-doc`, and `--test` as separate commands.
- **Publish guardrails:** Always dry-run
  (`cargo publish --dry-run --allow-dirty --no-verify`), get explicit user confirmation
  before every `cargo publish`, stage release files explicitly (including `Cargo.lock`; no
  `git add -A`), omit `-S` on release commits, and verify `cargo search <crate>`
  propagation before publishing downstream crates.

# Implementation plan

## Phase 1: Feature Docs & Release `r3bl_tui` `0.8.0`

Execute in `~/github/roc` (`main`). Complete the First-Class Docs & Real-Code Testing
work, reconcile pre-`e73cdee5` release-note drift, and publish `r3bl_tui 0.8.0`.

- [ ] Complete `task/task_feature_docs_and_real_testing_in_roc_0_8_0.md`:
    - `git mv docs/why-good-docs-matter.md docs/why-good-docs-and-tests-matter.md` and
      expand into the consolidated manifesto (shared ethos framing with Richard Hipp's
      SQLite talk), linking from `docs/README.md`, `tui/src/lib.rs`, `README.md`,
      `docs/release-notes/r3bl_tui/v0.8.0.md`, and `CHANGELOG.md`.
    - Fix the `environment.H` typo in `tui/src/lib.rs`, remove stale `rc` from the
      `fish run.fish binaries` row in root `README.md`, and verify zero remaining
      `why-good-docs-matter` links (`rg "why-good-docs-matter"`).
- [ ] Prepare `lychee.toml` and push the Phase 1 doc-prep commit before `--full`:
    - Add an exclude rule in `lychee.toml` for unreleased `/releases/tag/v.*` URLs
      (`^https?://github\.com/r3bl-org/r3bl-open-core/releases/tag/v[0-9]`).
    - Commit and push the manifesto/doc-prep changes (`docs/why-good-docs-and-tests-matter.md`,
      `docs/README.md`, `README.md`, `tui/src/lib.rs`, `lychee.toml`) to `origin/main` so
      `blob/main/docs/why-good-docs-and-tests-matter.md` resolves when `lychee` runs.
- [ ] Bump `version = "0.8.0"` in `tui/Cargo.toml`, add
      `exclude = ["*.perf-folded", "r3bl-tui.svg", "**/AGENTS.md"]` under `[package]`,
      and update `r3bl_tui = { path = "../tui", version = "0.8.0" }` in `cmdr/Cargo.toml`,
      `build-infra/Cargo.toml`, and `rust-analyzer-mcp-server/Cargo.toml`.
- [ ] Update `CHANGELOG.md` under `r3bl_tui` `### v0.8.0`:
    - Set actual release date (replacing `2026-09-18`).
    - Fix `App::app_render` (`miette::Result<()>` instead of `CommonResult`) and document
      crate-wide removal of `CommonResult`, `CommonError`, and `TuiAvailability`, plus
      breaking OSC renames (`core::osc` now crate-private; `OscController` → `OscSender`,
      `OscEvent` → `OscPtyEvent`, `OscBuffer` → `PtyOscProgressScanner`).
    - Add `e73cdee5` changes: typed `thiserror::Error + miette::Diagnostic` errors,
      `try_*` prefix standardization, `report_unrecoverable_error()`, dropped `clap` and
      `sha2` dependencies, `StdThreadTokioRunner`, `HexSlice`, `ETXTBSY`-safe `exec_file`,
      `TempDir` / `HermeticExecContext`, `--document-private-items`, and Windows ConPTY /
      `readline_async` fixes.
    - Run `mktoc CHANGELOG.md` and `prettier --write CHANGELOG.md`.
- [ ] Update `docs/release-notes/r3bl_tui/v0.8.0.md`:
    - Fix drifted `try_*` code snippets (`try_setup_full_screen_tui`, `try_start` /
      `try_start_async`, `try_send_*_query`).
    - Fix the inaccurate "Non-Breaking / backward-compatible `core/osc`" callout and add
      Migration Guide subsections for typed library errors / `try_*` naming and OSC
      renames (`OscController` → `OscSender`, `OscEvent` → `OscPtyEvent`,
      `OscBuffer` → `PtyOscProgressScanner`).
    - Add `osc_diagnostics.rs` to Interactive Demos and reconcile the demo count.
    - Pin all `blob/main/` and `tree/main/` reference links at the bottom of `v0.8.0.md`
      to `v0.8.0-tui` (`blob/v0.8.0-tui/` and `tree/v0.8.0-tui/`), and sync the bottom
      `[r3bl_tui v0.8.0 Changelog Entry]` anchor to the release date.
- [ ] Run `cargo update --workspace`, `./check.fish --full` (check `git status` for any
      `.github/assets/star-history.svg` update), and `/test-cross-platform` (Linux, macOS,
      Windows).
- [ ] Update `docs/release-guide.md` for `v0.8.0-tui` and regenerate `tui/README.md`
      *after* formatting (`cd tui && cargo readme > README.md && cd ..`).
- [ ] Verify trimmed tarball contents (`cargo package --list --allow-dirty --manifest-path tui/Cargo.toml`)
      and dry-run publish:
      `cd tui && cargo publish --dry-run --allow-dirty --no-verify && cd ..`.
- [ ] Obtain explicit user confirmation before publishing `r3bl_tui 0.8.0` to crates.io.
- [ ] Commit, tag, publish, and release `v0.8.0-tui`:
    - Explicit `git add` (including `Cargo.lock`), `git commit -m "v0.8.0-tui"`, and
      `git tag -a v0.8.0-tui -m "v0.8.0-tui"`.
    - `cd tui && cargo publish --no-verify --allow-dirty && cd ..`.
    - Verify crates.io propagation (`cargo search r3bl_tui` shows `0.8.0`).
    - `git push origin main && git push origin v0.8.0-tui`.
    - `gh release create v0.8.0-tui --title "v0.8.0-tui" --notes-file docs/release-notes/r3bl_tui/v0.8.0.md`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase and confirm
      `r3bl_tui 0.8.0` is live on crates.io and GitHub Releases.
    - [ ] `docs/why-good-docs-and-tests-matter.md`
    - [ ] `docs/README.md`
    - [ ] `README.md`
    - [ ] `lychee.toml`
    - [ ] `tui/Cargo.toml`
    - [ ] `tui/src/lib.rs`
    - [ ] `tui/README.md`
    - [ ] `cmdr/Cargo.toml`
    - [ ] `build-infra/Cargo.toml`
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl_tui/v0.8.0.md`
    - [ ] `docs/release-guide.md`

## Phase 2: Release `r3bl-cmdr` `0.0.27`

Execute in `~/github/roc` (`main`) after `r3bl_tui 0.8.0` is live on crates.io. Keep
`cmdr/src/self_upgrade/` as-is (`pub mod self_upgrade`, unwired in binaries).

- [ ] Bump `version = "0.0.27"` in `cmdr/Cargo.toml`, add
      `exclude = ["videos/", "systemd-nspawn/", "*.svg"]` under `[package]`, and update
      `r3bl-cmdr = { path = "../cmdr", version = "0.0.27" }` in `build-infra/Cargo.toml`
      and `rust-analyzer-mcp-server/Cargo.toml`.
- [ ] Update `CHANGELOG.md` under `r3bl-cmdr` `### v0.0.27`:
    - Set actual release date (replacing `2026-09-18`).
    - Add breaking CLI changes: long-only CLI standardization removing `-l`
      (`--enable-logging`) and `-n` (`--no-analytics`) from `edi`/`giti`, `--log-file`
      requiring `--enable-logging`, and removal of `rc` (from `c3ff5bb3`).
    - Add `e73cdee5` changes: XDG path consolidation (`r3bl_file_paths`) and
      `report_unrecoverable_error()` exit handling. Omit `self_upgrade` from user-facing
      notes.
    - Run `mktoc CHANGELOG.md` and `prettier --write CHANGELOG.md`.
- [ ] Update `docs/release-notes/r3bl-cmdr/v0.0.27.md`:
    - Fix broken `env-source` CLI examples (`-i`/`-o` → `--input-file`/`--output-format`).
    - Add the breaking CLI changes (`-l`/`-n` and `rc` removal) and `e73cdee5` highlights
      (excluding `self_upgrade`), and sync the bottom `#v0027-YYYY-MM-DD` anchor.
- [ ] Run `cargo update --workspace`, then run `./check.fish --fmt`, `./check.fish --clippy`,
      `./check.fish --quick-doc`, and `./check.fish --test` (separate invocations).
- [ ] Update `docs/release-guide.md` for `v0.0.27-cmdr` and regenerate `cmdr/README.md`
      *after* formatting (`cd cmdr && cargo readme > README.md && cd ..`).
- [ ] Verify trimmed tarball contents (`cargo package --list --allow-dirty --manifest-path cmdr/Cargo.toml`)
      and dry-run publish:
      `cd cmdr && cargo publish --dry-run --allow-dirty --no-verify && cd ..`.
- [ ] Obtain explicit user confirmation before publishing `r3bl-cmdr 0.0.27` to crates.io.
- [ ] Commit, tag, publish, release, and reinstall `v0.0.27-cmdr`:
    - Explicit `git add` (including `Cargo.lock`), `git commit -m "v0.0.27-cmdr"`, and
      `git tag -a v0.0.27-cmdr -m "v0.0.27-cmdr"`.
    - `cd cmdr && cargo publish --no-verify --allow-dirty && cd ..`.
    - Verify crates.io propagation (`cargo search r3bl-cmdr` shows `0.0.27`).
    - `git push origin main && git push origin v0.0.27-cmdr`.
    - `gh release create v0.0.27-cmdr --title "v0.0.27-cmdr" --notes-file docs/release-notes/r3bl-cmdr/v0.0.27.md`.
    - Reinstall locally: `cargo install --path cmdr --force`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase and confirm
      `r3bl-cmdr 0.0.27` is live on crates.io and GitHub Releases.
    - [ ] `cmdr/Cargo.toml`
    - [ ] `cmdr/README.md`
    - [ ] `build-infra/Cargo.toml`
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl-cmdr/v0.0.27.md`
    - [ ] `docs/release-guide.md`

## Phase 3: Release `r3bl-build-infra` `0.0.6`

Execute in `~/github/roc` (`main`) after `r3bl-cmdr 0.0.27` is live on crates.io.

- [ ] Bump `version = "0.0.6"` in `build-infra/Cargo.toml` (verifying `r3bl_tui = "0.8.0"`
      and `r3bl-cmdr = "0.0.27"`), add
      `exclude = ["AGENTS.md", "reference/", "**/AGENTS.md"]` under `[package]`, and
      remove stale `build-infra/Cargo.lock` (`git rm build-infra/Cargo.lock`).
- [ ] Fix `FileChunk::NonDoc` → `FileChunk::Code` in `build-infra/src/lib.rs` so the
      generated `build-infra/README.md` matches the actual CST enum variant.
- [ ] Update `CHANGELOG.md` (`r3bl-build-infra` `### v0.0.6`) and
      `docs/release-notes/r3bl-build-infra/v0.0.6.md`:
    - Set actual release date (replacing `2026-09-18`) and sync the bottom
      `#v006-YYYY-MM-DD` anchor.
    - Document breaking long-only CLI standardization: remove `-d` from the `--dry-run`
      note and document removal of `-c` (`--check`) and `-v` (`--verbose`) since `v0.0.5`.
    - Fix the inaccurate `once_cell`/`serde_json` dependency-removal claim to match the
      actual `v0.0.5` diff (removed `pulldown-cmark`, `pulldown-cmark-to-cmark`, `regex`,
      `pretty_assertions`, `tempfile`; added `r3bl-cmdr`, `tracing`, `thiserror`, `json5`,
      and dev-dep `similar`).
    - Add `e73cdee5` changes: uniform `--enable-logging`, `--log-file`, `--no-analytics`
      flags (`r3bl-cmdr 0.0.27`), `report_unrecoverable_error()` exit handling, typed
      errors (`run_cargo_fmt.rs`), and `r3bl_tui::TempDir` test migration.
    - Run `mktoc CHANGELOG.md` and `prettier --write CHANGELOG.md`.
- [ ] Run `cargo update --workspace`, then run `./check.fish --fmt`, `./check.fish --clippy`,
      `./check.fish --quick-doc`, and `./check.fish --test` (separate invocations).
- [ ] Update `docs/release-guide.md` for `v0.0.6-build-infra` (adding `r3bl-cmdr` to its
      dependency comment alongside `r3bl_tui`) and regenerate `build-infra/README.md`
      *after* formatting (`cd build-infra && cargo readme > README.md && cd ..`).
- [ ] Verify trimmed tarball contents (`cargo package --list --allow-dirty --manifest-path build-infra/Cargo.toml`)
      and dry-run publish:
      `cd build-infra && cargo publish --dry-run --allow-dirty --no-verify && cd ..`.
- [ ] Obtain explicit user confirmation before publishing `r3bl-build-infra 0.0.6` to
      crates.io.
- [ ] Commit, tag, publish, release, and reinstall `v0.0.6-build-infra`:
    - Explicit `git add` (including `Cargo.lock` and deleted `build-infra/Cargo.lock`),
      `git commit -m "v0.0.6-build-infra"`, and
      `git tag -a v0.0.6-build-infra -m "v0.0.6-build-infra"`.
    - `cd build-infra && cargo publish --no-verify --allow-dirty && cd ..`.
    - Verify crates.io shows `0.0.6` (`cargo search r3bl-build-infra`).
    - `git push origin main && git push origin v0.0.6-build-infra`.
    - `gh release create v0.0.6-build-infra --title "v0.0.6-build-infra" --notes-file docs/release-notes/r3bl-build-infra/v0.0.6.md`.
    - Reinstall locally: `cargo install --path build-infra --force`.
- [ ] Fast-forward linked worktrees to `main` so `task/land-pr-497-mcp-server.md` starts
      cleanly from `v0.0.6-build-infra` (`git -C ~/github/roc-mcp-server merge --ff-only main`
      and `git -C ~/github/roc-binaries merge --ff-only main` after verifying clean state),
      and check off `task_release_0_8_0_plan.md` in `task/task_prepare_v0_8_0_meta_task.md`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase and confirm
      `r3bl-build-infra 0.0.6` is live on crates.io and GitHub Releases.
    - [ ] `build-infra/Cargo.toml`
    - [ ] `build-infra/Cargo.lock` (deleted)
    - [ ] `build-infra/src/lib.rs`
    - [ ] `build-infra/README.md`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl-build-infra/v0.0.6.md`
    - [ ] `docs/release-guide.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
