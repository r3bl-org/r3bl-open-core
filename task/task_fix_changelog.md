Task: Deduplicate Changelog vs. Release Notes

# Overview

Establish a strict **Single Source of Truth** boundary between `CHANGELOG.md` and
standalone release notes in `docs/release-notes/<crate>/vX_Y_Z.md`, codify that policy in
`.agents/skills/release-crate/SKILL.md` and `docs/release-guide.md`, and trim all **23
existing `CHANGELOG.md` entries** that already have standalone release-note files so they
become concise, scannable overviews with uniform bi-directional GitHub Release links.

Previously, small and medium releases copied their full release-note bullet lists
word-for-word into `CHANGELOG.md`, creating drift whenever a release note or changelog
entry was edited. Tracked as a prerequisite step in Phase 2 of
`task/task_release_0_8_0_plan.md`.

# Direction & Guardrails

## Single-Source-of-Truth Split

- **`docs/release-notes/<crate>/vX_Y_Z.md` (Canonical Release Detail / GitHub Release):**
  Owns the full release story — standardized discoverability intro, motivation, full
  Breaking Changes & Migration Guide, code/JSON snippets, exact dependency version bumps,
  GIFs/diagrams, and benchmarks. Always ends with a bi-directional link back to its
  `CHANGELOG.md` anchor.
- **`CHANGELOG.md` (Scannable Index / Executive Overview):** Keeps only the version header
  (`### vX.Y.Z (YYYY-MM-DD)`), the bi-directional `> 🔗 **Release Notes**:` callout
  pointing to the GitHub Release
  (`https://github.com/r3bl-org/r3bl-open-core/releases/tag/vX.Y.Z-<crate>`), and a brief,
  scannable overview (1–2 sentences or 2–5 terse 1-line category highlights across
  `Breaking Changes` / `Added` / `Changed` / `Fixed`). Never copy-paste full release-note
  prose, sub-bullets, code blocks, or inline GIFs into `CHANGELOG.md`.

## Invariants

- **Zero information loss:** Before trimming any `CHANGELOG.md` entry, verify every unique
  detail (fixes, breaking changes, CLI removals, or links) already exists in its
  corresponding `docs/release-notes/<crate>/vX_Y_Z.md`. Migrate any missing bullets into
  the release note first (already identified: 3 unique **Fixed** bullets in
  `r3bl-build-infra v0.0.6`).
- **Untouched entries:** Leave entries without standalone release notes untouched in
  `CHANGELOG.md` — specifically `r3bl-build-infra v0.0.3`, all
  `Rust Development Power Tools` sections,
  `r3bl-rust-analyzer-mcp-server v1.0.0`–`v1.1.4`, older pre-`v0.7.2` / pre-`v0.0.20` /
  `v0.0.1`–`v0.0.3` entries, and archived crates.
- **Bi-directional link consistency:** All 18 historical releases already have live GitHub
  Releases matching their tags (verified via `gh release list`). Add uniform
  `> 🔗 **Release Notes**: [vX.Y.Z-<crate>]` callouts and bottom reference definitions for
  all 18 historical entries alongside the 5 v0.8.0-wave entries.
- **Reference-definition hygiene:** Prune bottom reference definitions in `CHANGELOG.md`
  that become unused after trimming, while preserving every definition still referenced by
  untouched entries.
- **Formatting & link verification:** Run `prettier --write` on all modified Markdown
  files and verify all URLs (including all 18 newly added historical GitHub Release URLs)
  pass `lychee` cleanly.

# Affected Entries Inventory

All **23 entries** in `CHANGELOG.md` that have standalone release notes in
`docs/release-notes/`:

## `r3bl_analytics_schema` (1 entry)

| Version  | `CHANGELOG.md` Lines | Release Notes File                                   | GH Release / Tag                      | Link Status |
| :------- | :------------------- | :--------------------------------------------------- | :------------------------------------ | :---------- |
| `v0.0.4` | `1611–1661` (~50 L)  | `docs/release-notes/r3bl_analytics_schema/v0_0_4.md` | `v0.0.4-analytics_schema` _(Phase 2)_ | Present     |

## `r3bl_tui` (8 entries)

