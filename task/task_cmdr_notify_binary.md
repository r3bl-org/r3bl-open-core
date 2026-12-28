Task: Add notify Binary to r3bl-cmdr

# Overview

Add a small, fast, zero-extra-dependency `notify` CLI binary (and reusable
`r3bl_cmdr::notify` library module) to `r3bl-cmdr` for sending desktop notifications
safely from shell scripts (`~/scripts`, `cron` jobs, `systemd --user` timers, `runuser`
hooks, SSH sessions, and cross-platform developer workflows). Before invoking an OS
notification backend, `notify` verifies that an active notification session/daemon is
available and exits cleanly (`0`) as a graceful no-op on headless or logged-out hosts so
`set -e` scripts never fail or stall.

This task delivers `notify` for inclusion in `r3bl-cmdr 0.0.27` (tracked as a prerequisite
step in Phase 4 of `task/task_release_0_8_0_plan.md`).

# Direction & Guardrails

## Architectural Direction & Ownership

- **Stage inside `cmdr` only**: Keep all library and binary code under `cmdr/src/notify/`
  and `cmdr/src/bin/notify.rs`, following the Staging & Graduation model in
  `task/prd_cmdr_core_utilities.md`. This leaves `r3bl_tui 0.8.0` (Phase 3 of the v0.8.0
  release wave) completely untouched.
- **Zero new crate dependencies**: Dispatch natively via `std::process::Command` behind
  `#[cfg(target_os = ...)]`, matching `env-source`'s lightweight design and keeping
  `docs.rs` 3-target builds (`linux`, `macos`, `windows`) and `/test-cross-platform` fast
  and clean.

```text
  notify --title "..." [--message "..."] [--urgency ...] [--expire-time MS] [--timeout-ms MS]
                                       │
                                       ▼
                ┌──────────────────────────────────────────────┐
                │          Desktop Session Detection           │
                │  Linux:   bus -> NameHasOwner(Notifications) │
                │           (fallback: env / loginctl user)    │
                │  macOS:   launchctl managername == Aqua      │
                │  Windows: interactive desktop session        │
                └───────────────────┬───────────────┬──────────┘
                                    │               │
                     active         │               │ unavailable / missing tool
                                    ▼               ▼
             ┌────────────────────────────┐   ┌─────────────────────┐
             │ OS Dispatch (bounded wait) │   │ Ok(Skipped(reason)) │
             │ Linux: notify-send (<=2s)  │   │ -> exit 0 (no-op)   │
             │ macOS: osascript (argv)    │   └─────────────────────┘
             │ Win:   PowerShell WinRT    │
             └────────────────────────────┘
```

## Why Naive Linux Signals Lie (Document in `cmdr/src/notify/` Rustdoc)

Document these four real-world Linux failure modes directly in `cmdr/src/notify/`
module-level rustdoc so future contributors never regress onto unreliable heuristics:

| Naive Signal                     | Failure Mode                                     | Root Cause                                                                                                                                                                                                                                                                                                           |
| :------------------------------- | :----------------------------------------------- | :------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **`$DISPLAY`**                   | **False negative** on Wayland                    | Modern Wayland environments (and Fish configs that unset empty `DISPLAY` for GPGME compatibility) leave `$DISPLAY` unset; timers and hooks never inherit it.                                                                                                                                                         |
| **`$WAYLAND_DISPLAY`**           | **False negative** in timers & hooks             | Unset inside `systemd --user` timers, `cron`, and `runuser` system hooks even when the user is actively logged into KDE Plasma or GNOME.                                                                                                                                                                             |
| **`/run/user/<uid>/bus` exists** | **False positive** with `loginctl enable-linger` | With lingering enabled (kept intentionally for fast SSH and 24/7 user timers), `/run/user/<uid>/bus` remains alive while logged out at `plasmalogin`/SDDM/GDM or on headless servers. Calling `notify-send` against it triggers D-Bus service activation with no GUI daemon to answer, stalling 9–25s until timeout. |
| **`pgrep -x plasmashell`**       | **False negative** on non-KDE DEs                | Hardcoded to KDE Plasma; fails on GNOME, Sway (`dunst`), Hyprland (`mako`/`swaync`), XFCE (`xfce4-notifyd`), Cosmic, etc.                                                                                                                                                                                            |

