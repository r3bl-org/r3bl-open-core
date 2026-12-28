Task: Replace Clap with Native R3BL CLI Engine

# Overview

Purge `clap` (and its 13-crate dependency tree + proc-macro overhead) from the entire
`r3bl-open-core` workspace, replacing it with a small, zero-extra-dependency R3BL CLI
argument engine staged in `cmdr/src/common/cli/` and rendered natively with `r3bl_tui` and
`miette`.

Migrate all 5 published binaries (`giti`, `edi`, `env-source`, `cargo-rustdoc-fmt`,
`rust-analyzer-mcp-server`), shared composable flag groups (`LoggingCLIArgs`,
`AnalyticsCLIArgs`, `UpgradeCLIArgs`), release/crate docs, and Tier 2 global skills ahead
of the `r3bl-cmdr 0.0.27` release in Phase 4 of `task/task_release_0_8_0_plan.md`. Builds
on and supersedes `task/done/task_standardize_long_only_cli_args.md`.

## Why Purge `clap`

R3BL binaries use **100% long-only flags with zero short flags and zero aliases**
(including `--help` and `--version` only — no `-h`, `-V`, `-v`, or `--lines`), which
eliminates ~70% of legacy CLI parsing complexity while removing recurring `clap` friction:

- **Compile-time invariants over runtime guards**: Short flags and aliases become
  unrepresentable by construction, and trailing `Examples:` becomes a mandatory field on
  every binary spec.
- **No mirror adapter enums**: Parse directly into domain types (`r3bl_tui::OutputFormat`,
  `UpgradePolicy`, `BranchSubcommand`) instead of maintaining `*CLIValue` wrappers.
- **Full `r3bl_tui` styling freedom**: Callers pass `CliTextInline` / `CliTextLine` /
  `CliTextLines` directly for rich styled banners and cross-referenced category colors
  without `anstyle` / `StyledStr` adapters.
- **Trailing `Examples:` above the terminal prompt**: Every `--help` ends with concise,
  copy-pasteable invocations visible right above the prompt without scrollback.
- **Unified `miette` diagnostics & leaner builds**: CLI parse errors match R3BL's
  `thiserror` + `miette` UX, while dropping 13 crates (`clap`, `clap_builder`,
  `clap_derive`, `clap_lex`, `anstream`, `anstyle`, `anstyle-parse`, `anstyle-query`,
  `anstyle-wincon`, `colorchoice`, `is_terminal_polyfill`, `once_cell_polyfill`, `strsim`)
  and proc-macro compile overhead.

## Architecture & Module Ownership

- **Stage in `r3bl-cmdr` (`cmdr/src/common/cli/`)**: Follows the Staging & Graduation
  model in `task/prd_cmdr_core_utilities.md`. Leaves `r3bl_tui 0.8.0` (Phase 3 of the
  v0.8.0 release wave) untouched while immediately serving `cmdr`, `build-infra`,
  `rust-analyzer-mcp-server`, and upcoming `notify`. Attached in `cmdr/src/common/mod.rs`
  with Progressive Disclosure headers (`pub(crate) mod cli; // <reason>.` if cross-folder
  rustdocs link to `mod@crate::common::cli`, otherwise folder-local `mod cli;`) and
  barrel-exported via `r3bl_cmdr::*`.