| Version  | `CHANGELOG.md` Lines | Release Notes File                      | GH Release / Tag         | Link Status |
| :------- | :------------------- | :-------------------------------------- | :----------------------- | :---------- |
| `v0.8.0` | `241–334` (~94 L)    | `docs/release-notes/r3bl_tui/v0_8_0.md` | `v0.8.0-tui` _(Phase 3)_ | Present     |
| `v0.7.8` | `335–351` (~17 L)    | `docs/release-notes/r3bl_tui/v0_7_8.md` | `v0.7.8-tui` _(live)_    | Add         |
| `v0.7.7` | `352–443` (~92 L)    | `docs/release-notes/r3bl_tui/v0_7_7.md` | `v0.7.7-tui` _(live)_    | Add         |
| `v0.7.6` | `444–451` (~8 L)     | `docs/release-notes/r3bl_tui/v0_7_6.md` | `v0.7.6-tui` _(live)_    | Add         |
| `v0.7.5` | `452–459` (~8 L)     | `docs/release-notes/r3bl_tui/v0_7_5.md` | `v0.7.5-tui` _(live)_    | Add         |
| `v0.7.4` | `460–487` (~28 L)    | `docs/release-notes/r3bl_tui/v0_7_4.md` | `v0.7.4-tui` _(live)_    | Add         |
| `v0.7.3` | `488–516` (~29 L)    | `docs/release-notes/r3bl_tui/v0_7_3.md` | `v0.7.3-tui` _(live)_    | Add         |
| `v0.7.2` | `517–563` (~47 L)    | `docs/release-notes/r3bl_tui/v0_7_2.md` | `v0.7.2-tui` _(live)_    | Add         |

## `r3bl-cmdr` (8 entries)

| Version   | `CHANGELOG.md` Lines | Release Notes File                        | GH Release / Tag           | Link Status |
| :-------- | :------------------- | :---------------------------------------- | :------------------------- | :---------- |
| `v0.0.27` | `1086–1151` (~66 L)  | `docs/release-notes/r3bl-cmdr/v0_0_27.md` | `v0.0.27-cmdr` _(Phase 4)_ | Present     |
| `v0.0.26` | `1152–1160` (~9 L)   | `docs/release-notes/r3bl-cmdr/v0_0_26.md` | `v0.0.26-cmdr` _(live)_    | Add         |
| `v0.0.25` | `1161–1172` (~12 L)  | `docs/release-notes/r3bl-cmdr/v0_0_25.md` | `v0.0.25-cmdr` _(live)_    | Add         |
| `v0.0.24` | `1173–1181` (~9 L)   | `docs/release-notes/r3bl-cmdr/v0_0_24.md` | `v0.0.24-cmdr` _(live)_    | Add         |
| `v0.0.23` | `1182–1192` (~11 L)  | `docs/release-notes/r3bl-cmdr/v0_0_23.md` | `v0.0.23-cmdr` _(live)_    | Add         |
| `v0.0.22` | `1193–1223` (~31 L)  | `docs/release-notes/r3bl-cmdr/v0_0_22.md` | `v0.0.22-cmdr` _(live)_    | Add         |
| `v0.0.21` | `1224–1239` (~16 L)  | `docs/release-notes/r3bl-cmdr/v0_0_21.md` | `v0.0.21-cmdr` _(live)_    | Add         |
| `v0.0.20` | `1240–1252` (~13 L)  | `docs/release-notes/r3bl-cmdr/v0_0_20.md` | `v0.0.20-cmdr` _(live)_    | Add         |

## `r3bl-build-infra` (5 entries; `v0.0.3` stays intact)

| Version  | `CHANGELOG.md` Lines | Release Notes File                              | GH Release / Tag                 | Link Status |
| :------- | :------------------- | :---------------------------------------------- | :------------------------------- | :---------- |
| `v0.0.6` | `1424–1522` (~99 L)  | `docs/release-notes/r3bl-build-infra/v0_0_6.md` | `v0.0.6-build-infra` _(Phase 5)_ | Present     |
| `v0.0.5` | `1523–1531` (~9 L)   | `docs/release-notes/r3bl-build-infra/v0_0_5.md` | `v0.0.5-build-infra` _(live)_    | Add         |
| `v0.0.4` | `1532–1546` (~15 L)  | `docs/release-notes/r3bl-build-infra/v0_0_4.md` | `v0.0.4-build-infra` _(live)_    | Add         |
| `v0.0.2` | `1567–1581` (~15 L)  | `docs/release-notes/r3bl-build-infra/v0_0_2.md` | `v0.0.2-build-infra` _(live)_    | Add         |
| `v0.0.1` | `1582–1608` (~27 L)  | `docs/release-notes/r3bl-build-infra/v0_0_1.md` | `v0.0.1-build-infra` _(live)_    | Add         |