## Platform Backends & Session Detection

> **Empirical Verification Mandate**: Every Linux, macOS, and Windows session-detection
> assumption below MUST be rigorously tested on real environments during implementation
> (desktop terminal, stripped-env shell simulating `systemd`/`runuser`, logged-out greeter
> / headless linger host where `/run/user/<uid>/bus` exists, locked desktop screen, and
> hung child-process timeout) before asserting final behavior in code or docs.

- **Linux (`#[cfg(target_os = "linux")]`)**:
    1. **Resolve session bus**: Use `DBUS_SESSION_BUS_ADDRESS` if non-empty in the
       environment; otherwise synthesize `unix:path=/run/user/<uid>/bus` iff that Unix
       socket exists (also setting `XDG_RUNTIME_DIR=/run/user/<uid>` when unset and the
       directory exists). If neither exists, skip cleanly (`Ok(Skipped)`, exit `0`).
    2. **Primary truth probe (`NameHasOwner`)**: Query D-Bus via `busctl --user call`
       (`org.freedesktop.DBus.NameHasOwner` for `"org.freedesktop.Notifications"`) using
       the resolved bus env and a bounded timeout. `NameHasOwner` is a read-only in-memory
       lookup (~2–3 ms) that never triggers D-Bus activation, works DE-agnostically across
       KDE/GNOME/Hyprland/Sway/XFCE, returns `false` when logged out at a greeter or on
       headless linger hosts, and remains `true` while a KDE screen is locked.
    3. **Fallback when `busctl` is unavailable** (e.g., non-systemd distros or minimal
       containers): Fall back to checking `WAYLAND_DISPLAY` / `DISPLAY` in the process
       environment, or querying `loginctl` for the current UID requiring `Class=user`
       (rejecting `greeter`, `manager`, and `background`), `Type=wayland|x11` (rejecting
       `tty`), and `State=active`.
    4. **Dispatch via `notify-send` with bounded timeout**: Invoke `notify-send` passing
       `--urgency`, optional `--expire-time` (explicitly preserving `Some(0)` as
       `--expire-time=0` for KDE Plasma 6 persistent notifications vs. `None` omitting the
       flag), `--icon`, `--app-name`, title, and optional message, with the resolved D-Bus
       environment. Enforce a bounded wait timeout directly in Rust (default `2000ms`,
       overridable via `--timeout-ms`), killing and reaping the child process if D-Bus
       wedges. If `notify-send` is missing from `PATH`, return a skipped outcome (exit
       `0`).
- **macOS (`#[cfg(target_os = "macos")]`)**:
    1. Check for an active GUI session via `launchctl managername` returning `Aqua`.
    2. Dispatch via built-in `/usr/bin/osascript`, passing title and message through
       `on run argv` arguments (never string interpolation) so quotes, backslashes, and
       newlines cannot break AppleScript or inject code, with the bounded wait timeout.
    3. Accept and gracefully ignore Linux-only flags (`--urgency`, `--expire-time`,
       `--icon`, `--app-name`), documenting platform notes in `--help` and rustdoc.
- **Windows (`#[cfg(target_os = "windows")]`)**:
    1. Check for an interactive desktop session (skipping non-interactive `Services` /
       headless sessions).
    2. Dispatch via built-in `powershell.exe` invoking WinRT
       `Windows.UI.Notifications.ToastNotificationManager`, passing title and message
       safely via environment variables or arguments with XML entity escaping (never raw
       string interpolation into PowerShell code), with a suitable bounded wait timeout.
    3. Accept and gracefully ignore Linux-only flags (`--urgency`, `--expire-time`,
       `--icon`, `--app-name`).
- **Other targets (`#[cfg(not(any(linux, macos, windows)))]`)**: Compile cleanly and
  return an unsupported-platform skipped outcome (exit `0`).

## CLI, Error & Code Standards

- **Long-only named CLI flags (`design-cli-args`)**: Mirror `env-source`'s explicit
  named-flag ergonomics (`--title`, `--message`, `--urgency`, `--expire-time`, `--icon`,
  `--app-name`, `--timeout-ms`), flatten `LoggingCLIArgs` and `AnalyticsCLIArgs`, forbid
  custom short flags (enforced via `assert_no_custom_short_flags(&cmd)` in
  `verify_cli_schema()`), and keep `clap` adapter types (`CLIArg`, `UrgencyCLIValue`)
  separate from domain types with plain-text `ValueEnum` help docs.
