---
name: write-structured-tracing
description:
    Standard for writing structured tracing logs, compile-time subsystem debug flags, and
    uniform binary CLI logging initialization.
---

# Write Structured Tracing

This skill documents the project's standard for writing tracing logs (`tracing::info!`,
`tracing::debug!`, etc.) across both library subsystems and published CLI/TUI binaries. It
ensures logs are easily filterable, consistently formatted, and zero-overhead when
disabled.

## 1. Compile-Time `DEBUG_*` Flags vs. Runtime CLI Tracing

Choose gating based on whether the log site lives in a high-volume library subsystem or in
a binary CLI lifecycle / diagnostic path:

- **Library subsystems & hot paths (compile-time gated)**: All `tracing::*!` calls in
  library subsystems (`r3bl_tui` render pipeline, VT100 parser, PTY mux,
  `analytics_client`, `self_upgrade`) MUST be gated behind a `const bool` flag using the
  `.then(|| { ... })` pattern. This keeps hot loops free of string allocations and
  prevents subsystem chatter from flooding logs even when `--enable-logging` is active.
- **Binary entry points & CLI diagnostics (un-gated, runtime CLI controlled)**: Lifecycle
  and operator-requested diagnostic logs in binary crates (`edi.rs`, `giti.rs`,
  `env-source.rs`, `cargo-rustdoc-fmt.rs`, `run_cargo_fmt.rs`,
  `rust-analyzer-mcp-server/src/main.rs`) MUST NOT be gated behind a `const bool = false`,
  because doing so would defeat runtime CLI flags (`--enable-logging` and `--log-file`).
  When logging is `OFF`, `tracing`'s atomic `MAX_LEVEL_HINT` fast path skips event
  formatting with zero heap allocations.

### Naming Convention (`DEBUG_<MODULE_NAME>`)

- **Debug flags:** Name every debug toggle `DEBUG_<MODULE_NAME>` in
  `SCREAMING_SNAKE_CASE`, matching the module or subsystem it guards (e.g.,
  `DEBUG_SELF_UPGRADE`, `DEBUG_ANALYTICS_CLIENT`, `DEBUG_PTY_MUX`, `DEBUG_VT100_PARSER`,
  `DEBUG_SCRIPT`, `DEBUG_CHOOSE`, `DEBUG_SYN_HI`, `DEBUG_CLIPBOARD`).
    - Do **not** include redundant crate prefixes (e.g., avoid `DEBUG_TUI_*` for `core/`
      submodules) or extra verbs like `SHOW_` or `ENABLE_TRACE_`.
    - Related sub-flags extend the module name (e.g., `DEBUG_MD_PARSER` +
      `DEBUG_MD_PARSER_STDOUT`, `DEBUG_RENDER_PIPELINE` +
      `DEBUG_RENDER_PIPELINE_EXPANDED`).
- **Info-level telemetry toggles:** Prefix with `INFO_` (e.g.,
  `INFO_DISPLAY_LOG_TELEMETRY`) so the log level is explicit in the constant name.

### Centralized Placement (One Location per Crate)

Define all debug flags centrally in a single file per crate so developers can inspect and
toggle every flag in one place, re-exported at the crate root:

- `tui`: `tui/src/tui/mod.rs`
- `cmdr`: `cmdr/src/global_constants.rs`
- `rust-analyzer-mcp-server`: `rust-analyzer-mcp-server/src/constants.rs` (`debug_flags`)

**Choosing the right flag (Scope Specificity):** Make sure the flag you use is
specifically scoped to the module or subsystem you are debugging. This scope can be narrow
or broad depending on the requirements.

- Do NOT reuse a broad orchestrator flag (e.g., `DEBUG_PTY_MUX`) for a microscopic,
  high-volume subsystem (like a byte-stream parser). Doing so would spam the orchestrator
  logs.
- If a suitable module-specific flag does not exist, create a new one (e.g.,
  `DEBUG_VT100_PARSER`) in the crate's central toggle file to ensure developers can
  isolate and filter logs effectively without overwhelming the IO overhead.

```rust
DEBUG_TUI.then(|| {
    // ... tracing call ...
});
```

## 2. The `// % is Display, ? is Debug.` Comment

You **MUST** add the exact line comment `// % is Display, ? is Debug.` directly above
every `tracing::*!` invocation. This serves as a quick syntax reminder.

## 3. Structured Fields and `message`

Do not use unstructured string formatting (e.g., `tracing::info!("Hello {}", name)`).
Instead, use structured fields with an explicit `message` key that identifies the context
(e.g., the struct and method name).

```rust
crate::DEBUG_TUI.then(|| {
    // % is Display, ? is Debug.
    tracing::info! {
        message = "ComponentName::method_name",
        status = "Something happened",
    };
});
```

## 4. Using `inline_string!` vs `format!` for Complex Formatting

When you need to format complex strings within a tracing field, bind it to a field using
the `%` (Display) modifier and follow this rule:

- If the resulting string will be **<= 16 bytes**, use the `inline_string!` macro to
  stack-allocate it.
- If the resulting string will be **> 16 bytes**, use the standard `format!` macro (since
  `inline_string!` would spill to the heap and allocate anyway).

```rust
crate::DEBUG_TUI.then(|| {
    // % is Display, ? is Debug.
    tracing::info! {
        message = "AppNoLayout::handle_event",
        input_event = %inline_string!(
            "{a} {b:?}",
            a = glyphs::USER_INPUT_GLYPH,
            b = input_event
        )
    };
});
```

## Example Transformation

**Bad (Unstructured and Un-gated):**

```rust
tracing::debug!("Received input event: {:?}", input_event);
```

**Good (Structured and Gated in a library subsystem):**

```rust
DEBUG_PTY_MUX.then(|| {
    // % is Display, ? is Debug.
    tracing::debug! {
        message = "PTYMux::run_event_loop",
        input_event = %format!("{:?}", input_event)
    };
});
```

## 5. Standard Binary Logging & Entry-Point Convention

All published CLI/TUI binaries across `r3bl-open-core` and `r3bl-base` follow a uniform
logging, CLI flag, and startup error-handling pattern:

1. **Flatten Shared CLI Flags (Long-Only)**:
    - Follow the **`design-cli-args`** skill for all CLI argument conventions (long-only
      flags, `assert_no_custom_short_flags`, flattened `Args` help hygiene, `CLI*` naming,
      and `global = true` scoping).
    - All published CLI, TUI, and server binaries (`edi`, `giti`, `env-source`,
      `cargo-rustdoc-fmt`, `rust-analyzer-mcp-server`) flatten both
      `r3bl_cmdr::LoggingCLIArgs` (`--enable-logging`, `--log-file <PATH>` with
      `requires = "enable_logging"`) and `r3bl_cmdr::AnalyticsCLIArgs` (`--no-analytics`)
      via `#[command(flatten)]` with zero custom short flags.
    - File-only opt-in logging keeps `stdout` and `stdin` completely uncorrupted for
      pipe/protocol binaries (`env-source`, `rust-analyzer-mcp-server`) and avoids
      spurious log files or `stderr` chatter when disabled.
    - Every binary's `verify_cli_schema()` test MUST invoke
      `r3bl_cmdr::assert_no_custom_short_flags(&cmd)` alongside `cmd.debug_assert()`.
2. **Fail Fast on Logging Initialization Errors (Never `.ok()`)**:
    - Call `try_initialize_logging_global(...)` immediately after parsing CLI args.
    - On `Err(error)`, immediately return
      `report_unrecoverable_error(env!("CARGO_BIN_NAME"), Some(R3BL_OPEN_CORE_ISSUES_URL), error)`
      (`ExitCode::FAILURE`) before entering the TUI or spawning background tasks. Never
      swallow init errors with `.ok()`.
    - When logging is disabled (`LevelFilter::OFF`), `try_initialize_logging_global`
      early-returns `Ok(GlobalLogFileGuard)` without touching the filesystem or spawning
      threads.
3. **Hold `_log_guard` Across Error Reporting**:
    - Keep `let _log_guard = ...` on `main()` / `main_impl()`'s stack until **after** any
      `report_unrecoverable_error(...)` call returns so the `tracing::error!` recorded by
      `report_unrecoverable_error` flushes to the log file on drop.
4. **Emit Structured Lifecycle Events**:
    - Emit `Start logging...` (with `cli_arg = ?cli_arg`) right after init and
      `Stop logging...` right before returning `exit_code`, each preceded by
      `// % is Display, ? is Debug.`.
    - Disable analytics when `cli_arg.analytics_args.no_analytics` is set
      (`report_analytics::disable()`).

```rust
let cli_arg = CLIArg::parse();

// Start logging.
let res_log_guard =
    try_initialize_logging_global(cli_arg.logging_args.to_tracing_config());
let _log_guard = match res_log_guard {
    Ok(guard) => guard,
    Err(error) => {
        return report_unrecoverable_error(
            env!("CARGO_BIN_NAME"),
            Some(R3BL_OPEN_CORE_ISSUES_URL),
            error,
        );
    }
};
// % is Display, ? is Debug.
tracing::debug!(message = "Start logging...", cli_arg = ?cli_arg);

// Check analytics reporting.
if cli_arg.analytics_args.no_analytics {
    report_analytics::disable();
}

let exit_code = match try_run(cli_arg) {
    Ok(code) => code,
    Err(error) => report_unrecoverable_error(
        env!("CARGO_BIN_NAME"),
        Some(R3BL_OPEN_CORE_ISSUES_URL),
        error,
    ),
};

// % is Display, ? is Debug.
tracing::debug!(message = "Stop logging...");

exit_code
```

## Related Skills

- `design-cli-args` - Mandatory `clap` CLI design rules (`LoggingCLIArgs`, `AnalyticsCLIArgs`, long-only flags, `global = true`)