## `r3bl-rust-analyzer-mcp-server` (1 entry)

| Version  | `CHANGELOG.md` Lines | Release Notes File                                           | GH Release / Tag                            | Link Status |
| :------- | :------------------- | :----------------------------------------------------------- | :------------------------------------------ | :---------- |
| `v1.2.0` | `1682–1720` (~39 L)  | `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md` | `v1.2.0-rust-analyzer-mcp-server` _(Ph. 6)_ | Present     |

# Implementation plan

## Phase 1: Codify Policy & Zero-Information-Loss Audit

- [x] Update `.agents/skills/release-crate/SKILL.md` (Steps 3 & 4 and Checklist Summary)
      to codify the Single-Source-of-Truth split: standalone release notes hold full
      details/snippets/migration guides; `CHANGELOG.md` holds a concise scannable overview
      with a bi-directional GitHub Release link and zero verbatim duplication.
- [x] Update `docs/release-guide.md` (Step 1 and Release Notes Creation and Conventions)
      to mirror the codified policy.
- [x] Migrate the 3 unique **Fixed** bullets currently only in `CHANGELOG.md`
      (`r3bl-build-infra v0.0.6`: shortcut reference link clobbering, space-padded
      Markdown table separator rows, and `--include-lib-rs` removal) into
      `docs/release-notes/r3bl-build-infra/v0_0_6.md`, and migrated `r3bl_tui v0.8.0`'s
      unique bug fixes, `copypasta`/`emacs` change, and `[Stanford CS 242]` citation into
      `docs/release-notes/r3bl_tui/v0_8_0.md` after auditing `v0_8_0.md`, `v0_0_27.md`,
      and `v1_2_0.md`.
- [x] **Mandatory manual review:**
    - [x] `.agents/skills/release-crate/SKILL.md`
    - [x] `docs/release-guide.md`
    - [x] `docs/release-notes/r3bl-build-infra/v0_0_6.md`
    - [x] `docs/release-notes/r3bl_tui/v0_8_0.md`

## Phase 2: Trim All 23 `CHANGELOG.md` Entries & Add Bi-Directional Links

- [x] Trim all **5 v0.8.0-wave entries** in `CHANGELOG.md`
      (`r3bl_analytics_schema v0.0.4`, `r3bl_tui v0.8.0`, `r3bl-cmdr v0.0.27`,
      `r3bl-build-infra v0.0.6`, `r3bl-rust-analyzer-mcp-server v1.2.0`) to concise,
      scannable nested-bullet overviews pointing to their existing
      `> 🔗 **Release Notes**:` callouts.
- [x] Add uniform `> 🔗 **Release Notes**: [vX.Y.Z-<crate>]` callouts and trim the
      duplicated bodies for all **18 historical entries**:
    - [x] `r3bl_tui` (`v0.7.8`, `v0.7.7`, `v0.7.6`, `v0.7.5`, `v0.7.4`, `v0.7.3`,
          `v0.7.2`)
    - [x] `r3bl-cmdr` (`v0.0.26`, `v0.0.25`, `v0.0.24`, `v0.0.23`, `v0.0.22`, `v0.0.21`,
          `v0.0.20`)
    - [x] `r3bl-build-infra` (`v0.0.5`, `v0.0.4`, `v0.0.2`, `v0.0.1` — keeping `v0.0.3`
          untouched)
- [x] Add all 18 new `[vX.Y.Z-<crate>]` GitHub Release reference definitions at the bottom
      of `CHANGELOG.md` and prune 15 reference definitions that became unused after
      trimming (verified all 15 live in their corresponding release notes, while
      preserving `[cargo-monitor-plan]`, `[To Async or Not to Async...]`, `[issue397]`,
      `[PR430]`, and all definitions still referenced by untouched entries).
- [x] Format all modified Markdown files with `prettier --write`, verify all links via
      `lychee` (confirming all 18 historical GitHub Release URLs resolve cleanly), and
      audit `git diff`.
- [x] **Mandatory manual review:**
    - [x] `CHANGELOG.md`
    - [x] `task/task_fix_changelog.md`
    - [x] `task/task_release_0_8_0_plan.md`
