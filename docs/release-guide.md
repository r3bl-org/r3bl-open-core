# Release Guide

Canonical guide for releasing workspace crates in `r3bl-open-core`, aligned with the
`/release` skill
([`.agents/skills/release-crate/SKILL.md`](../.agents/skills/release-crate/SKILL.md)).

## Crate Release Order and Toolchain Matrix

Publish crates in dependency DAG order so downstream crates resolve newly published
versions on crates.io (`cargo search <crate>`):

| Order | Directory                  | Crate Name                      | Toolchain   | `cargo readme` | Local Install |
| :---- | :------------------------- | :------------------------------ | :---------- | :------------- | :------------ |
| 1     | `analytics_schema`         | `r3bl_analytics_schema`         | **Nightly** | Yes            | No            |
| 2     | `tui`                      | `r3bl_tui`                      | **Nightly** | Yes            | No            |
| 3     | `cmdr`                     | `r3bl-cmdr`                     | **Nightly** | Yes            | Yes           |
| 4     | `build-infra`              | `r3bl-build-infra`              | **Nightly** | Yes            | Yes           |
| 5     | `rust-analyzer-mcp-server` | `r3bl-rust-analyzer-mcp-server` | **Nightly** | Yes            | Yes           |

## Full Workflow

Execute all commands from the workspace root on a clean `main` branch. Before committing
any crate, inspect upgradable external dependencies
(`cargo upgrade --dry-run --incompatible --verbose`, from `cargo-edit`), bump the crate's
version and dependencies in `<crate>/Cargo.toml` to the latest versions (including
breaking major releases, adapting code as needed), refresh `Cargo.lock` (`cargo update`,
honoring Cargo's `min-publish-age` cooldown), update and format `CHANGELOG.md`
(`prettier --write CHANGELOG.md`), reconcile `docs/release-notes/<crate>/vX_Y_Z.md`, and
complete a `git diff` audit and manual review before running `git commit`, `git tag`, and
clean-tree `cargo publish` (without `--no-verify` or `--allow-dirty`).

### 1. `analytics_schema` (`r3bl_analytics_schema`)

No internal workspace dependencies. Current baseline tag: `v0.0.4-analytics_schema`.

```bash
cargo update --workspace
./check.fish --fmt
(cd analytics_schema && cargo readme > README.md)
./check.fish --clippy
./check.fish --quick-doc
./check.fish --test
cargo test --doc -q
cargo package --list --allow-dirty --manifest-path analytics_schema/Cargo.toml
(cd analytics_schema && cargo publish --dry-run --allow-dirty)
git add analytics_schema/ Cargo.lock CHANGELOG.md docs/release-notes/r3bl_analytics_schema/v0_0_4.md docs/release-guide.md
git commit -m "v0.0.4-analytics_schema"
git tag -a v0.0.4-analytics_schema -m "v0.0.4-analytics_schema"
(cd analytics_schema && cargo publish)
cargo search r3bl_analytics_schema
git push origin main && git push origin v0.0.4-analytics_schema
gh release create v0.0.4-analytics_schema --title "v0.0.4-analytics_schema" --notes-file docs/release-notes/r3bl_analytics_schema/v0_0_4.md
```

### 2. `tui` (`r3bl_tui`)

No internal workspace dependencies. Current baseline tag: `v0.7.8-tui`. Run
`./check.fish --full` and `/test-cross-platform` for major `r3bl_tui` releases.

```bash
cargo update --workspace
./check.fish --fmt
(cd tui && cargo readme > README.md)
./check.fish --full
cargo package --list --allow-dirty --manifest-path tui/Cargo.toml
(cd tui && cargo publish --dry-run --allow-dirty)
git add tui/ Cargo.lock CHANGELOG.md docs/release-notes/r3bl_tui/v0_7_8.md docs/release-guide.md
git commit -m "v0.7.8-tui"
git tag -a v0.7.8-tui -m "v0.7.8-tui"
(cd tui && cargo publish)
cargo search r3bl_tui
git push origin main && git push origin v0.7.8-tui
gh release create v0.7.8-tui --title "v0.7.8-tui" --notes-file docs/release-notes/r3bl_tui/v0_7_8.md
```

### 3. `cmdr` (`r3bl-cmdr`)

Depends on `r3bl_analytics_schema` and `r3bl_tui`. Current baseline tag: `v0.0.26-cmdr`.

```bash
cargo update --workspace
./check.fish --fmt
(cd cmdr && cargo readme > README.md)
./check.fish --clippy
./check.fish --quick-doc
./check.fish --test
cargo test --doc -q
cargo package --list --allow-dirty --manifest-path cmdr/Cargo.toml
(cd cmdr && cargo publish --dry-run --allow-dirty)
git add cmdr/ Cargo.lock CHANGELOG.md docs/release-notes/r3bl-cmdr/v0_0_26.md docs/release-guide.md
git commit -m "v0.0.26-cmdr"
git tag -a v0.0.26-cmdr -m "v0.0.26-cmdr"
(cd cmdr && cargo publish)
cargo search r3bl-cmdr
git push origin main && git push origin v0.0.26-cmdr
gh release create v0.0.26-cmdr --title "v0.0.26-cmdr" --notes-file docs/release-notes/r3bl-cmdr/v0_0_26.md
cargo install --path cmdr --force
```

### 4. `build-infra` (`r3bl-build-infra`)

Depends on `r3bl_tui` and `r3bl-cmdr`. Current baseline tag: `v0.0.5-build-infra`.

```bash
cargo update --workspace
./check.fish --fmt
(cd build-infra && cargo readme > README.md)
./check.fish --clippy
./check.fish --quick-doc
./check.fish --test
cargo test --doc -q
cargo package --list --allow-dirty --manifest-path build-infra/Cargo.toml
(cd build-infra && cargo publish --dry-run --allow-dirty)
git add build-infra/ Cargo.lock CHANGELOG.md docs/release-notes/r3bl-build-infra/v0_0_5.md docs/release-guide.md
git commit -m "v0.0.5-build-infra"
git tag -a v0.0.5-build-infra -m "v0.0.5-build-infra"
(cd build-infra && cargo publish)
cargo search r3bl-build-infra
git push origin main && git push origin v0.0.5-build-infra
gh release create v0.0.5-build-infra --title "v0.0.5-build-infra" --notes-file docs/release-notes/r3bl-build-infra/v0_0_5.md
cargo install --path build-infra --force
```

### 5. `rust-analyzer-mcp-server` (`r3bl-rust-analyzer-mcp-server`)

Depends on `r3bl_tui` and `r3bl-cmdr`. Current baseline version: `1.1.4`.

```bash
cargo update --workspace
./check.fish --fmt
(cd rust-analyzer-mcp-server && cargo readme > README.md)
./check.fish --clippy
./check.fish --quick-doc
./check.fish --test
cargo test --doc -q
cargo package --list --allow-dirty --manifest-path rust-analyzer-mcp-server/Cargo.toml
(cd rust-analyzer-mcp-server && cargo publish --dry-run --allow-dirty)
git add rust-analyzer-mcp-server/ Cargo.lock CHANGELOG.md docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md docs/release-guide.md
git commit -m "v1.2.0-rust-analyzer-mcp-server"
git tag -a v1.2.0-rust-analyzer-mcp-server -m "v1.2.0-rust-analyzer-mcp-server"
(cd rust-analyzer-mcp-server && cargo publish)
cargo search r3bl-rust-analyzer-mcp-server
git push origin main && git push origin v1.2.0-rust-analyzer-mcp-server
gh release create v1.2.0-rust-analyzer-mcp-server --title "v1.2.0-rust-analyzer-mcp-server" --notes-file docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md
cargo install --path rust-analyzer-mcp-server --force
```

## Overview of the Release Process

Apply the following sequence to each crate in DAG order from the workspace root:

### Step 1. Prepare Version, Docs, and Validation

1. Inspect upgradable external dependencies from the workspace root via
   `cargo upgrade --dry-run --incompatible --verbose` (from `cargo-edit`, installed via
   `fish run.fish install-cargo-tools`). Note that `cargo upgrade` always scans the entire
   workspace (even inside `<crate>/` or with `--manifest-path`), and `-p <PKGID>` upgrades
   that _dependency_ crate across the entire workspace rather than targeting one workspace
   member. Without `--incompatible`, `cargo upgrade` only bumps SemVer-compatible
   versions; use `--incompatible` (`latest` column) so releases adopt the latest breaking
   major versions and adapt code as needed.
2. Update the crate's `version`, any workspace consumer pins, and external dependency
   versions in `<crate>/Cargo.toml` to the latest versions (adapting code for any breaking
   API changes), then refresh `Cargo.lock` with `cargo update -p <dep1> ...` (or
   `cargo update`) and `cargo update --workspace`. Because `cargo upgrade` ignores Cargo's
   `min-publish-age` cooldown, `cargo update` is what enforces it — if a newly published
   crate is rejected for being inside the cooldown window, dial that version back to
   Cargo's suggested version in `<crate>/Cargo.toml` and re-run `cargo update`.
3. Update `CHANGELOG.md` with a **concise, scannable overview** (1–2 sentences or 2–5
   terse 1-line highlights) and a bi-directional GitHub Release link
   (`> 🔗 **Release Notes**: [vX.Y.Z-<crate>]`), then run `prettier --write CHANGELOG.md`.
   Do not duplicate full release-note prose, sub-bullets, code snippets, or exact
   dependency tables inside `CHANGELOG.md`.
4. Create or reconcile `docs/release-notes/<crate>/vX_Y_Z.md` as the **Single Source of
   Truth** for full details (discoverability intro, Breaking Changes / Migration Guide,
   snippets, exact dependency bumps, fixes, and benchmarks).
5. Update the crate section in `docs/release-guide.md`.
6. Run `./check.fish --fmt` and regenerate `README.md` via
   `(cd <crate> && cargo readme > README.md)`.
7. Run validation checks (`./check.fish --full`, or separate `--clippy`, `--quick-doc`,
   `--test`, and `cargo test --doc -q` invocations; use `./check.fish --full` +
   `/test-cross-platform` for major `r3bl_tui` releases).
8. Inspect tarball contents (`cargo package --list --allow-dirty`) and verify unpacked
   tarball compilation (`cargo publish --dry-run --allow-dirty` without `--no-verify`).

### Step 2. Review, Commit, Tag, and Publish

1. Run `git diff` across all modified files and complete Mandatory Manual Review.
2. Obtain explicit confirmation before committing, tagging, or publishing.
3. Explicitly stage only the crate's release files (never `git add -A`), commit with
   `git commit -m "vX.Y.Z-<crate>"` (omit `-S`), and tag with
   `git tag -a vX.Y.Z-<crate> -m "vX.Y.Z-<crate>"`.
4. Confirm `git status` is clean, then run `(cd <crate> && cargo publish)` without
   `--no-verify` or `--allow-dirty`.
5. Wait until `cargo search <crate>` shows the new version before releasing downstream
   crates.

### Step 3. Push and Create a GitHub Release

1. Push `main` and the exact tag (never `git push --tags`):
   `git push origin main && git push origin vX.Y.Z-<crate>`.
2. Create the GitHub Release using `--notes-file`:
   `gh release create vX.Y.Z-<crate> --title "vX.Y.Z-<crate>" --notes-file docs/release-notes/<crate>/vX_Y_Z.md`.
3. For binary crates (`cmdr`, `build-infra`, `rust-analyzer-mcp-server`), reinstall
   locally via `cargo install --path <crate> --force`.

### Release Notes Creation and Conventions

- **Single Source of Truth (No Duplication with `CHANGELOG.md`):** Standalone release
  notes (`docs/release-notes/<crate>/vX_Y_Z.md`, published as GitHub Releases) hold all
  detailed release content (intro, full Breaking Changes & Migration Guide, snippets,
  exact dependency bumps, fixes, and benchmarks). `CHANGELOG.md` serves as a scannable
  index for GitHub browsers with a brief overview and a `> 🔗 **Release Notes**:` link to
  each GitHub Release
  (`https://github.com/r3bl-org/r3bl-open-core/releases/tag/vX.Y.Z-<crate>`).
- **Filename convention (`vX_Y_Z.md`):** Use underscores in the Markdown filename under
  `docs/release-notes/<crate>/vX_Y_Z.md` so VS Code tab titles render cleanly, while
  keeping SemVer dots in git tags and GitHub Release titles (`vX.Y.Z-<crate>`).
- **Discoverability intro & install command:** Use the standardized intro block from
  `.agents/skills/release-crate/SKILL.md`. All 5 workspace crates target Rust nightly —
  document the nightly requirement explicitly (`cargo +nightly install <crate> --force`
  for binary crates; nightly toolchain note for library crates).
- **Key elements:**

| Element              | Description                                                                               |
| :------------------- | :---------------------------------------------------------------------------------------- |
| Crate description    | Standardized discoverability intro from `SKILL.md`                                        |
| Install instructions | `cargo +nightly install <crate> --force` (nightly binary crates) or `cargo add`           |
| Breaking changes     | Explicit migration guide with before/after snippets for breaking releases                 |
| Highlights           | Motivation, new features, bug fixes, and benchmark/article links                          |
| Full Changelog       | Link back to `https://github.com/r3bl-org/r3bl-open-core/blob/main/CHANGELOG.md#<anchor>` |

- **Canonical examples:**
    - `r3bl_tui`:
      [v0.7.7-tui](https://github.com/r3bl-org/r3bl-open-core/releases/tag/v0.7.7-tui)
    - `r3bl-cmdr`:
      [v0.0.25-cmdr](https://github.com/r3bl-org/r3bl-open-core/releases/tag/v0.0.25-cmdr)
    - `r3bl-build-infra`:
      [v0.0.1-build-infra](https://github.com/r3bl-org/r3bl-open-core/releases/tag/v0.0.1-build-infra)

### URL Pinning in `CHANGELOG.md` and Release Notes

When writing `CHANGELOG.md` entries or standalone release notes
(`docs/release-notes/<crate>/vX_Y_Z.md`), always pin repository file and asset URLs
(`blob/`, `tree/`, `raw.githubusercontent.com/`) to a release tag (`vX.Y.Z-<crate>`) or
commit SHA instead of `main`. URLs pointing to `main` rot when files or directories are
moved, renamed, or deleted later, whereas pinned URLs stay valid forever. Only the
bi-directional `CHANGELOG.md` anchor link inside a standalone release note stays on
`main`.

- **Tag-pinned (preferred):**
  `https://github.com/r3bl-org/r3bl-open-core/blob/v0.7.7-tui/tui/README.md`
- **SHA-pinned (when no tag applies):**
  `https://github.com/r3bl-org/r3bl-open-core/blob/abc1234/path/to/file`
- **Only exception (`CHANGELOG.md` anchor in release notes):**
  `https://github.com/r3bl-org/r3bl-open-core/blob/main/CHANGELOG.md#v080-2026-12-22`
- **Avoid:** `https://github.com/r3bl-org/r3bl-open-core/blob/main/path/to/file`

## Community Sharing and Social Channels

> [!NOTE] _This Week in Rust_ (TWiR) no longer accepts crate/library release submissions.
> Share announcements directly across developer communities: **Reddit (`r/rust`)**, **Rust
> Users Forum**, **Hacker News**, and **LinkedIn**.

Use the standalone release notes in `docs/release-notes/<crate>/vX_Y_Z.md` as the source
for curated, high-signal community summaries.

### 1. Reddit (`r/rust`, `r/madeinrust`, `r/commandline`)

- **`r/rust` (Primary Announcement)**:
    - **Rule 2 (Descriptive Titles)**: Avoid generic prefix tags like `[Release]`. Write
      an informative title describing what the crate does.
    - **Rule 6 (Self-Promotion Limit)**: At most 1 self-promotion post per week.
    - **Flair**: Tag post with `Project` flair.
    - **Body Content**: Use a curated high-signal executive summary (under 40,000 chars)
      linking to the full GitHub release notes and migration guide.
- **`r/madeinrust` (Showcase)**: Share visual demos, screenshots, and instructions to run
  interactive examples (`cargo run -p r3bl_tui --example <name>`).
- **`r/commandline` (Optional CLI Showcase)**: Showcase terminal utilities (`edi`, `giti`,
  `env-source`).

### 2. Rust Users Forum (`users.rust-lang.org`)

- Post in the **Announcements** category with a curated summary, benchmark highlights, and
  link to GitHub release notes.

### 3. Hacker News (`Show HN`)

- **Title format**: `Show HN: <crate_name> vX.Y.Z - <Concise Value Proposition>`
- **URL**: Link to the GitHub Release page
  (`https://github.com/r3bl-org/r3bl-open-core/releases/tag/vX.Y.Z-<crate>`) or
  architectural deep-dive article on `developerlife.com`.

### 4. LinkedIn and Social Media

- Share high-signal highlights (empirical benchmarks, type-safety foundations, real-code
  testing ethos, `developerlife.com` articles, and YouTube walkthroughs).

## Deprecated Workflow for Archived Crates

Historical release procedures for archived crates (`tuify`, `terminal_async`,
`ansi_color`, `core`, `macro`, `test_fixtures`, `simple_logger`, `redux`, `utils`) are
preserved in the
[r3bl-open-core-archive](https://github.com/r3bl-org/r3bl-open-core-archive) repository.
