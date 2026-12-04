---
name: design-cli-args
description: >-
    Standards for designing `clap` CLI arguments across all `r3bl-open-core` and
    `r3bl-base` binaries: long-only flags, schema guard tests, flattened `Args` help
    hygiene, domain-vs-CLI adapter separation, consistent `CLI*` naming, `maybe_*` long
    flag overrides, and `global = true` scoping.
---

# Design CLI Args

This skill defines the mandatory standards for designing `clap` CLI interfaces across all
published and internal binaries in `r3bl-open-core` and `r3bl-base`.

## 1. Long-Only CLI Flags (No Custom Short Flags)

All custom `clap` arguments MUST be long-only (`--flag-name`). Do NOT define custom
`short`, `short = '...'`, `short_alias`, or `short_aliases` attributes on any
`#[arg(...)]` field.

- **Zero collision surface**: Composable `clap::Args` structs flattened via
  `#[command(flatten)]` and `global = true` (`LoggingCLIArgs`, `AnalyticsCLIArgs`,
  `UpgradeCLIArgs`) compose across all binaries and subcommands without single-letter
  collisions or cross-binary semantic drift.
- **Retain clap built-in `-h` and `-V`**: Keep `clap`'s built-in `-h`/`--help` and
  `-V`/`--version` intact. Do NOT set `disable_help_flag = true` or
  `disable_version_flag = true`.

**✅ Good:**

```rust
#[arg(long = "input-file", value_name = "SCRIPT_FILE")]
pub input_file: PathBuf,
```

**❌ Bad:**

```rust
#[arg(short = 'i', long = "input-file", value_name = "SCRIPT_FILE")]
pub input_file: PathBuf,
```

## 2. Mandatory Schema Guard Test (`verify_cli_schema`)

Every binary's `verify_cli_schema()` unit test MUST invoke
`r3bl_cmdr::assert_no_custom_short_flags(&cmd)` (defined in
`cmdr/src/common/assert_no_custom_short_flags.rs`) alongside `cmd.debug_assert()` to
recursively verify all commands and subcommands have no custom short flags or short
aliases:

```rust
#[test]
fn verify_cli_schema() {
    let cmd = CLIArg::command();
    r3bl_cmdr::assert_no_custom_short_flags(&cmd);
    cmd.debug_assert();
}
```

## 3. Suppress Struct Rustdoc on Flattened `Args` Structs

`clap` copies the struct-level `///` rustdoc of a `#[command(flatten)]`-ed `#[derive(Args)]`
struct into the host command's `about` / `long_about`, silently clobbering the binary's
`--help` header.

Every composable `clap::Args` struct intended for flattening (`LoggingCLIArgs`,
`AnalyticsCLIArgs`, `UpgradeCLIArgs`, etc.) MUST:

1. Annotate `#[command(about = None, long_about = None)]` directly on the struct:
   ```rust
   #[derive(Debug, Default, Clone, PartialEq, Eq, Args)]
   // Prevent struct rustdoc from clobbering the host binary's `--help` output.
   #[command(about = None, long_about = None)]
   pub struct LoggingCLIArgs { /* ... */ }
   ```
2. Include a unit test asserting `cmd.get_about().is_none()` and
   `cmd.get_long_about().is_none()` via `MyCLIArgs::augment_args(clap::Command::new("test"))`.

## 4. Separate Domain Types from `clap` Adapters

Library domain types (such as types in `r3bl_tui`) MUST NOT derive `clap` traits
(`Parser`, `Args`, `Subcommand`, `ValueEnum`).

- **Keep libraries `clap`-free**: Domain types stay free to use rich rustdoc (including
  Markdown reference links) without leaking raw link syntax into terminal `--help` output
  or pulling `clap` / `clap_derive` into library crates.
- **Adapt at the CLI boundary**: Define `clap` adapter types in the binary's CLI module
  (`cli_arg.rs` / `clap_config.rs`) and convert them into domain types via `From` /
  `TryFrom` (e.g., `OutputFormatCLIValue` → `r3bl_tui::OutputFormat`, `UpgradeCLIArgs` →
  `UpgradePolicy`).
