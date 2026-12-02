# Task: Standardize Long-Only CLI Args

## Overview

Standardize all published binaries in `r3bl-open-core` (and future binaries in
`~/github/r3bl-base/`) on long-only CLI flags (`--flag-name`), dropping all custom
single-letter short flags without deprecation shims or backward-compatibility aliases
ahead of the v0.8.0 breaking release.

### Architectural Rationale

1. **Zero global collision surface for flattened shared args**: Composable `clap::Args`
   structs (`UpgradeCLIArgs`, `LoggingCLIArgs`, and `AnalyticsCLIArgs`) use
   `#[command(flatten)]` and `global = true` across subcommand-driven and single-purpose
   binaries alike. Long-only flags eliminate short-letter collisions across all
   subcommands and future binaries.
2. **No cross-binary semantic drift**: Today `-l` means `--enable-logging` in `edi`/`giti`
   and `--log-level` in `rust-analyzer-mcp-server`, while `-w` is a boolean in
   `cargo-rustdoc-fmt` and a `<PATH>` option in `rust-analyzer-mcp-server`. Long-only
   flags keep every flag unambiguous across the entire binary suite.
3. **Self-documenting configs and scripts**: Shell profiles
   (`env-source --input-file ~/.profile --output-format fish | source`) and MCP JSON
   configs stay readable without consulting `--help`.
4. **Keep clap built-in `-h` and `-V`**: Clap automatically adds `-h`/`--help` and
   `-V`/`--version` to every `#[derive(Parser)]` command. Removing them would require
   `disable_help_flag = true`, `disable_version_flag = true`, and manual re-declaration on
   every command and subcommand while breaking universal POSIX muscle memory. The policy
   bans custom `short` attributes only.
5. **Clean cut for v0.8.0**: Do not add `short_alias` or deprecation shims. Note the
   breaking CLI change in release notes (including `r3bl-rust-analyzer-mcp-server` 2.0.0).

### Test-Enforced Schema Guard

`r3bl_tui` does not depend on `clap`, so define the recursive helper below inside test
code (`cmdr/src/common/logging_and_analytics_cli_args.rs` or a `#[cfg(test)]` helper in
`cmdr/src/common/`, plus local copies in `rust-analyzer-mcp-server/src/cli_arg.rs` and
`build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`) and invoke it from every binary's
`verify_cli_schema()` test:

```rust
fn assert_no_custom_short_flags(cmd: &clap::Command) {
    for arg in cmd.get_arguments() {
        let id = arg.get_id().as_str();
        if id == "help" || id == "version" {
            continue;
        }
        assert!(
            arg.get_short().is_none(),
            "Command `{}` arg `{id}` must not define a custom short flag (found `-{}`)",
            cmd.get_name(),
            arg.get_short().unwrap_or('?'),
        );
    }
    for subcmd in cmd.get_subcommands() {
        assert_no_custom_short_flags(subcmd);
    }
}
```

## Implementation plan

### Phase 1: Policy and Schema Guard

Document the long-only CLI rule in workspace instructions so all future binaries follow it
consistently.

- [x] Add a **Long-Only CLI Flags (Mandatory)** subsection under `## Rust Code Guidelines`
      in `AGENTS.md`: ban custom `short` attributes on all `clap` args, retain clap's
      built-in `-h`/`--help` and `-V`/`--version`, and require
      `assert_no_custom_short_flags(&CLIArg::command())` in every binary's
      `verify_cli_schema()` test.

### Phase 2: Update `r3bl-cmdr` Binaries

Remove custom short flags from `edi`, `giti`, and `env-source`, enforce the schema guard
across all `r3bl-cmdr` CLI structs (including `UpgradeCLIArgs`), and update docs and
rustdoc examples.

- [x] Remove `short = 'l'` (`enable_logging`) and `short = 'n'` (`no_analytics`) in
      `cmdr/src/common/logging_and_analytics_cli_args.rs`; update its unit tests to use
      `--enable-logging`.
- [x] Add `pub(crate) fn assert_no_custom_short_flags(cmd: &clap::Command)` under
      `#[cfg(test)]` in `cmdr/src/common/logging_and_analytics_cli_args.rs` (or a shared
      test helper in `cmdr/src/common/`) and invoke it from `verify_cli_schema()` in
      `cmdr/src/edi/clap_config.rs`, `cmdr/src/giti/clap_config.rs`,
      `cmdr/src/env_source/clap_config.rs`, and `cmdr/src/self_upgrade/config/cli_arg.rs`.
- [x] Remove `short = 'i'` (`input_file`) and `short = 'o'` (`output_format`) in
      `cmdr/src/env_source/clap_config.rs`; update `test_cli_arg_parsing()` to pass
      `--input-file` and `--output-format`.