- **Candidate engine responsibilities inside `cmdr/src/common/cli/`** (exact submodule
  split and signatures decided during Phase 1 implementation):
    - **Long-only `OsString` tokenization**: Supports `--flag`, `--key=val`, `--key val`,
      built-in `--help` / `--version`, `--` end-of-options, negative/hyphenated values
      (e.g., `--lines-force -5`), empty explicit values via both `--flag=` and
      `--flag ""`, and non-UTF-8 OS paths (`PathBuf`). Rejects single-dash flags with a
      helpful long-flag hint (`-h` → `--help`, `-V` → `--version`).
    - **Declarative schema & composable flag groups**: Binary/subcommand metadata (`name`,
      `version`, caller-styled `r3bl_tui::CliTextLines` banner/description, mandatory
      non-empty `examples`), long-only flags (zero `short`, zero `aliases`; `bool`,
      required/optional single value, comma-delimited list, custom parser, finite enum
      values, defaults, `global`, `requires`, `conflicts_with`), positionals, subcommands,
      and schema self-validation (duplicate flags, unknown `requires`/`conflicts_with`
      targets, empty examples).
    - **Pure, testable parsing & `miette` errors**: Pure parsing returning a structured
      outcome/error (`design-errors` 4-tier naming: `CliParseError`, `CliParseOutcome`,
      `try_*` prefixes) with zero `std::process::exit` inside unit-testable paths, plus a
      thin binary entry point. Parse errors implement `thiserror` + `miette::Diagnostic`
      with edit-distance ("did you mean `--...`?") suggestions.
    - **Native `r3bl_tui` help & version renderer**: Uniform banner (caller-supplied
      `CliTextLines` such as `giti`/`edi`'s `soft_pink` `Early access preview 🐣` +
      `Version: <bin> <version> 💻`), cross-referenced category colors using `r3bl_tui`
      colors (`lizard_green` for `[Commands]` ↔ `Commands:`, `frozen_blue` for `[Options]`
      ↔ `Options:`, `soft_pink` for `[Arguments]` ↔ `Arguments:`, `fg_yellow` / ANSI-256
      `226` for trailing `Examples:`, `guards_red` for error accents — where named RGB
      colors degrade cleanly to ANSI-256/Grayscale), and zero-extra-dep terminal wrapping
      via `r3bl_tui::try_get_size()` (80-col non-TTY fallback) and
      `r3bl_tui::GCStringOwned`.
    - **Shared logging group**: `logging_cli_args.rs` moved into `cmdr/src/common/cli/`.

## Invariants

- **Zero `clap` anywhere**: `cmdr`, `build-infra`, `rust-analyzer-mcp-server`, and
  workspace `Cargo.lock` have zero `clap` / `clap_*` / `anstyle*` / `anstream` crates once
  Phase 4 finishes, and tracked `build-infra/Cargo.lock` is removed (`git rm`).
- **Green workspace at every phase boundary**: `LoggingCLIArgs` and `AnalyticsCLIArgs`
  retain temporary `#[derive(clap::Args)]` through Phases 2–3 while `build-infra` and
  `rust-analyzer-mcp-server` still flatten them; Phase 4 strips those derives after the
  final binary migrates.
- **Per-stream color detection & strict `NoColor` plain text**: Depends on
  `task/task_fix_degrade_color.md` (completed in Phase 3 of `task_release_0_8_0_plan.md`
  before `r3bl_tui 0.8.0`). Our CLI renderer uses `r3bl_tui`'s per-stream cached color
  detection (`Stream::Stdout` for `--help`/`--version`, `Stream::Stderr` for errors, plus
  an explicit `ColorSupport` parameter for deterministic tests) and relies on `r3bl_tui`'s
  fixed `ColorSupport::NoColor` plain-text rendering to emit zero ANSI escape codes in
  pipes, `NO_COLOR=1`, and `TERM=dumb`.
- **Stream & exit-code contract**: `--help` and `--version` write to `stdout` and exit
  `0`; `CliParseError` and `arg_required_else_help` (root `giti` with zero args) write to
  `stderr` and exit non-zero, keeping `env-source` and `rust-analyzer-mcp-server` `stdout`
  uncorrupted. `giti branch` with zero args launches the interactive picker.