- **Fast synchronous entry point (`write-structured-tracing`)**: Mirror
  `cmdr/src/bin/env-source.rs` — use `run_in_main_with_safe_stack!(sync => main_impl())`
  with zero Tokio/network startup overhead, fail fast on logging initialization errors via
  `report_unrecoverable_error`, hold `_log_guard` across exit, disable analytics when
  `--no-analytics` is set, and emit structured `Start logging...` / `Stop logging...`
  events.
- **Type-safe domain & error design (`design-philosophy`, `design-errors`)**:
    - Use self-documenting domain enums instead of `bool` soup (session status, urgency,
      and a structured outcome distinguishing sent vs. skipped with skip reason).
    - Reserve the concrete typed `NotifyError` (`thiserror::Error` + `miette::Diagnostic`,
      explicit `#[source]`, zero `#[from]`) for genuine backend spawn or execution
      failures; headless/missing-tool skips are `Ok` outcomes exiting `0`.
    - No raw `as` numeric casts; clean top-level imports; progressive-disclosure layout
      (`organize-file`, `organize-modules`).
- **Real-code tests with zero GUI toast spam**:
    - Deterministic cross-platform unit tests for CLI schema, adapter conversions,
      `busctl` `NameHasOwner` response parsing, Linux env + `loginctl` `Class=user`
      parsing, macOS/Windows session classification, XML escaping, `--expire-time 0` vs.
      omitted handling, and backend command argument construction.
    - Real subprocess tests using `r3bl_tui::TempDir` and executable stub binaries to
      verify argv forwarding, injected D-Bus environment variables, missing-binary skips,
      bounded timeout kill/reap behavior on a hanging stub, and non-zero exit error
      propagation without firing real desktop notifications during `cargo test` or
      `/test-cross-platform`.

## Explicit Non-Goals (v1)

- No `notify-rust`, `zbus`, Objective-C, or WinRT Rust crate dependencies.
- No GNOME `gdbus` + `CloseNotification` background auto-dismiss timer workaround in v1
  (rely directly on `notify-send`; revisit only if GNOME `--expire-time` enforcement is
  needed later).
- No self-upgrade checks or network analytics calls (consistent with `env-source`).

## Candidate Modules & Touchpoints

- New library module: `cmdr/src/notify/` (`mod.rs`, `clap_config.rs`, domain/error types,
  session detection, platform backends, bounded child wait helper).
- New binary entry point: `cmdr/src/bin/notify.rs`.
- Crate wiring: `cmdr/Cargo.toml`, `cmdr/src/lib.rs`, `cmdr/src/common/constants.rs`,
  `cmdr/src/global_constants.rs`, `cmdr/src/common/logging_cli_args.rs`,
  `cmdr/src/analytics_client/analytics_cli_arg.rs`.
- Workspace scripts & docs: `run.fish`, `cmdr/systemd-nspawn/install.bash`,
  `cmdr/systemd-nspawn/README.md`, `cmdr/README.md`, `README.md`, `CHANGELOG.md`,
  `docs/release-notes/r3bl-cmdr/v0_0_27.md`, `docs/release-guide.md`.
- User scripts cutover (Phase 3, outside this repo):
  `~/scripts/fish/core/06-environment.fish`,
  `~/scripts/local-backup-restore/fresh-install/auto-fixes/fix-usr-local-bin-symlinks.fish`,
  `~/scripts/laptop-dock-hooks/config.sh`,
  `~/scripts/systemd-hooks/systemd-recurring-task.fish`,
  `~/scripts/fish/commands/utils/environment/env-save.fish`,
  `~/scripts/fish/commands/rclone/rclone-probe.fish`,
  `~/scripts/desktop/intel-gpu-health-check.fish`, and
  `~/scripts/systemd-hooks/upgrades/system/manage-extra-repos.fish`.

# Implementation Plan

## Phase 1: Core `notify` Module & Binary