- [x] Update CLI examples from short flags to long flags in:
    - `cmdr/README.md` (`giti -l` / `edi -l` to `--enable-logging`)
    - `cmdr/src/lib.rs` (`giti -l` / `edi -l` to `--enable-logging`)
    - `cmdr/src/bin/env-source.rs` (`-i` / `-o` to `--input-file` / `--output-format`)
    - `tui/src/core/script/env_source/formatters/fish.rs` (`-i` / `-o` to `--input-file` /
      `--output-format`)
    - `tui/src/core/script/env_source/formatters/powershell.rs` (`-i` / `-o` to
      `--input-file` / `--output-format`)
- [x] Run `./check.fish --quick` and targeted `cargo test -p r3bl-cmdr`.

### Phase 3: Update MCP and Build Tools

Remove custom short flags from `rust-analyzer-mcp-server` and `cargo-rustdoc-fmt`, enforce
the schema guard, update docs, and reinstall both local binaries.

- [x] Remove `short = 'w'` (`workspace`) and `short = 'l'` (`log_level`) in
      `rust-analyzer-mcp-server/src/cli_arg.rs`; remove the `-w` assertion in
      `test_named_workspace_flag()`; call
      `assert_no_custom_short_flags(&CLIArg::command())` in `verify_cli_schema()`.
- [x] Update the CLI options table in `rust-analyzer-mcp-server/README.md` to remove `-w`,
      `-l`, and stale `-f` (keeping built-in `-h` and `-V`).
- [x] Remove `short = 'c'` (`check`), `short = 'v'` (`verbose`), `short = 'w'`
      (`workspace`), and `short = 'd'` (`dry_run`) in
      `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`; call
      `assert_no_custom_short_flags(&CLIArg::command())` in `verify_cli_schema()`.
- [x] Reinstall both binaries per `AGENTS.md`: `cargo install --path build-infra --force`
      and `cargo install --path rust-analyzer-mcp-server --force`.
- [x] Run `./check.fish --quick` and targeted tests for `r3bl-rust-analyzer-mcp-server`
      and `r3bl-build-infra`.

### Phase 4: Mirror Policy to `r3bl-base`

Propagate the exact same rule and test guard to the separate `~/github/r3bl-base/`
repository.

- [x] Add the **Long-Only CLI Flags (Mandatory)** rule to `~/github/r3bl-base/AGENTS.md`.
- [x] Audit any existing or planned binaries in `~/github/r3bl-base/` to remove custom
      short flags and add `assert_no_custom_short_flags` in `verify_cli_schema()`.
- [x] Search `~/github/r3bl-base/` scripts, configs, and docs for short-flag invocations
      of `r3bl-open-core` binaries (e.g., `env-source -i/-o`,
      `cargo rustdoc-fmt -c/-v/-w/-d`, `rust-analyzer-mcp-server -w/-l`) and update them
      to long flags.

### Phase 5: `--log-file` Arg and Fail-Fast Logging

Add long-only `--log-file <PATH>` to `LoggingAndAnalyticsCLIArgs`, eliminate panics on
invalid log file paths in `r3bl_tui`, and fail fast on logging initialization errors
across published binaries.

- [x] Replace panicking `tracing_appender::rolling::never` with fallible
      `RollingFileAppender::builder().rotation(Rotation::NEVER).filename_prefix(...).build(dir)`
      in `tui/src/core/log/rolling_file_appender_impl.rs`: add
      `TracingInitError::OpenLogFileFailed { path: PathBuf, #[source] source: InitError }`,
      normalize empty `parent` for bare relative filenames via
      `Path::new(Component::CurDir.as_os_str())`, and add `#[serial]` unit tests covering
      all 5 error branches of `try_create()`.
- [x] Add `pub maybe_log_file: Option<String>` (`global = true`, `long = "log-file"`,
      `value_name = "PATH"`, `requires = "enable_logging"`) and `#[derive(Default)]` to
      `LoggingAndAnalyticsCLIArgs` in `cmdr/src/common/logging_and_analytics_cli_args.rs`;
      update `to_tracing_config()` and add unit tests covering all 4 flag combinations and
      `clap` `requires` enforcement across `edi` and `giti`.
- [x] Fail fast on `try_initialize_logging_global(...)` errors via
      `report_unrecoverable_error(...)` returning `ExitCode::FAILURE` (instead of `.ok()`
      or ignored `Result`) in `cmdr/src/bin/edi.rs`, `cmdr/src/bin/giti.rs`, and
      `rust-analyzer-mcp-server/src/main.rs`; reinstall `rust-analyzer-mcp-server` via
      `cargo install --path rust-analyzer-mcp-server --force`.

