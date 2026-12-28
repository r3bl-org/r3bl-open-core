---
name: release-crate
description:
    Publish a crate release to crates.io with changelog, standalone release notes, git
    tag, and GitHub release. Use when releasing a new version of any workspace crate.
---

# Crate Release

## When to Use

- When the user says "release", "publish", or invokes `/release <crate>`
- The argument is the crate directory name: `analytics_schema`, `tui`, `cmdr`,
  `build-infra`, `rust-analyzer-mcp-server`
    - The crate name begins with `r3bl-` for binary crates and `r3bl_` for library crates,
      applied to the crate directory name (e.g., `r3bl_tui` in `tui/`, `r3bl-cmdr` in
      `cmdr/`, and `r3bl-rust-analyzer-mcp-server` in `rust-analyzer-mcp-server/`).
    - Always check `<crate>/Cargo.toml` to verify the exact crate name and current version
      before executing the release workflow.

## Prerequisites

Before starting a release, verify:

- All code changes are complete and tested
- Local branch is `main` and working tree is clean (`git status`)
- You know the new version number (ask the user if not specified)

---

## Standardized Discoverability Intro Blocks

Every standalone release note begins with a standardized introductory block for
discoverability across community channels (Hacker News, Reddit `r/rust`, Rust Users Forum,
LinkedIn, and GitHub Releases). All 5 workspace crates target **Rust nightly**
(`r3bl_analytics_schema`, `r3bl_tui`, `r3bl-cmdr`, `r3bl-build-infra`, and
`r3bl-rust-analyzer-mcp-server`).

### `r3bl_analytics_schema` (Leaf Schema Library — Nightly Rust Required)

````markdown
**r3bl_analytics_schema** provides the shared, privacy-first analytics schema definitions
used by `r3bl-cmdr` and the R3BL backend.

> ⚠️ **Nightly Rust Required**: All `r3bl-open-core` workspace crates target Rust nightly
> (e.g. `rust-toolchain.toml` or `cargo +nightly`).

Add to your project with:

```bash
cargo add r3bl_analytics_schema
```
````

### `r3bl_tui` (Core Library — Nightly Rust Required)

````markdown
**r3bl_tui** is a fully async, immediate-mode TUI framework for Rust inspired by React,
Elm, and web technologies. It features flexbox layouts, CSS-like styling, reactive state
architecture, a custom Markdown renderer with syntax highlighting, gradient colors,
emoji/grapheme clustering, modal dialogs, mouse support, async non-blocking readline, and
diff-based rendering optimized for SSH. Built with zero-copy gap buffers, SIMD-friendly
offscreen buffers (`Flat2DArray`), zero-allocation ANSI string generation, and VT-100 PTY
multiplexing primitives.

> ⚠️ **Nightly Rust Required**: `r3bl_tui` requires Rust nightly (e.g.
> `rust-toolchain.toml` or `cargo +nightly`).

Add to `Cargo.toml`:

```toml
[dependencies]
r3bl_tui = "<version>"
```
````

### `r3bl-cmdr` (CLI & Productivity Apps — Nightly Rust Required)

````markdown
**r3bl-cmdr** is a suite of fast, fully async TUI & CLI developer productivity tools built
on `r3bl_tui`:

- 😺 **`giti`**: Interactive Git CLI with visual branch selection and streamlined commit
  workflows.
- 🦜 **`edi`**: Terminal Markdown editor featuring syntax highlighting, gradient colors,
  emoji support, SSH-optimized diff-rendering, and a high-performance zero-copy gap
  buffer.
- 📜 **`env-source`**: Blazing fast cross-platform environment loader (100x faster Rust
  replacement for Fish `bass` on Unix and `.bat` loader for PowerShell on Windows).

Install with (requires Rust nightly):

```bash
cargo +nightly install r3bl-cmdr --force
```
````

### `r3bl-build-infra` (Tooling & Formatting — Nightly Rust Required)

````markdown
**r3bl-build-infra** provides developer tools and utilities for Rust projects and
documentation automation:

