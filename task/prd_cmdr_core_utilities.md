PRD: r3bl-cmdr Core Utilities & Script Engine Staging

# Overview

This PRD defines the staging and graduation architecture for adding open-source system and
developer CLI utilities to **`r3bl-cmdr`** (building on the already published
`env-source`, `edi`, and `giti` binaries) backed by the shared scripting engine in
**`r3bl_tui::script`**.

## Roadmap Summary

- **Already published (`r3bl-cmdr`):**
    - `edi`: TUI Markdown editor
    - `giti`: interactive Git CLI
    - `env-source`: cross-platform shell environment loader
- **Planned / to be built (`r3bl-cmdr`):**
    - `compress`, `decompress`: Pilot A (Zstandard / gzip / xz / bzip2 archive tools)
    - `pkg-translate`: cross-distro package name translation
    - `rclone`: typed rclone sync wrapper
    - `nfs-manager`: interactive NFS mount manager TUI

## Architectural Alignment

Open-source utilities in ROC are organized into two layers:

- **Open Source Utilities (`r3bl-cmdr`)**:
    - Core CLI utilities: `env-source`, `compress`, `decompress`, `pkg-translate`,
      `rclone`.
    - Interactive TUI apps: `edi`, `giti`, `nfs-manager`.
- **Open Source Library (`r3bl_tui`)**:
    - Framework, input/rendering pipeline, PTY engine, and reusable `r3bl_tui::script`
      primitives.

```text
┌─────────────────────────────────────────────────────────────┐
│                 Open Source Utilities: ROC                  │
│  • r3bl-cmdr:                                               │
│    - Core Utils: env-source, compress, decompress,          │
│                  pkg-translate, rclone                      │
│    - Interactive Apps: edi, giti, nfs-manager               │
└──────────────────────────────┬──────────────────────────────┘
                               │ uses
                               ▼
┌─────────────────────────────────────────────────────────────┐
│                  Open Source Library: ROC                   │
│  • r3bl_tui (rendering, terminal I/O, PTY, TUI components)  │
│  • r3bl_tui::script (process execution, compression engine, │
│                      git operations, package manager utils) │
└─────────────────────────────────────────────────────────────┘
```

---

# Vision

## Motivation

- Replace fragile, platform-specific shell scripts (compression, environment loading,
  package lookup, sync wrappers) with fast, type-safe, cross-platform Rust binaries.
- Validate cross-distro behavior cleanly in `systemd-nspawn` containers.

## Target State

- **No separate `coreutils` crate**: `r3bl-cmdr` is the single home for all open-source
  developer CLI tools and TUI apps built on `r3bl_tui`.
- **Core Engine in `r3bl_tui::script`**: Foundational logic (command running, package
  management, git ops, fs ops, compression) resides in `r3bl_tui::script`.
- **Binaries in `r3bl-cmdr/src/bin/`**:
    - Existing: `edi` (markdown editor), `giti` (interactive git), `env-source`
      (cross-platform shell environment loader).
    - Core utilities: `compress`, `decompress`, `pkg-translate`, `rclone`, `nfs-manager`.
- **Staging & Graduation**: New functionality iterates in `r3bl_cmdr` library modules
  first; once stable and generic, it graduates into `r3bl_tui::script`.

---

# Migration Philosophy: Rolling Release Model

Inspired by Arch Linux's rolling release approach:

- **Continuous delivery**: Each Rust binary is deployed as soon as it's validated.
- **Wrapper-based handoff**: Fish functions delegate to the Rust binary when available via
  PATH or explicit executable checks.
- **Aggressive cleanup**: Once a Rust binary is validated, delete the procedural Fish
  implementation.
- **Incremental value**: Backups and shell scripts immediately benefit from Rust speed and
  type safety without waiting for full migration.

---

# CLI Utilities Architecture

## 1. `compress` & `decompress` (Pilot A)

- **Goal**: Fast, memory-safe compression and decompression replacing Fish `compress` and
  `decompress` functions.
- **Formats**: Zstandard (`.tar.zst`), Gzip (`.tar.gz`), XZ (`.tar.xz`), Bzip2
  (`.tar.bz2`).
- **Engine**: Implemented in `r3bl_tui::script::compression`.
- **User Experience**: Employs `r3bl_tui` rendering for modern progress spinners,
  cancel-handling (`Ctrl+C`), and interactive format selection if arguments are omitted.
- **Immediate Value**: Used across backup routines, local scripts, and directory bundling.

## 2. Configuration & Discovery

- **Config Directory**: `~/.config/r3bl-cmdr/`.
- **Format**: JSONC (JSON with comments) for human readability.
- **Discovery Order**:
    1. `--config <path>` (Explicit CLI override).
    2. `~/.config/r3bl-cmdr/<tool>.jsonc` (User configuration).
    3. Static compiled-in defaults.

---

# Fish Integration Pattern

Fish functions take precedence over PATH executables. The wrapper pattern enables seamless
delegation:

```fish
function compress --argument-names archiveFilepath --argument-names rootFolder --argument-names subfolderToCompress
    # Delegate to Rust binary if available
    if command -q compress
        command compress $argv
        return $status
    end

    # Legacy Fish implementation fallback during transition
    # (Deleted once Rust binary is verified)
end
```

---

# Implementation Plan

## Phase 1: Core Compression Primitives in `r3bl_tui::script`

- [ ] Add `r3bl_tui::script::compression` module supporting Zstandard and tar archives.
- [ ] Implement stream-based compression and decompression with progress reporting.
- [ ] Support cancellation via `tokio::select!` / `cancellation_token`.

## Phase 2: `compress` and `decompress` Binaries in `r3bl-cmdr`

- [ ] Add `[[bin]]` entries for `compress` and `decompress` in `cmdr/Cargo.toml`.
- [ ] Implement CLI argument parsing with `clap` (derive).
- [ ] Connect `r3bl_tui` interactive spinners and progress bars.
- [ ] Add interactive format/tier picker when invoked without arguments.

## Phase 3: Verification & Integration

- [ ] Verify compression and round-trip extraction across multi-gigabyte directories.
- [ ] Benchmark against system `tar` + `zstd`.
- [ ] Document shell wrapper delegation examples (Fish / POSIX sh).
- [ ] Verify test suite passes across Linux, macOS, and Windows.