### Phase 6: Uniform Tracing in `env-source` and `cargo-rustdoc-fmt`

Flatten shared logging flags into `env-source` and `cargo-rustdoc-fmt`, replace
`cargo-rustdoc-fmt`'s `--verbose` + `println!` diagnostics with structured `tracing`
events, and codify the binary logging convention into `.agents/skills/`.

- [x] Flatten `LoggingCLIArgs` into `cmdr/src/env_source/clap_config.rs` with unit tests,
      and wire fail-fast `try_initialize_logging_global` (holding `_log_guard` across
      `report_unrecoverable_error`) in `cmdr/src/bin/env-source.rs`.
- [x] Add `tracing = "0.1.41"` to `build-infra/Cargo.toml`; remove `--verbose` and dead
      `Verbosity` from `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`, `types.rs`, and
      `processor.rs`; flatten `LoggingCLIArgs` into `CLIArg` with unit tests.
- [x] Remove `verbose: bool` from `try_run_cargo_fmt(files: &[PathBuf])` in
      `build-infra/src/common/run_cargo_fmt.rs` and convert verbose `println!` calls in
      `run_cargo_fmt.rs` and `build-infra/src/bin/cargo-rustdoc-fmt.rs` to un-gated
      structured `tracing::debug!` events; wire fail-fast `try_initialize_logging_global`
      in `cargo-rustdoc-fmt.rs`.
- [x] Update CLI docs in `build-infra/src/lib.rs`, `build-infra/README.md`, and
      `cmdr/src/common/logging_cli_args.rs`; reinstall `cargo-rustdoc-fmt` via
      `cargo install --path build-infra --force`.
- [x] Codify compile-time `DEBUG_*` vs. runtime CLI tracing and the standard binary
      logging/entry-point convention in `.agents/skills/write-structured-tracing/SKILL.md`
      (automatically pulled into `~/github/r3bl-base/`).

### Phase 7: Split `LoggingCLIArgs` / `AnalyticsCLIArgs` and Standardize Across All 5 Binaries

Split `LoggingAndAnalyticsCLIArgs` into composable single-responsibility structs matching
`UpgradeCLIArgs`, and flatten **both** `LoggingCLIArgs` and `AnalyticsCLIArgs` across all
5 published binaries (`edi`, `giti`, `env-source`, `cargo-rustdoc-fmt`, and
`rust-analyzer-mcp-server`) so every binary exposes the exact same `--enable-logging`,
`--log-file <PATH>`, and `--no-analytics` flags with zero per-binary special cases.

- [x] Split `cmdr/src/common/logging_and_analytics_cli_args.rs` into
      `cmdr/src/common/logging_cli_args.rs` (`LoggingCLIArgs`),
      `cmdr/src/common/assert_no_custom_short_flags.rs` (`assert_no_custom_short_flags`), and
      `cmdr/src/analytics_client/analytics_cli_arg.rs` (`AnalyticsCLIArgs`); re-export all three
      from `r3bl_cmdr`.
- [x] Replace `rust-analyzer-mcp-server`'s bespoke `--log-level` / `--log-file` and
      `LogLevel` enum with flattened `LoggingCLIArgs` + `AnalyticsCLIArgs` in
      `rust-analyzer-mcp-server/src/cli_arg.rs`; wire standard `Start logging...` /
      `Stop logging...` and `report_analytics::disable()` in
      `rust-analyzer-mcp-server/src/main.rs`; update `rust-analyzer-mcp-server/README.md`.
- [x] Flatten `AnalyticsCLIArgs` + `report_analytics::disable()` in `edi`, `giti`,
      `env-source`, and `cargo-rustdoc-fmt` (actual sync event emission in `env-source`,
      `cargo-rustdoc-fmt`, and `rust-analyzer-mcp-server` follows in
      `task/task_remove_tokio.md` Step 6.5).
- [x] Update `AGENTS.md`, `.agents/skills/write-structured-tracing/SKILL.md`, and
      `task/task_remove_tokio.md` Step 6.5; reinstall `build-infra` and
      `rust-analyzer-mcp-server`.

### Phase 8: Decouple `clap` from `r3bl_tui` Domain Types & Standardize CLI Naming

Separate library domain types in `r3bl_tui` from `clap` CLI boundary adapters, remove
`clap` from `tui/Cargo.toml`, and standardize all `ValueEnum` CLI adapter names to
`<Topic>CLIValue`.

- [x] Remove `clap::ValueEnum` and `#[value(help = "...")]` from `OutputFormat` in
      `tui/src/core/script/env_source/args.rs` (restore rich rustdoc links freely).
- [x] Remove unused `clap::ValueEnum` derive and import from `HowToChoose` in
      `tui/src/readline_async/choose_api.rs`, and remove `clap` from `tui/Cargo.toml`.