- 📐 **`cargo-rustdoc-fmt`**: Lossless CST-based CLI tool that formats Markdown tables,
  converts inline links into sorted reference-style links, auto-links known technical
  terms, and normalizes code fence language tags in rustdoc comments (`///` and `//!`).

Install with (requires Rust nightly):

```bash
cargo +nightly install r3bl-build-infra --force
```
````

### `r3bl-rust-analyzer-mcp-server` (AI Coding Agent MCP Server — Nightly Rust Required)

````markdown
**r3bl-rust-analyzer-mcp-server** is a high-performance Model Context Protocol (MCP)
server for `rust-analyzer`. Built with pure Rust standard library threads (no async
runtime overhead) to provide fast AST code navigation, type hover, definition lookup, code
actions, and compiler diagnostics directly to AI coding agents (`agy-cli`, Antigravity
IDE, Claude Code, Cursor, etc.).

Install with (requires Rust nightly):

```bash
cargo +nightly install r3bl-rust-analyzer-mcp-server --force
```
````

---

## Release Workflow

Follow these steps in exact sequential order. Reference `docs/release-guide.md` for
canonical examples.

### Step 1. Determine Crate and Version

- Identify the crate directory from the argument: `analytics_schema`, `tui`, `cmdr`,
  `build-infra`, `rust-analyzer-mcp-server`.
- Read `<crate>/Cargo.toml` to verify the exact crate name and current version.
- Determine the new version (ask the user if not specified).
- Identify whether the crate is a **binary crate** (`cmdr`, `build-infra`,
  `rust-analyzer-mcp-server`) or **library crate** (`analytics_schema`, `tui`).

### Step 2. Bump Version and Dependencies in `<crate>/Cargo.toml`

- Update the `version` field to the new version.
- Update any dependent workspace crates' `Cargo.toml` version pins if releasing in a wave
  (e.g., `r3bl_tui = { path = "../tui", version = "X.Y.Z" }`).
- Upgrade external dependencies in `<crate>/Cargo.toml` to the **latest versions
  (including breaking major releases)** and refresh `Cargo.lock`:
    - Run `cargo upgrade --dry-run --incompatible --verbose` (from `cargo-edit`, installed
      via `fish run.fish install-cargo-tools`) from the workspace root to inspect each
      crate's `old req | compatible | latest` table without modifying other workspace
      members. _(Note: `cargo upgrade` always scans the entire workspace — even when run
      inside `<crate>/` or with `--manifest-path` — and `-p <PKGID>` upgrades that
      **dependency** crate across the entire workspace, not a single workspace member.
      Without `--incompatible`, `cargo upgrade` only bumps SemVer-compatible versions; we
      want `--incompatible` / `latest` so releases ship on the newest dependency versions
      and adapt our code to any breaking API changes.)_
    - Update `<crate>/Cargo.toml` to the latest versions from the `latest` column (or run
      `cargo upgrade --incompatible --verbose` when intentionally upgrading the entire
      workspace at once), and adapt code to any breaking dependency changes.
    - Refresh `Cargo.lock` with `cargo update -p <dep1> -p <dep2> ...` (or `cargo update`
      for the entire lockfile) plus `cargo update --workspace`. Because `cargo upgrade`
      queries the raw crates.io index and ignores Cargo's `min-publish-age` cooldown,
      `cargo update` is what enforces it — if a brand-new release is rejected for being
      inside the cooldown window, dial that requirement back in `<crate>/Cargo.toml` to
      Cargo's suggested version and re-run `cargo update`.

### Step 3. Update `CHANGELOG.md` (Concise Overview + GitHub Release Link)

**Single-Source-of-Truth Policy:** `docs/release-notes/<crate>/vX_Y_Z.md` (published as
the GitHub Release) is the **canonical detailed record**. `CHANGELOG.md` is a **scannable
executive index** for people browsing on GitHub — never copy-paste full release-note
prose, sub-bullets, code snippets, or GIFs into `CHANGELOG.md`.

- Add the new version entry under the crate's section in `CHANGELOG.md` (before existing
  entries).