- **Explicit-only constraint evaluation**: `conflicts_with` and `requires` check only
  explicitly supplied CLI flags, never defaulted values (so `--lines-force` does not
  conflict with `--skip-folder-matches`'s default `["test_data"]`), and empty values
  (`--skip-folder-matches=` and `--skip-folder-matches ""`) preserve
  `vec![String::new()]`.
- **Non-UTF-8 OS path preservation**: Every binary entry point (including
  `cargo-rustdoc-fmt`'s `strip_cargo_subcommand_injection()`) reads `std::env::args_os()`
  end-to-end so non-UTF-8 paths never panic before lexing.
- **Zero raw ANSI escapes & composable metadata hygiene**: All CLI help styling flows
  through `r3bl_tui::CliTextInline` / `CliTextLines`; shared flag groups register only
  their flags/constraints and cannot clobber host banner, `version`, or `examples`.

# Implementation plan

## Phase 1: Native R3BL CLI Engine

Build and unit-test the zero-`clap` CLI engine under `cmdr/src/common/cli/` covering
long-only `OsString` lexing, declarative specs, pure parsing, `miette` errors, and
per-stream `r3bl_tui` help rendering.

- [ ] Implement long-only `OsString` tokenization, declarative command/flag/subcommand
      schema with self-validation, pure parsing (`CliParseOutcome`, explicit-only
      `requires`/`conflicts_with`, global flags before/after subcommands, required named
      flags, comma-delimited & custom value parsers), and `thiserror` + `miette`
      `CliParseError` with edit-distance suggestions and single-dash hints.
- [ ] Implement the native `r3bl_tui` help & version renderer with per-stream color
      detection, strict `ColorSupport::NoColor` plain-text short-circuiting,
      cross-referenced category colors, `CliTextLines` banners, mandatory trailing
      `Examples:`, and `try_get_size()` + `GCStringOwned` wrapping.
- [ ] Attach and barrel-export `cli` in `cmdr/src/common/mod.rs` using wide-to-narrow
      Progressive Disclosure headers (temporarily coexisting with
      `assert_no_custom_short_flags` until Phase 4).
- [ ] Add branch-targeted unit tests covering lexing edge cases, explicit-vs-default
      conflicts, empty explicit values, non-UTF-8 paths, `NoColor` zero-ANSI output, and
      per-stream rendering.
- [ ] Run `./check.fish --quick` and targeted `cargo test -p r3bl-cmdr` on `common::cli`.
- [ ] **Mandatory manual review:** Populate with exact created/modified files as Phase 1
      executes and verify every file for correctness and zero regressions.
    - [ ] `cmdr/src/common/mod.rs`
    - [ ] `cmdr/src/common/cli/*` _(expand to exact file paths upon creation)_

## Phase 2: Shared Composable CLI Groups

Move `logging_cli_args.rs` into `cmdr/src/common/cli/`, add native CLI group registration
to `LoggingCLIArgs` and `AnalyticsCLIArgs` (keeping temporary `clap::Args` derives until
Phase 4 so all 5 binaries keep compiling), and fully migrate `UpgradeCLIArgs` off `clap`.

- [ ] Move `cmdr/src/common/logging_cli_args.rs` →
      `cmdr/src/common/cli/logging_cli_args.rs` and add native flag-group registration and
      standalone spec unit tests (retaining temporary `clap::Args` derive until Phase 4;
      `edi`/`giti` cross-binary logging tests migrate in Phase 3).
- [ ] Add native flag-group registration and standalone spec unit tests to
      `cmdr/src/analytics_client/analytics_cli_arg.rs` (retaining temporary `clap::Args`
      derive until Phase 4).
- [ ] Fully migrate `cmdr/src/self_upgrade/config/cli_arg.rs` off `clap`, deleting
      `UpgradeBehaviorCLIValue` and parsing directly into `UpgradePolicy` while preserving
      `From<UpgradeCLIArgs> for UpgradePolicy` and doctests; update `clap` references and
      intra-doc links in `cmdr/src/self_upgrade/mod.rs`,
      `cmdr/src/self_upgrade/constants.rs`,
      `cmdr/src/self_upgrade/config/upgrade_config.rs`,
      `cmdr/src/self_upgrade/config/upgrade_policy.rs`, and
      `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs`.
- [ ] Run `./check.fish --quick` and targeted `cargo test -p r3bl-cmdr` (including
      `self_upgrade` doctests).
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `cmdr/src/common/cli/logging_cli_args.rs` _(moved from
          `cmdr/src/common/logging_cli_args.rs`)_
    - [ ] `cmdr/src/common/cli/mod.rs`
    - [ ] `cmdr/src/common/mod.rs`
    - [ ] `cmdr/src/analytics_client/analytics_cli_arg.rs`
    - [ ] `cmdr/src/self_upgrade/config/cli_arg.rs`
    - [ ] `cmdr/src/self_upgrade/config/upgrade_config.rs`
    - [ ] `cmdr/src/self_upgrade/config/upgrade_policy.rs`
    - [ ] `cmdr/src/self_upgrade/mod.rs`
    - [ ] `cmdr/src/self_upgrade/constants.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs`

## Phase 3: Migrate `r3bl-cmdr` Binaries

Migrate `giti`, `edi`, and `env-source` off `clap`, rename `clap_config.rs` →
`cli_arg.rs`, fix module visibility per `organize-modules`, clean up `giti` stubs, and
visually inspect live TTY and piped `--help` output.

- [ ] Migrate `giti` (`cmdr/src/giti/cli_arg.rs`, `cmdr/src/giti/mod.rs`,
      `cmdr/src/giti/branch/branch_command.rs`, `cmdr/src/bin/giti.rs`):
    - Switch `giti/mod.rs` to folder-local `mod cli_arg;` + `pub use cli_arg::*;`.
    - Remove `CLICommand::Commit` and `CLICommand::Remote` stubs and dead
      `unimplemented!()` arms; replace `clap::ValueEnum` on `BranchCLIValue` with native
      `BranchSubcommand` enumeration + case-insensitive parsing (simplifying
      `get_giti_command_subcommand_names` to avoid single-variant wildcard clippy lints),
      and fix `New`'s help text (`TODO Create a new branch` → `Create a new branch`).
    - Wire styled `CliTextLines` banner, trailing `Examples:` on both root `giti` and
      `giti branch`, `arg_required_else_help` on root only, global `LoggingCLIArgs` and
      `AnalyticsCLIArgs`, schema validation test, and migrated `giti` logging tests.
- [ ] Migrate `edi` (`cmdr/src/edi/cli_arg.rs`, `cmdr/src/edi/mod.rs`,
      `cmdr/src/bin/edi.rs`):
    - Switch `edi/mod.rs` to folder-local `mod cli_arg;` + `pub use cli_arg::*;` and
      import `edi::CLIArg` in `cmdr/src/bin/edi.rs`.
    - Wire styled `CliTextLines` banner, positional `[FILE_PATHS]...` help under
      `Arguments:`, trailing `Examples:`, `LoggingCLIArgs`, `AnalyticsCLIArgs`, schema
      validation test, and migrated `edi` logging tests.
- [ ] Migrate `env-source` (`cmdr/src/env_source/cli_arg.rs`,
      `cmdr/src/env_source/mod.rs`, `cmdr/src/bin/env-source.rs`):
    - Delete `OutputFormatCLIValue` and parse required `--output-format` directly into
      `r3bl_tui::OutputFormat` alongside required `--input-file`.
    - Wire styled `CliTextLines` banner, trailing `Examples:` (Fish, Dotenv, JSON,
      PowerShell), `LoggingCLIArgs`, `AnalyticsCLIArgs`, and schema validation test.
- [ ] Run `./check.fish --quick` and targeted `cargo test -p r3bl-cmdr`; visually inspect
      live TTY color and piped plain-text `--help` output for `giti`, `giti branch`,
      `edi`, and `env-source`.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `cmdr/src/giti/cli_arg.rs` _(renamed from `cmdr/src/giti/clap_config.rs`)_
    - [ ] `cmdr/src/giti/mod.rs`
    - [ ] `cmdr/src/giti/branch/branch_command.rs`
    - [ ] `cmdr/src/bin/giti.rs`
    - [ ] `cmdr/src/edi/cli_arg.rs` _(renamed from `cmdr/src/edi/clap_config.rs`)_
    - [ ] `cmdr/src/edi/mod.rs`
    - [ ] `cmdr/src/bin/edi.rs`
    - [ ] `cmdr/src/env_source/cli_arg.rs` _(renamed from
          `cmdr/src/env_source/clap_config.rs`)_
    - [ ] `cmdr/src/env_source/mod.rs`
    - [ ] `cmdr/src/bin/env-source.rs`

## Phase 4: Migrate Build & MCP Binaries

Migrate `cargo-rustdoc-fmt` and `rust-analyzer-mcp-server`, strip remaining `clap`
scaffolding and dependencies across the workspace, and sync crate/release documentation.

- [ ] Migrate `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs` and
      `build-infra/src/bin/cargo-rustdoc-fmt.rs`: switch
      `strip_cargo_subcommand_injection()` to `std::env::args_os()` (`Vec<OsString>`),
      drop the `--lines` alias (keeping `--lines-force` only), preserve explicit-only
      `conflicts_with`, `--skip-folder-matches` defaults and `""` disable semantics,
      `try_validate`, styled description + `PROTECTED CONTENT:`, and trailing
      `cargo rustdoc-fmt ...` `Examples:`.
- [ ] Migrate `rust-analyzer-mcp-server/src/cli_arg.rs` and
      `rust-analyzer-mcp-server/src/main.rs`: preserve optional `[WORKSPACE_PATH]`,
      `--workspace <PATH>`, `resolve_workspace_path()` precedence, `LoggingCLIArgs`,
      `AnalyticsCLIArgs`, and trailing `Examples:`.
- [ ] Strip the temporary `clap::Args` derives and `clap`-only hygiene tests from
      `cmdr/src/common/cli/logging_cli_args.rs` and
      `cmdr/src/analytics_client/analytics_cli_arg.rs`; delete
      `cmdr/src/common/assert_no_custom_short_flags.rs` and remove it from
      `cmdr/src/common/mod.rs`.
- [ ] Remove `clap` from `cmdr/Cargo.toml`, `build-infra/Cargo.toml`, and
      `rust-analyzer-mcp-server/Cargo.toml`, `git rm build-infra/Cargo.lock` (reconciling
      Phase 5 of `task/task_release_0_8_0_plan.md`), refresh workspace `Cargo.lock`, and
      verify all 13 `clap*`/`anstyle*`/`anstream` crates are gone.
- [ ] Scrub stale `--lines`, `-h`/`-V`, and `assert_no_custom_short_flags` docs:
    - Update `build-infra/src/lib.rs`, `build-infra/Cargo.toml` description, and
      `build-infra/src/cargo_rustdoc_fmt/mod.rs`, then regenerate `build-infra/README.md`
      via `cargo readme`.
    - Update `rust-analyzer-mcp-server/src/lib.rs`, then regenerate
      `rust-analyzer-mcp-server/README.md` via `cargo readme`.
    - Sync `README.md`, `docs/why-good-docs-and-tests-matter.md`, `CHANGELOG.md`,
      `docs/release-notes/r3bl-cmdr/v0_0_27.md`,
      `docs/release-notes/r3bl-build-infra/v0_0_6.md`,
      `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md`, and
      `task/task_v0_8_0_community_launch_posts.md`.
- [ ] Run `./check.fish --quick` and targeted CLI tests across `r3bl-cmdr`,
      `r3bl-build-infra`, and `r3bl-rust-analyzer-mcp-server`; visually inspect live TTY
      color and piped plain-text `--help` output for all 5 binaries.
- [ ] **Mandatory manual review:** Verify every file modified in this phase.
    - [ ] `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`
    - [ ] `build-infra/src/bin/cargo-rustdoc-fmt.rs`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/mod.rs`
    - [ ] `build-infra/src/lib.rs`
    - [ ] `build-infra/README.md`
    - [ ] `build-infra/Cargo.toml`
    - [ ] `build-infra/Cargo.lock` _(deleted)_
    - [ ] `rust-analyzer-mcp-server/src/cli_arg.rs`
    - [ ] `rust-analyzer-mcp-server/src/main.rs`
    - [ ] `rust-analyzer-mcp-server/src/lib.rs`
    - [ ] `rust-analyzer-mcp-server/README.md`
    - [ ] `rust-analyzer-mcp-server/Cargo.toml`
    - [ ] `cmdr/src/common/cli/logging_cli_args.rs`
    - [ ] `cmdr/src/analytics_client/analytics_cli_arg.rs`
    - [ ] `cmdr/src/common/assert_no_custom_short_flags.rs` _(deleted)_
    - [ ] `cmdr/src/common/mod.rs`
    - [ ] `cmdr/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `README.md`
    - [ ] `docs/why-good-docs-and-tests-matter.md`
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl-cmdr/v0_0_27.md`
    - [ ] `docs/release-notes/r3bl-build-infra/v0_0_6.md`
    - [ ] `docs/release-notes/r3bl-rust-analyzer-mcp-server/v1_2_0.md`
    - [ ] `task/task_release_0_8_0_plan.md`
    - [ ] `task/task_v0_8_0_community_launch_posts.md`

## Phase 5: Codify Global Skills & Docs

Rewrite the Tier 2 global `design-cli-args` skill, sync sibling Tier 2 skills and
workspace rules, update `task/task_cmdr_notify_binary.md`, and publish globally.

- [ ] Rewrite `~/.gemini/antigravity-cli/skills/design-cli-args/SKILL.md` (and refresh
      frontmatter `description`) to codify R3BL's zero-`clap`, 100% long-only (no short
      flags, no aliases), trailing-`Examples:`, native-`r3bl_tui` CLI standard.
- [ ] Sync `clap` / `assert_no_custom_short_flags` references in sibling Tier 2 global
      skills: `~/.gemini/antigravity-cli/skills/write-structured-tracing/SKILL.md`,
      `~/.gemini/antigravity-cli/skills/design-errors/SKILL.md`, and
      `~/.gemini/antigravity-cli/skills/design-philosophy/SKILL.md` (+ `patterns.md`).
- [ ] Update all three `AGENTS.md` CLI touchpoints (skill summary table,
      `#[derive(clap::Parser)]` mention, and `CLI Argument Design & Long-Only Flags`) and
      update `task/task_cmdr_notify_binary.md` so `notify` uses the native engine from
      day 1.
- [ ] Publish updated Tier 2 global skills via `agent-backup --publish-and-backup` locally
      (updating `r3bl-org/r3bl-code-style-guide-skills`) and `agent-restore` across fleet
      machines.
- [ ] **Mandatory manual review:** Verify every file modified in this phase and confirm
      the published skill commit.
    - [ ] `~/.gemini/antigravity-cli/skills/design-cli-args/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/write-structured-tracing/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/design-errors/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/design-philosophy/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/design-philosophy/patterns.md`
    - [ ] `AGENTS.md`
    - [ ] `task/task_cmdr_notify_binary.md`

## Phase 6: Final Verification & Reinstall

Run full workspace quality gates and reinstall local binaries.

- [ ] Run full quality checks when approved by user (`./check.fish --clippy`,
      `./check.fish --quick-doc`, `./check.fish --test`, and `/test-cross-platform`).
- [ ] Reinstall local workspace binaries per `AGENTS.md`:
    - `cargo install --path build-infra --force`
    - `cargo install --path rust-analyzer-mcp-server --force`
    - `cargo install --path cmdr --force` _(optional, if installed locally)_
- [ ] **Mandatory manual review:** Confirm final `git diff`, zero `clap` dependencies in
      the workspace, live `--help` output across all 5 binaries (TTY color + piped
      plain-text), and installed binaries.
