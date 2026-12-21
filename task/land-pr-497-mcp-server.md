Task: Land PR #497 (Pluggable Rust LSP in MCP Server) & Release `r3bl-rust-analyzer-mcp-server` `1.3.0`

# Overview

Integrate [PR #497](https://github.com/r3bl-org/r3bl-open-core/pull/497) by `alex09x`
(Alexander Panasenko), implementing Option 2 from
[Issue #486](https://github.com/r3bl-org/r3bl-open-core/issues/486): allow an MCP host to
launch `rust-analyzer-mcp-server` against an alternative Rust LSP server (such as `ridx`
or `lspmux`) via startup CLI flags (`--lsp-server`, `--lsp-arg`) instead of hardcoding
`rust-analyzer`, and then release `r3bl-rust-analyzer-mcp-server` **`1.3.0`**
(`v1.3.0-rust-analyzer-mcp-server`) using
`docs/release-notes/r3bl-rust-analyzer-mcp-server/v1.3.0.md`.

Without these flags, the bridge preserves existing `rust-analyzer` discovery and behavior.
The PR also fixes protocol assumptions that previously only worked with `rust-analyzer`:
server-capability-driven readiness gating, pull diagnostic identifiers and workspace
diagnostic fallback, and versioned `didChange`/`didSave`/`didClose` syncing when opened
files change on disk.

## Execution Model

- **`/home/nazmul/repos/roc` (`main` branch):** Execute all phases on `main` (or a clean
  feature branch fast-forwarded into `main`) after the v0.8.0 5-crate wave
  (`v1.2.0-rust-analyzer-mcp-server` in `task/task_release_0_8_0_plan.md`) completes.

## Integration Strategy

PR #497 is cleanly based on `33c8cfa6`, whereas `e73cdee5` (already merged to `main` and
shipped in `1.2.0`) refactored 10 of the 11 files PR #497 touches (`LoggingCLIArgs`,
`AnalyticsCLIArgs`, `ExitCode`, `try_*` method names, and private `RustAnalyzerMCPServer`
fields). Port and integrate PR #497 once on top of post-`1.2.0` `main` directly against
the `design-cli-args` and `try_*` architecture as dedicated commit(s) crediting `alex09x`,
then ship **`1.3.0`** as a clean additive feature release.

# Decisions and Invariants

- **Keep existing names unchanged:** Retain crate name `r3bl-rust-analyzer-mcp-server`,
  binary name `rust-analyzer-mcp-server`, and all 10 `rust_analyzer_*` MCP tool names so
  crates.io history, self-upgrade paths, and existing user `mcp_config.json` files do not
  break. Update README and crate descriptions to document support for `rust-analyzer` and
  compatible Rust LSP servers.
- **Follow `design-cli-args` standards:**
    - Define a flattened `clap::Args` adapter named `LspCLIArgs` (not `LspCommand`) with
      private fields, long-only flags (`--lsp-server`, repeatable `--lsp-arg` with
      `requires` and `allow_hyphen_values = true`), and
      `#[command(about = None, long_about = None)]` so its struct rustdoc does not clobber
      `CLIArg`'s `--help` header.
    - Convert `LspCLIArgs` at the CLI boundary via `From` / `impl Into<...>` into a
      `clap`-free domain config enum (default `rust-analyzer` discovery vs. custom
      executable + arguments), making the illegal state "args without a custom server"
      unrepresentable in Rust code.
    - Guard the CLI schema with `verify_cli_schema()` (`assert_no_custom_short_flags`) and
      an `augment_args` test asserting `about` and `long_about` stay `None`.
- **Host-only startup boundary:** Store the resolved LSP server config privately on
  `RustAnalyzerMCPServer` (passed in at construction via `new` / `try_start`) and clone it
  into each `RustAnalyzerClient` created on startup or `rust_analyzer_set_workspace`. MCP
  tool calls must never be able to modify the executable or its arguments.
- **Codebase conventions:** Use top-of-file imports (no inline `crate::` prefixes),
  preserve `LoggingCLIArgs` / `AnalyticsCLIArgs` / `ExitCode` startup flow, and follow
  `try_*` fallible method naming established on `binaries`.

# Implementation plan

## Phase 1: Prepare Base on `main`

Prepare a clean base on `main` post-`v1.2.0-rust-analyzer-mcp-server` before integrating
PR #497. _(The `binaries` checkpoint is already merged on `main` at `e73cdee5`.)_

- [ ] Confirm `main` in `/home/nazmul/repos/roc` is clean and includes
      `v1.2.0-rust-analyzer-mcp-server` from `task/task_release_0_8_0_plan.md`.
- [ ] Fetch PR #497 (`git fetch origin pull/497/head`) for exact reference.
- [ ] **Mandatory manual review:** Verify branch state and PR #497 diff before starting
      integration.
    - [ ] Confirm clean `git status` and `git log` on `main`

## Phase 2: CLI Adapter and Domain Config