- [ ] Register binary metadata and wiring: add `[[bin]] name = "notify"` to
      `cmdr/Cargo.toml`, add `bin_names::NOTIFY` / `bin_emojis::NOTIFY` (`🔔`) and update
      `get_bin_emoji` in `cmdr/src/common/constants.rs`, add `DEBUG_NOTIFY` to
      `cmdr/src/global_constants.rs`, and attach `pub mod notify;` in `cmdr/src/lib.rs`.
- [ ] Implement `cmdr/src/notify/clap_config.rs` with named long-only flags (`--title`,
      `--message`, `--urgency`, `--expire-time`, `--icon`, `--app-name`, `--timeout-ms`),
      flattened `LoggingCLIArgs` and `AnalyticsCLIArgs`, `UrgencyCLIValue` adapter, and
      `verify_cli_schema()` (`assert_no_custom_short_flags`) plus parsing/conversion unit
      tests.
- [ ] Implement domain types, `NotifyError`, bounded child-process timeout helper, and
      session detection + OS dispatch backends under `cmdr/src/notify/` (Linux D-Bus bus
      resolution + `NameHasOwner("org.freedesktop.Notifications")` primary probe +
      env/`loginctl` `Class=user` fallback + `notify-send` preserving `--expire-time=0`;
      macOS `launchctl` Aqua check + `osascript`; Windows interactive session check +
      `powershell.exe` WinRT toast; graceful no-op fallback on other targets). Document
      the four lying Linux signals directly in `cmdr/src/notify/` module rustdoc.
- [ ] Implement `cmdr/src/bin/notify.rs` synchronous entry point following `env-source.rs`
      (`run_in_main_with_safe_stack!`, fail-fast logging init, `_log_guard` lifetime,
      analytics opt-out, and `report_unrecoverable_error`).
- [ ] Add deterministic unit tests (session detection, `busctl` `NameHasOwner` parsing,
      `loginctl` `Class=user` parsing, XML escaping, `--expire-time 0` vs. omitted,
      command argument builders) and real-subprocess stub tests (`TempDir` including hung
      child timeout enforcement) with zero GUI notification spam; verify with
      `./check.fish --quick`.
- [ ] **Mandatory manual review:** Verify every file added or modified in this phase for
      correct implementation and ensure no regressions.
    - [ ] `cmdr/Cargo.toml`
    - [ ] `cmdr/src/lib.rs`
    - [ ] `cmdr/src/common/constants.rs`
    - [ ] `cmdr/src/global_constants.rs`
    - [ ] `cmdr/src/notify/mod.rs`
    - [ ] `cmdr/src/notify/clap_config.rs`
    - [ ] `cmdr/src/bin/notify.rs`
    - [ ] _(Add exact additional submodule files created under `cmdr/src/notify/` during
          implementation)_

## Phase 2: Empirical Verification, Workspace Scripts & Release Integration

- [ ] Update `run.fish` (`install-cmdr`, `binaries`), `cmdr/systemd-nspawn/install.bash`
      (`notify --version`), and `cmdr/systemd-nspawn/README.md` to include `notify`.
- [ ] Update `cmdr/Cargo.toml` package description, `cmdr/src/lib.rs` (overview bullet and
      `# Run notify binary target` section), `cmdr/src/common/logging_cli_args.rs`,
      `cmdr/src/analytics_client/analytics_cli_arg.rs`, and regenerate `cmdr/README.md`
      via `cargo readme`.
- [ ] Update root `README.md`, `CHANGELOG.md` (`r3bl-cmdr` `v0.0.27`),
      `docs/release-notes/r3bl-cmdr/v0_0_27.md` (add `notify` intro bullet and
      `### New Tool: notify` section), and `docs/release-guide.md`.
- [ ] Run full automated validation (`./check.fish --fmt`, `--clippy`, `--quick-doc`,
      `--test`, `cargo test --doc -q`, and `/test-cross-platform` across Linux, macOS, and
      Windows).