- [x] Add `OutputFormatCLIValue` (`#[derive(clap::ValueEnum)]`) and
      `impl From<OutputFormatCLIValue> for OutputFormat` in
      `cmdr/src/env_source/clap_config.rs` with unit tests covering all 4 match arms;
      convert via `.into()` at the CLI boundary in `cmdr/src/bin/env-source.rs`.
- [x] Rename `CliUpgradeBehavior` → `UpgradeBehaviorCLIValue` in
      `cmdr/src/self_upgrade/config/cli_arg.rs` and `BranchSubcommand` →
      `BranchCLIValue` in `cmdr/src/giti/clap_config.rs` and
      `cmdr/src/giti/branch/branch_command.rs`.
- [x] Extract all CLI argument design rules (long-only flags, `verify_cli_schema()` guard,
      flattened `Args` help hygiene, domain-vs-`clap` adapter separation, `CLI*` naming,
      `maybe_*` overrides, and `global = true` scoping) into
      `.agents/skills/design-cli-args/SKILL.md`, slim `AGENTS.md` and
      `~/github/r3bl-base/AGENTS.md` down to concise pointers, and cross-reference in
      `write-structured-tracing` and `design-philosophy`.

### Phase 9: Quality Checks and Final Verification

- [ ] Run `./check.fish --fmt` and `./check.fish --full` (via subagent with
      `BypassSandbox: true`). (Note: `./check.fish --fmt`, `check`, `build`, `tests`,
      `doctests`, `doc`, `windows`, and `lychee` pass; `clippy` has 4 pre-existing
      warnings in untouched `tui/` files.)
- [x] Verify no remaining custom `short` attributes exist in any CLI parser across
      `cmdr/src/`, `build-infra/src/`, and `rust-analyzer-mcp-server/src/`.

### Mandatory Manual Review

Verify every file modified across Phases 1 through 9 before moving this task file to
`task/done/`:

- [ ] **Policy and skills:**
    - [ ] `AGENTS.md`
    - [ ] `.agents/skills/design-cli-args/SKILL.md`
    - [ ] `.agents/skills/design-philosophy/SKILL.md`
    - [ ] `.agents/skills/write-structured-tracing/SKILL.md`
    - [ ] `~/github/r3bl-base/AGENTS.md`
- [x] **`tui/`:**
    - [x] `tui/Cargo.toml`
    - [x] `tui/src/core/log/rolling_file_appender_impl.rs`
    - [x] `tui/src/core/script/env_source/args.rs`
    - [x] `tui/src/core/script/env_source/formatters/fish.rs`
    - [x] `tui/src/core/script/env_source/formatters/powershell.rs`
    - [x] `tui/src/readline_async/choose_api.rs`
- [ ] **`cmdr/`:**
    - [x] `cmdr/src/common/mod.rs`
    - [x] `cmdr/src/common/logging_and_analytics_cli_args.rs` (deleted)
    - [x] `cmdr/src/common/logging_cli_args.rs`
    - [x] `cmdr/src/common/assert_no_custom_short_flags.rs`
    - [x] `cmdr/src/analytics_client/mod.rs`
    - [ ] `cmdr/src/analytics_client/analytics_cli_arg.rs`
    - [ ] `cmdr/src/edi/clap_config.rs`
    - [ ] `cmdr/src/giti/clap_config.rs`
    - [ ] `cmdr/src/giti/branch/branch_command.rs`
    - [ ] `cmdr/src/env_source/clap_config.rs`
    - [ ] `cmdr/src/self_upgrade/config/cli_arg.rs`
    - [ ] `cmdr/src/bin/edi.rs`
    - [ ] `cmdr/src/bin/giti.rs`
    - [ ] `cmdr/src/bin/env-source.rs`
    - [ ] `cmdr/src/lib.rs`
    - [ ] `cmdr/README.md`
- [ ] **`rust-analyzer-mcp-server/`:**
    - [ ] `rust-analyzer-mcp-server/src/cli_arg.rs`
    - [ ] `rust-analyzer-mcp-server/src/main.rs`
    - [ ] `rust-analyzer-mcp-server/README.md`
- [ ] **`build-infra/`:**
    - [ ] `build-infra/Cargo.toml`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/types.rs`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/processor.rs`
    - [ ] `build-infra/src/common/run_cargo_fmt.rs`
    - [ ] `build-infra/src/bin/cargo-rustdoc-fmt.rs`
    - [ ] `build-infra/src/lib.rs`
    - [ ] `build-infra/README.md`
- [ ] **Task files:**
    - [ ] `task/task_standardize_long_only_cli_args.md`
    - [ ] `task/task_remove_tokio.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