Add `--lsp-server` / `--lsp-arg` following `design-cli-args` and thread the domain config
through server and client lifecycles.

- [ ] Add `LspCLIArgs` (`#[derive(clap::Args)]`,
      `#[command(about = None, long_about = None)]`, private fields, long-only
      `--lsp-server` and repeatable `--lsp-arg` with `requires` and
      `allow_hyphen_values = true`) and flatten it into `CLIArg`.
- [ ] Define a `clap`-free domain config enum (`DefaultRustAnalyzer` vs. custom program +
      args) with `From<LspCLIArgs>` conversion so args-without-server is unrepresentable.
- [ ] Add unit tests covering `LspCLIArgs` parsing, `From` conversion branches,
      `verify_cli_schema()`, and `augment_args` help-hygiene (`about`/`long_about` remain
      `None`).
- [ ] Pass the domain config from `main.rs` into `RustAnalyzerMCPServer` (`new` /
      `try_start`), store it privately on the server, forward it to each
      `RustAnalyzerClient` (including after `rust_analyzer_set_workspace`), resolve custom
      executables via `which::which` while falling back to existing `rust-analyzer`
      discovery when omitted, and forward custom args when spawning the child process.
- [ ] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [ ] `rust-analyzer-mcp-server/src/cli_arg.rs`
    - [ ] `rust-analyzer-mcp-server/src/main.rs`
    - [ ] `rust-analyzer-mcp-server/src/lib.rs`
    - [ ] `rust-analyzer-mcp-server/src/mcp/server.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/client.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/subprocess.rs`

## Phase 3: Server-Agnostic LSP Protocol Support

Remove `rust-analyzer`-only handshake, readiness, and diagnostic assumptions so standard
Rust LSP servers work cleanly.

- [ ] Inspect `initialize` response: require a capabilities object, read
      `capabilities.diagnosticProvider` (`workspaceDiagnostics`, `identifier`) and
      `capabilities.textDocumentSync.save` (`includeText`), and stop sending unconditional
      startup `rust-analyzer/reloadWorkspace`.
- [ ] Gate `experimental/serverStatus` readiness waiting on known servers (`rust-analyzer`
      and `ridx` via `serverInfo.name`), marking other servers ready after `initialize` so
      queries do not stall on the 5s readiness timeout.
- [ ] Update pull diagnostics (`textDocument/diagnostic` and `workspace/diagnostic`) to
      use the server's advertised `identifier` (omitting it when absent), use LSP 3.17
      `previousResultIds: []` for workspace pulls, and short-circuit to the existing
      cached/per-file fallback when `workspaceDiagnostics` is unsupported.
- [ ] Generalize user-facing spawn/timeout/indexing messages in `error.rs`,
      `subprocess.rs`, and `mcp/tools.rs` without altering any MCP tool names.
- [ ] Port/adapt unit tests for server capability configuration and unsupported workspace
      diagnostics fallback.
- [ ] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [ ] `rust-analyzer-mcp-server/src/constants.rs`
    - [ ] `rust-analyzer-mcp-server/src/error.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/client.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/diagnostics.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/subprocess.rs`
    - [ ] `rust-analyzer-mcp-server/src/mcp/tools.rs`

## Phase 4: Versioned Document Sync

Keep opened documents synchronized with disk edits across queries and workspace
diagnostics.

- [ ] Add `DID_CHANGE` and `DID_CLOSE` method constants and replace the open-document URI
      list with a map tracking document version and content fingerprint per URI.
- [ ] Update document opening to emit versioned `textDocument/didChange` on content
      changes, invalidate stale cached diagnostics for that URI, and emit
      `textDocument/didSave` (including text only if requested by server capabilities).
- [ ] Add open-document refresh before `workspace/diagnostic` queries, sending
      `textDocument/didClose` and clearing cached diagnostics if an opened file was
      deleted on disk, and applying the existing diagnostic settle delay when edits are
      detected.
- [ ] Port/adapt unit tests covering `didOpen`, deduplicated unchanged reads, versioned
      `didChange`, cache invalidation, and `didClose` on deletion.
- [ ] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and ensure no regressions.
    - [ ] `rust-analyzer-mcp-server/src/constants.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/client.rs`
    - [ ] `rust-analyzer-mcp-server/src/lsp/queries.rs`
    - [ ] `rust-analyzer-mcp-server/src/mcp/server.rs`
    - [ ] `rust-analyzer-mcp-server/src/mcp/tools.rs`

## Phase 5: Docs, Verification, and Commit

Document the new flags, verify quality and cross-platform behavior, and commit cleanly on
`main`.

- [ ] Update hand-crafted `rust-analyzer-mcp-server/README.md` with `--lsp-server` /
      `--lsp-arg` usage examples (`ridx`, `lspmux`, default `rust-analyzer`), default
      behavior, and readiness/tool compatibility notes, and update `description` in
      `rust-analyzer-mcp-server/Cargo.toml` to reflect pluggable Rust LSP servers. Do NOT
      run `cargo readme` (`README.md` is hand-crafted).