- [ ] **Rigorous live empirical verification** (confirm every assertion experimentally;
      adjust code/docs if any real-world edge case diverges):
    - Logged-in Wayland KDE desktop terminal (`DISPLAY` unset, `WAYLAND_DISPLAY` set) →
      `NameHasOwner` returns `true`, toast appears, `--expire-time 0 --urgency critical`
      pins persistently.
    - Stripped-env shell (`env -i HOME=$HOME USER=$USER PATH=...`) simulating
      `systemd`/`cron`/`runuser` while logged in → resolves `/run/user/<uid>/bus`,
      `NameHasOwner` returns `true`, toast appears.
    - Logged-out greeter or headless linger host (`nas.local` where `/run/user/<uid>/bus`
      exists but no notification daemon runs) → `NameHasOwner` returns `false` in `<50ms`,
      exits `0` with zero hang.
    - Locked KDE screen → `NameHasOwner` returns `true`, critical/persistent notification
      queues cleanly.
    - Simulated missing `notify-send` / restricted sandbox → skips cleanly with exit `0`
      and structured `--enable-logging` diagnostic.
- [ ] **Mandatory manual review:** Verify every file modified in this phase for correct
      implementation, docs, and release-note accuracy.
    - [ ] `run.fish`
    - [ ] `cmdr/systemd-nspawn/install.bash`
    - [ ] `cmdr/systemd-nspawn/README.md`
    - [ ] `cmdr/Cargo.toml`
    - [ ] `cmdr/src/lib.rs`
    - [ ] `cmdr/README.md`
    - [ ] `cmdr/src/common/logging_cli_args.rs`
    - [ ] `cmdr/src/analytics_client/analytics_cli_arg.rs`
    - [ ] `README.md`
    - [ ] `CHANGELOG.md`
    - [ ] `docs/release-notes/r3bl-cmdr/v0_0_27.md`
    - [ ] `docs/release-guide.md`

## Phase 3: Fleet `~/scripts` Cutover (Post-Install)

Execute after `notify` is built/installed (`cargo install --path cmdr --force` /
`r3bl-cmdr 0.0.27`), updating user scripts in `~/scripts` to adopt `notify` and centralize
`/usr/local/bin` symlinks.

- [x] Move the `~/.cargo/bin` `PATH` setup above `command -v env-source` in
      `~/scripts/fish/core/06-environment.fish` so clean login/non-interactive Fish shells
      always resolve `env-source`. _(Verified via `env -i PATH=/usr/bin:/bin fish`:
      resolves `/home/nazmul/.cargo/bin/env-source` and loads `~/.profile`.)_
- [ ] Add `notify` and `env-source` to
      `~/scripts/local-backup-restore/fresh-install/auto-fixes/fix-usr-local-bin-symlinks.fish`
      so minimal-`PATH` callers (`runuser`, NetworkManager, `cron`, GUI apps) resolve them
      through a single managed control point.
- [ ] Replace the ~30-line manual `DBUS_SESSION_BUS_ADDRESS` + `pgrep -x plasmashell` +
      `timeout 2 notify-send` boilerplate in `~/scripts/laptop-dock-hooks/config.sh` with
      a single `notify` call (keeping a defensive `PATH` fallback for `~/.cargo/bin`).
- [ ] Replace raw `notify-send` calls (currently unguarded against logged-out linger) with
      `notify` across `~/scripts/systemd-hooks/systemd-recurring-task.fish`,
      `~/scripts/fish/commands/utils/environment/env-save.fish`,
      `~/scripts/fish/commands/rclone/rclone-probe.fish`,
      `~/scripts/desktop/intel-gpu-health-check.fish`, and
      `~/scripts/systemd-hooks/upgrades/system/manage-extra-repos.fish`.
- [ ] **Mandatory manual review:** Verify every script modified in `~/scripts` and confirm
      end-to-end dock/timer/interactive notification behavior.
    - [ ] `~/scripts/fish/core/06-environment.fish`
    - [ ] `~/scripts/local-backup-restore/fresh-install/auto-fixes/fix-usr-local-bin-symlinks.fish`
    - [ ] `~/scripts/laptop-dock-hooks/config.sh`
    - [ ] `~/scripts/systemd-hooks/systemd-recurring-task.fish`
    - [ ] `~/scripts/fish/commands/utils/environment/env-save.fish`
    - [ ] `~/scripts/fish/commands/rclone/rclone-probe.fish`
    - [ ] `~/scripts/desktop/intel-gpu-health-check.fish`
    - [ ] `~/scripts/systemd-hooks/upgrades/system/manage-extra-repos.fish`