- **Keep `ValueEnum` variant docs plain-text**: `clap` renders variant `///` doc comments
  verbatim in `--help`, so avoid Markdown link brackets `[Foo]` on `ValueEnum` variants.
- **Test every conversion branch**: Per the `check-test-coverage` skill, unit-test every
  match arm of custom `From` / `TryFrom` conversions (never test `clap` derives
  themselves).

## 5. Consistent `CLI` Naming Taxonomy

Name every `clap`-derived type consistently with uppercase `CLI` so CLI boundary types are
unmistakably distinct from domain types:

| Clap derive | Naming convention | Examples |
| :--- | :--- | :--- |
| `#[derive(Parser)]` (binary root) | `CLIArg` | `edi::CLIArg`, `giti::CLIArg`, `env_source::CLIArg`, `cargo_rustdoc_fmt::CLIArg`, `rust_analyzer_mcp_server::CLIArg` |
| `#[derive(Args)]` (composable flattened group) | `<Topic>CLIArgs` | `LoggingCLIArgs`, `AnalyticsCLIArgs`, `UpgradeCLIArgs` |
| `#[derive(Subcommand)]` | `CLICommand` | `giti::CLICommand` |
| `#[derive(ValueEnum)]` | `<Topic>CLIValue` | `OutputFormatCLIValue`, `UpgradeBehaviorCLIValue`, `BranchCLIValue` |

## 6. Override `long = "..."` on `maybe_*` Optional Fields

Bare `#[arg(long)]` derives the flag name by converting the Rust field name from
`snake_case` to `kebab-case`.

- When the field name already matches the desired flag (e.g., `pub enable_logging: bool`),
  bare `#[arg(long)]` cleanly produces `--enable-logging`.
- When an `Option<T>` field uses the codebase's `maybe_` prefix (e.g.,
  `pub maybe_log_file: Option<String>`), you MUST pass an explicit `long = "log-file"` so
  `clap` does not expose `--maybe-log-file`.

## 7. Scoping `global = true` vs. Non-Global Flags

`clap` defaults to `global = false`, binding a flag only to the exact command where it is
declared. Choose `global = true` deliberately:

| Category | `global = true`? | Examples & Rationale |
| :--- | :--- | :--- |
| **Cross-cutting runtime modifiers** | **Yes (`global = true`)** | `--enable-logging`, `--log-file`, `--no-analytics`, `--upgrade-behavior`. Users should be able to place these before *or* after any subcommand (`giti branch checkout --enable-logging`). Harmless no-op on single-command binaries. |
| **Subcommand-specific flags / positionals** | **No** | `giti branch <sub_cmd> [branch_name]`. Must only appear on that subcommand and its `--help`. |
| **Top-level-only meta-actions** | **No** | `--upgrade` (replaces running a subcommand; `giti --upgrade` makes sense, `giti branch --upgrade` does not). |
| **Passthrough / wrapper subcommands** | **No** | Flags after the subcommand belong to a forwarded child process and must not be swallowed by the parent CLI. |

## 8. Standard Shared Flattened Args Across Binaries

Every published binary across `r3bl-open-core` and `r3bl-base` flattens the shared
composable `clap::Args` structs from `r3bl_cmdr`:

- `LoggingCLIArgs` (`--enable-logging`, `--log-file <PATH>` with
  `requires = "enable_logging"`)
- `AnalyticsCLIArgs` (`--no-analytics`)
- `UpgradeCLIArgs` (for binaries opting into self-upgrade)

See the `write-structured-tracing` skill for the standard binary startup/logging lifecycle
paired with these structs.

## Related Skills

- `write-structured-tracing` - Binary logging lifecycle and fail-fast startup convention
- `design-philosophy` - Low cognitive load, progressive disclosure, and type-safe boundaries
- `check-test-coverage` - Branch-targeted testing of `From`/`TryFrom` adapters with zero derive bloat