- [ ] Run `cargo test -p r3bl-rust-analyzer-mcp-server --all-targets`,
      `cargo test -p r3bl-rust-analyzer-mcp-server --doc`, clippy, rustdoc checks,
      `cargo fmt --all`, and reinstall the local binary via
      `cargo install --path rust-analyzer-mcp-server --force`.
- [ ] Run `/test-cross-platform` (Linux, macOS, Windows) to verify the MCP server across
      all three platforms, making any platform adjustments needed.
- [ ] Commit PR #497 changes on `main` as dedicated commit(s) crediting `alex09x` and
      closing `#497` / `#486`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation and confirm cross-platform tests pass.
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `rust-analyzer-mcp-server/README.md`
    - [ ] `rust-analyzer-mcp-server/tests/mcp_conformance.rs`

## Phase 6: Release `r3bl-rust-analyzer-mcp-server` `1.3.0`

Execute in `/home/nazmul/repos/roc` (`main`) using `/release-crate` after Phase 5 is
committed to `main` (`r3bl_tui 0.8.0`, `r3bl-cmdr 0.0.27`, and
`r3bl-rust-analyzer-mcp-server 1.2.0` are already live on crates.io).

- [ ] Bump `version = "1.3.0"` in `rust-analyzer-mcp-server/Cargo.toml` (verifying
      `r3bl_tui = "0.8.0"`, `r3bl-cmdr = "0.0.27"`, and
      `exclude = ["AGENTS.md", "package.json"]`).
- [ ] Update `CHANGELOG.md` (`r3bl-rust-analyzer-mcp-server` `### v1.3.0`) and create
      `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1.3.0.md`:
    - Document PR #497 pluggable Rust LSP support (`--lsp-server` / `--lsp-arg` for
      `ridx`, `lspmux`, etc., capability-driven readiness & diagnostics, versioned
      document sync, crediting `alex09x`).
    - Sync release date and bottom `#v130-YYYY-MM-DD` anchor.
    - Run `mktoc CHANGELOG.md` and `prettier --write CHANGELOG.md`.
- [ ] Do NOT run `cargo readme` (`rust-analyzer-mcp-server/README.md` is hand-crafted).
- [ ] Update `docs/release-guide.md` for `v1.3.0-rust-analyzer-mcp-server`.
- [ ] Run `cargo update --workspace`, then run `./check.fish --fmt`,
      `./check.fish --clippy`, `./check.fish --quick-doc`, `./check.fish --test` (separate
      invocations), and `cargo test --doc -q`.
- [ ] Verify trimmed tarball contents
      (`cargo package --list --allow-dirty --manifest-path rust-analyzer-mcp-server/Cargo.toml`),
      dry-run publish
      (`cd rust-analyzer-mcp-server && cargo publish --dry-run --allow-dirty && cd ..`
      without `--no-verify`), and audit `git diff`.
- [ ] **Mandatory manual review (before commit, tag & publish):** Verify every file
      modified in this phase.
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1.3.0.md`
    - [ ] `docs/release-guide.md`
- [ ] Obtain explicit user confirmation before publishing
      `r3bl-rust-analyzer-mcp-server 1.3.0` to crates.io.
- [ ] Commit, tag, publish, release, and reinstall `v1.3.0-rust-analyzer-mcp-server`:
    - Explicit `git add` (including `Cargo.lock`; no `git add -A`),
      `git commit -m "v1.3.0-rust-analyzer-mcp-server"` (omit `-S`), and
      `git tag -a v1.3.0-rust-analyzer-mcp-server -m "v1.3.0-rust-analyzer-mcp-server"`.
    - Confirm clean `git status`, then run
      `cd rust-analyzer-mcp-server && cargo publish && cd ..` (without `--no-verify` or
      `--allow-dirty`).
    - Verify crates.io shows `1.3.0` (`cargo search r3bl-rust-analyzer-mcp-server`).
    - `git push origin main && git push origin v1.3.0-rust-analyzer-mcp-server`.
    - `gh release create v1.3.0-rust-analyzer-mcp-server --title "v1.3.0-rust-analyzer-mcp-server" --notes-file docs/release-notes/r3bl-rust-analyzer-mcp-server/v1.3.0.md`.
    - Reinstall locally: `cargo install --path rust-analyzer-mcp-server --force`.
- [ ] **Post-release housekeeping:** Move `task/land-pr-497-mcp-server.md` →
      `task/done/land-pr-497-mcp-server.md`, check off and update its link
      (`done/land-pr-497-mcp-server.md`) in `task/task_prepare_v0_8_0_meta_task.md`, audit
      `git diff`, and review before committing/pushing so `main` ends clean:
    - [ ] `task/done/land-pr-497-mcp-server.md` _(moved from
          `task/land-pr-497-mcp-server.md`)_
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