- Add the bi-directional link callout immediately below the version header pointing to the
  GitHub Release page
  (`https://github.com/r3bl-org/r3bl-open-core/releases/tag/vX.Y.Z-<crate>`), using a
  reference-style link defined at the bottom of `CHANGELOG.md`:

```markdown
### vX.Y.Z (YYYY-MM-DD)

> 🔗 **Release Notes**: [vX.Y.Z-<crate>]
```

_(Use `> 🔗 **Release Notes & Migration Guide**: [vX.Y.Z-<crate>]` for major breaking
releases that include a migration guide.)_

- Keep the entry body brief and scannable: a 1–2 sentence overview or 2–5 terse 1-line
  highlights across `Breaking Changes`, `Added`, `Changed`, and `Fixed`. Put all full
  explanations, migration snippets, exact dependency tables, and benchmarks in Step 4's
  standalone release notes file instead.
- Pin any repo file/asset links inside `CHANGELOG.md` to a release tag (`vX.Y.Z-<crate>`)
  or commit SHA rather than `main`.
- Format `CHANGELOG.md`:

```bash
prettier --write CHANGELOG.md
```

### Step 4. Create Standalone Release Notes in `docs/release-notes/<crate>/vX_Y_Z.md`

This file is the **Single Source of Truth** for the release's full details (published
verbatim as the GitHub Release via `--notes-file`).

- Use **underscores** in the Markdown filename (`vX_Y_Z.md`) so VS Code tab titles render
  cleanly, while keeping SemVer dots in git tags and GitHub Release titles
  (`vX.Y.Z-<crate>`).
- Ensure directory exists: `mkdir -p docs/release-notes/<crate>`.
- Create `docs/release-notes/<crate>/vX_Y_Z.md` containing:
    1. Standardized Discoverability Intro block (from above, with nightly notice where
       applicable).
    2. Full motivation, highlights, dependency bumps, and Breaking Changes / Migration
       Guide (with before/after code or wire-shape snippets for breaking releases).
    3. Performance & benchmark highlights (with deep-dive links if applicable).
    4. **Tag-Pinned Repo Links**: Always pin repository file/asset URLs (`blob/`, `tree/`,
       `raw.githubusercontent.com/`) to this crate's release tag (`vX.Y.Z-<crate>`) rather
       than `main` so historical release notes never rot when files move or are deleted.
    5. Bi-directional link back to `CHANGELOG.md` (only the `CHANGELOG.md` anchor link
       stays on `main`):

```markdown
## 📄 Full Changelog

- [<crate> vX.Y.Z Changelog Entry]

<!-- Ref Def Links -->

[<crate> vX.Y.Z Changelog Entry]:
    https://github.com/r3bl-org/r3bl-open-core/blob/main/CHANGELOG.md#vxyz-yyyy-mm-dd
```

### Step 5. Update `docs/release-guide.md`

- Update the crate's version, commit message, tag, and release notes path in
  `docs/release-guide.md`.

### Step 6. Format & Generate `README.md` (Before Validation)

Run workspace lockfile refresh and formatting, then regenerate `README.md` **before**
running validation checks so link checkers and doc checks verify the final `README.md`:

```bash
cargo update --workspace
./check.fish --fmt
```

Regenerate `README.md` from `src/lib.rs`:

```bash
cd <crate> && cargo readme > README.md && cd ..
```

### Step 7. Validate Build, Clippy, Docs, Tests & Package Tarball

Run validation checks as separate invocations (`check.fish` only parses `$argv[1]`), plus
doctests (`--test` skips doctests, while `--full` includes them):

```bash
./check.fish --clippy
./check.fish --quick-doc
./check.fish --test
cargo test --doc -q
```

For major `r3bl_tui` releases, run `./check.fish --full` and `/test-cross-platform`.

Verify the packaged tarball file list and compile-verify the unpacked `.crate` tarball
**without** `--no-verify`:

```bash
cargo package --list --allow-dirty --manifest-path <crate>/Cargo.toml
cd <crate> && cargo publish --dry-run --allow-dirty && cd ..
```

### Step 8. Audit `git diff`, Mandatory Manual Review & Publish Approval (Before Commit/Tag/Publish)

**CRITICAL:** Complete the `git diff` audit, Mandatory Manual Review of all modified
files, and explicit user permission **before** committing, tagging, or running
irreversible `cargo publish`.

Present:

- The crate name, version, and tag (`vX.Y.Z-<crate>`)
- Summary of changes and verified `cargo package --list` / dry-run status
- Full list of modified files for manual review
- Ask: "Ready to commit, tag, and publish `<crate> <version>` to crates.io?"

### Step 9. Git Commit and Tag

Stage only the modified files for this crate release explicitly (never `git add -A`),
commit without `-S`, and create an annotated tag:

```bash
git add <modified-crate-files>
git commit -m "vX.Y.Z-<crate>"
git tag -a vX.Y.Z-<crate> -m "vX.Y.Z-<crate>"
```

Verify `git status` is completely clean before publishing.

### Step 10. Publish to crates.io (Clean Tree, Verified)

Run `cargo publish` on the clean tree **without** `--no-verify` or `--allow-dirty`:

```bash
cd <crate> && cargo publish && cd ..
```

### Step 11. Verify Crates.io Registry Index (For Multi-Crate Releases)

If downstream workspace crates depend on this newly published version, wait until
`cargo search <crate>` reports the new version before publishing dependent crates.

### Step 12. Push to Remote

Push `main` and the specific annotated tag (never `git push --tags`):

```bash
git push origin main && git push origin vX.Y.Z-<crate>
```

### Step 13. Create GitHub Release via `--notes-file`

```bash
gh release create vX.Y.Z-<crate> --title "vX.Y.Z-<crate>" --notes-file docs/release-notes/<crate>/vX_Y_Z.md
```

### Step 14. Install Binary Locally (Binary Crates Only)

For binary crates (`cmdr`, `build-infra`, `rust-analyzer-mcp-server`):

```bash
cargo install --path <crate> --force
```

---

## Checklist Summary

1. [ ] Version and external dependencies bumped to latest (including breaking major
       releases via `cargo upgrade --dry-run --incompatible --verbose`) in
       `<crate>/Cargo.toml`, code adapted if needed, workspace consumer pins updated, and
       `Cargo.lock` refreshed via `cargo update` honoring `min-publish-age`
2. [ ] `CHANGELOG.md` updated with a concise, scannable overview + GitHub Release link (no
       verbatim duplication of release notes) and formatted via
       `prettier --write CHANGELOG.md`
3. [ ] `docs/release-notes/<crate>/vX_Y_Z.md` created as the canonical release record with
       intro, full highlights/migration/dep bumps, tag-pinned repo links, and
       `CHANGELOG.md` anchor link
4. [ ] `docs/release-guide.md` updated
5. [ ] `cargo update --workspace`, `./check.fish --fmt`, and `cargo readme > README.md`
       completed
6. [ ] Clippy, docs, tests, doctests, `cargo package --list --allow-dirty`, and
       `cargo publish --dry-run --allow-dirty` (without `--no-verify`) pass cleanly
7. [ ] `git diff` audited, Mandatory Manual Review completed, and **explicit user
       permission obtained** before commit, tag, and publish
8. [ ] Explicitly staged, committed (`vX.Y.Z-<crate>`, no `-S`), and tagged on clean tree
9. [ ] Published to crates.io (`cargo publish` on clean tree, no `--no-verify` or
       `--allow-dirty`)
10. [ ] Crates.io propagation verified (`cargo search <crate>`) for upstream crates
11. [ ] Pushed `origin main` and `origin vX.Y.Z-<crate>`
12. [ ] GitHub Release created via `--notes-file docs/release-notes/<crate>/vX_Y_Z.md`
13. [ ] Binary installed locally via `cargo install --path <crate> --force` (binary
        crates)

## Related Commands

- `/release` - Explicitly invokes this skill
