#!/usr/bin/env fish

# fish docs
# - getting started: https://developerlife.com/2021/01/19/fish-scripting-manual/
# - language fundamentals: https://fishshell.com/docs/current/language.html
#     - strings: https://fishshell.com/docs/current/language.html#quotes
#     - functions: https://fishshell.com/docs/current/language.html#functions
#     - variables: https://fishshell.com/docs/current/language.html#variables
# - built-in command reference: https://fishshell.com/docs/current/commands.html
#     - count: https://fishshell.com/docs/current/cmds/count.html
#     - string: https://fishshell.com/docs/current/cmds/string.html
#     - test: https://fishshell.com/docs/current/cmds/test.html
# - mental model
#     - coming from bash: https://fishshell.com/docs/current/fish_for_bash_users.html
#     - thinking in fish: https://fishshell.com/docs/current/tutorial.html

source (dirname (status --current-filename))/script_lib.fish

# Make sure to keep this in sync with `Cargo.toml` workspace members.
set workspace_folders (get_cargo_projects)

# Main entry point for the script.
function main
    set num_args (count $argv)

    if test $num_args -eq 0
        print-help all
        return
    end

    # Purge any project-related zombie processes from previous sessions
    # before running any commands.
    purge_zombie_processes

    # Ensure target symlink and backing store exist before running any workspace commands.
    set -l repo_root (cd (dirname (status --current-filename)) && pwd)
    $repo_root/check.fish --ensure-target >/dev/null 2>&1

    set command $argv[1]

    switch $command
        case all
            all
        case build
            build
        case build-full
            build-full
        case clean
            clean
        case install-cargo-tools
            install-cargo-tools
        case test
            test_workspace
        case cov coverage
            coverage $argv[2..-1]
        case test-watch
            if test (count $argv) -gt 1
                test-watch $argv[2]
            else
                echo "Error: test-watch requires a test pattern"
                echo "Usage: fish run.fish test-watch <pattern>"
            end
        case clippy-watch
            clippy-watch
        case check-watch
            check-watch
        case docs
            docs
        case check
            check
        case check-windows-build
            check-windows-build
        case clippy
            clippy
        case clippy-pedantic
            clippy-pedantic
        case rustfmt
            rustfmt
        case rustdoc-fmt
            rustdoc-fmt
        case upgrade-deps
            upgrade-deps
        case update-cargo-tools
            update-cargo-tools
        case serve-docs
            serve-docs
        case audit-deps
            audit-deps
        case toolchain-update
            toolchain-update
        case toolchain-sync
            toolchain-sync
        case toolchain-remove
            toolchain-remove
        case toolchain-validate
            toolchain-validate
        case toolchain-validate-complete
            toolchain-validate-complete
        case check-full
            check-full
        case check-full-watch
            check-full-watch
        case check-full-watch-test
            check-full-watch-test
        case check-full-watch-doc
            check-full-watch-doc
        case unmaintained-deps
            unmaintained-deps
        case cloc
            cloc
        case help --help -h
            print-help all
            # TUI-specific commands
        case examples
            examples $argv[2..-1]
        case examples-flamegraph-svg
            examples-flamegraph-svg
        case examples-flamegraph-fold
            # Check for --benchmark flag
            if test (count $argv) -gt 1; and test "$argv[2]" = "--benchmark"
                examples-flamegraph-fold --benchmark
            else
                examples-flamegraph-fold
            end
        case bench
            bench
            # cmdr-specific commands
        case binaries
            binaries
        case install-all
            install-all
        case install-cmdr
            install-cmdr
        case install-build-infra
            install-build-infra
        case install-rust-analyzer-mcp-server
            install-rust-analyzer-mcp-server
        case test-cmdr-install-on-all-linux-distros
            test-cmdr-install-on-all-linux-distros
            # Unified commands
        case log
            log
        case dev-dashboard
            dev-dashboard
        case '*'
            echo "Unknown command: "(set_color red --bold)"$command"(set_color normal)
    end
end

# Prints help for the script.
# - If "all" is passed in, prints help for all commands.
# - Otherwise, prints help for the specified command.
function print-help
    set command $argv[1]

    # Initialize colors safely so text is never dropped in non-TTY or TERM=dumb environments.
    set -l c_reset ""
    set -l c_magenta ""
    set -l c_green_bold ""
    set -l c_blue_bold ""
    set -l c_cyan ""
    set -l c_green ""
    set -l c_blue ""
    set -l c_red ""

    set -l tmp (set_color normal 2>/dev/null); if test (count $tmp) -gt 0; set c_reset $tmp; end
    set -l tmp (set_color magenta --bold 2>/dev/null); if test (count $tmp) -gt 0; set c_magenta $tmp; end
    set -l tmp (set_color green --bold 2>/dev/null); if test (count $tmp) -gt 0; set c_green_bold $tmp; end
    set -l tmp (set_color blue --bold 2>/dev/null); if test (count $tmp) -gt 0; set c_blue_bold $tmp; end
    set -l tmp (set_color cyan --bold 2>/dev/null); if test (count $tmp) -gt 0; set c_cyan $tmp; end
    set -l tmp (set_color green 2>/dev/null); if test (count $tmp) -gt 0; set c_green $tmp; end
    set -l tmp (set_color blue 2>/dev/null); if test (count $tmp) -gt 0; set c_blue $tmp; end
    set -l tmp (set_color red --bold 2>/dev/null); if test (count $tmp) -gt 0; set c_red $tmp; end

    if test "$command" = all
        echo "Usage: "$c_magenta"run"$c_reset" "$c_green_bold"<command>"$c_reset" "$c_blue_bold"[args]"$c_reset
        echo ""
        echo $c_cyan"Workspace-wide commands:"$c_reset
        echo "    "$c_green"all"$c_reset"                  Run all major checks"
        echo "    "$c_green"build"$c_reset"                Build entire workspace"
        echo "    "$c_green"build-full"$c_reset"           Full build with clean and update"
        echo "    "$c_green"clean"$c_reset"                Clean entire workspace"
        echo "    "$c_green"test"$c_reset"                 Test entire workspace"
        echo "    "$c_green"cov"$c_reset" "$c_blue"<pkg> [test] [file] [--html]"$c_reset"  Targeted code coverage (cargo-llvm-cov)"
        echo "    "$c_green"check"$c_reset"                Check all workspaces"
        echo "    "$c_green"check-windows-build"$c_reset"  Verify Windows cross-compilation (cfg gates)"
        echo "    "$c_green"check-full"$c_reset"           Run comprehensive checks (tests, docs, toolchain)"
        echo "    "$c_green"clippy"$c_reset"               Run clippy on all workspaces"
        echo "    "$c_green"clippy-pedantic"$c_reset"      Run clippy with pedantic lints"
        echo "    "$c_green"docs"$c_reset"                 Generate docs for all"
        echo "    "$c_green"serve-docs"$c_reset"           Serve documentation"
        echo "    "$c_green"rustfmt"$c_reset"              Format all code"
        echo "    "$c_green"rustdoc-fmt"$c_reset"          Format rustdoc comments"
        echo "    "$c_green"install-cargo-tools"$c_reset"  Install all dev tools (crates.io + local source)"
        echo "    "$c_green"upgrade-deps"$c_reset"         Upgrade dependencies"
        echo "    "$c_green"update-cargo-tools"$c_reset"   Update all tools (crates.io + rebuild local source)"
        echo "    "$c_green"audit-deps"$c_reset"           Security audit"
        echo "    "$c_green"unmaintained-deps"$c_reset"    Check for unmaintained deps"
        echo "    "$c_green"cloc"$c_reset"                 Count lines of code (cargo-warloc)"
        echo "    "$c_green"toolchain-update"$c_reset"     Update Rust to month-old nightly"
        echo "    "$c_green"toolchain-sync"$c_reset"       Sync environment to rust-toolchain.toml"
        echo "    "$c_green"toolchain-validate"$c_reset"   Quick toolchain validation (components only)"
        echo "    "$c_green"toolchain-validate-complete"$c_reset"  Complete toolchain validation (full build+test)"
        echo "    "$c_green"toolchain-remove"$c_reset"     Remove ALL toolchains (testing)"
        echo ""
        echo $c_cyan"Watch commands:"$c_reset
        echo "    "$c_green"test-watch"$c_reset" "$c_blue"[pattern]"$c_reset"  Watch files, run specific test"
        echo "    "$c_green"clippy-watch"$c_reset"          Watch files, run clippy"
        echo "    "$c_green"check-watch"$c_reset"           Watch files, run cargo check"
        echo "    "$c_green"check-full-watch"$c_reset"      Watch files, run all checks (tests, doctests, docs)"
        echo "    "$c_green"check-full-watch-test"$c_reset" Watch files, run tests and doctests"
        echo "    "$c_green"check-full-watch-doc"$c_reset"  Watch files, run doc build only"
        echo ""
        echo $c_cyan"TUI-specific commands:"$c_reset
        echo "    "$c_green"examples"$c_reset" "$c_blue"[--release] [--no-log]"$c_reset"        Run TUI examples"
        echo "    "$c_green"examples-flamegraph-svg"$c_reset"                Generate SVG flamegraph"
        echo "    "$c_green"examples-flamegraph-fold"$c_reset" "$c_blue"[--benchmark]"$c_reset" Generate perf-folded (use --benchmark for reproducible profiling)"
        echo "    "$c_green"bench"$c_reset"                                  Run benchmarks"
        echo ""
        echo $c_cyan"Local source package commands:"$c_reset
        echo "    "$c_green"install-all"$c_reset"          Install all workspace binaries (cmdr, build-infra, rust-analyzer-mcp-server) from source"
        echo "    "$c_green"install-cmdr"$c_reset"         Install cmdr binaries (edi, giti, env-source) from source"
        echo "    "$c_green"install-build-infra"$c_reset"  Install build-infra tools (cargo-rustdoc-fmt) from source"
        echo "    "$c_green"install-rust-analyzer-mcp-server"$c_reset" Install rust-analyzer MCP server from source"
        echo ""
        echo $c_cyan"cmdr-specific commands:"$c_reset
        echo "    "$c_green"binaries"$c_reset"             Run edi, giti, or env-source"
        echo "    "$c_green"test-cmdr-install-on-all-linux-distros"$c_reset
        echo "                             Test install on Ubuntu/Fedora/Arch (Linux only)"
        echo ""
        echo $c_cyan"Development Session Commands:"$c_reset
        echo "    "$c_green"dev-dashboard"$c_reset"        Start 2-pane tmux development dashboard"
        echo ""
        echo $c_cyan"Other commands:"$c_reset
        echo "    "$c_green"log"$c_reset"                  Monitor /tmp/r3bl_tui/log.txt"
        echo "    "$c_green"help"$c_reset"                 Show this help"
    else
        echo "Unknown command: "$c_red"$command"$c_reset
    end
end

# Synchronizes local development files to a remote build server using rsync.
#
# Watch commands - using watch-files from script_lib.fish
function test-watch
    set pattern $argv[1]
    watch-files "cargo test $pattern -- --nocapture --test-threads=1"
end

function clippy-watch
    watch-files "cargo clippy --workspace --all-targets --all-features"
end

function check-watch
    watch-files "cargo check --workspace"
end

# Installs and configures all development tools needed for the workspace.
#
# This comprehensive installer sets up:
# 1. cargo-binstall for fast binary installation
# 2. Cargo tools for Rust development (bacon, flamegraph, etc.)
# 3. Local source packages (cmdr, build-infra, rust-analyzer-mcp-server)
# 4. Language servers and components (rust-analyzer, rust-src)
# 5. Cross-compilation target (x86_64-pc-windows-gnu)
#
# Features:
# - Cross-platform support (macOS, Linux)
# - Uses cargo-binstall for faster installations with fallback to cargo install --locked
# - Idempotent - safe to run multiple times
# - Uses shared utility functions from script_lib.fish
#
# Prerequisites:
# - bootstrap.sh must be run first to install Rust, Cargo, Fish, and OS dependencies
#
# Tools installed:
# - cargo-binstall: Fast binary installer
# - bacon: Background rust code checker
# - cargo-workspaces: Multi-crate workspace management
# - cargo-cache: Cargo cache management
# - cargo-outdated: Dependency version checker
# - cargo-edit: Upgrade dependency versions in Cargo.toml (`cargo upgrade`)
# - cargo-update: Update installed binaries
# - cargo-deny: Supply chain security auditing
# - cargo-unmaintained: Check for unmaintained dependencies
# - cargo-expand: Show macro expansions
# - cargo-readme: Generate README from doc comments
# - cargo-warloc: Count lines of code
# - flamegraph: Performance profiling visualization
# - inferno: Fast stack trace visualizer
# - lychee: Link checker for detecting URL rot in rustdoc comments
# - typos-lsp: Language server protocol for typos source-code spell checker
# - typos-cli: Source code spell checker CLI (typos)
# - cargo-llvm-cov: Source-based code coverage data generator
# - cmdr: CLI apps (edi, giti, env-source)
# - rust-analyzer: Language server component
# - rust-src: Rust standard library source component
# - llvm-tools: LLVM profiling and instrumentation tools
# - x86_64-pc-windows-gnu: Cross-compilation target for Windows verification
# - cargo-rustdoc-fmt: Rustdoc comment formatter (from build-infra)
# - rust-analyzer-mcp-server: MCP server for rust-analyzer (from rust-analyzer-mcp-server)
#
# Usage:
#   fish run.fish install-cargo-tools
function install-cargo-tools
    # Install cargo-binstall first for fast binary installation
    install_if_missing "cargo-binstall" "curl -L --proto '=https' --tlsv1.2 -sSf https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash"

    # Cargo tools - using cargo binstall with fallback to cargo install
    set cargo_tools \
        "bacon" \
        "cargo-workspaces" \
        "cargo-cache" \
        "cargo-outdated" \
        "cargo-edit" \
        "cargo-update" \
        "cargo-deny" \
        "cargo-unmaintained" \
        "cargo-expand" \
        "cargo-readme" \
        "cargo-warloc" \
        "flamegraph" \
        "inferno" \
        "lychee" \
        "typos-lsp" \
        "typos-cli" \
        "cargo-llvm-cov"

    for tool in $cargo_tools
        install_cargo_tool $tool
    end

    # Install local source packages (cmdr, build-infra, rust-analyzer-mcp-server)
    echo ""
    install-all

    # Rust components
    if not rustup component list --installed | grep -q rust-analyzer
        echo 'Installing rust-analyzer...'
        rustup component add rust-analyzer
    else
        echo '✓ rust-analyzer installed'
    end

    if not rustup component list --installed | grep -q rust-src
        echo 'Installing rust-src...'
        rustup component add rust-src
    else
        echo '✓ rust-src installed'
    end

    if not rustup component list --installed | grep -q llvm-tools
        echo 'Installing llvm-tools...'
        rustup component add llvm-tools
    else
        echo '✓ llvm-tools installed'
    end

    # Cross-compilation target for verifying platform-specific code
    install_windows_target
end

# Runs all major checks and tasks for the entire workspace.
#
# This is the main CI/CD command that ensures code quality and correctness.
# It performs a comprehensive suite of checks in the following order:
# 1. Installs/updates development tools
# 2. Builds all workspace projects
# 3. Runs all tests
# 4. Runs clippy linting with auto-fixes
# 5. Generates documentation
# 6. Audits dependencies for security vulnerabilities
# 7. Checks for unmaintained dependencies
# 8. Formats all code with rustfmt
#
# This command is ideal for:
# - Pre-commit checks
# - CI/CD pipelines
# - Ensuring code quality before PR submission
#
# Usage:
#   fish run.fish all
function all
    # Installs and runs all major checks and tools for the workspace.
    install-cargo-tools
    build
    test_workspace
    clippy
    docs
    audit-deps
    unmaintained-deps
    rustfmt
end

# https://github.com/trailofbits/cargo-unmaintained
# This is very slow to run.
function unmaintained-deps
    cargo unmaintained --color always --fail-fast --tree --verbose
end

# Counts lines of code in the workspace using cargo-warloc.
#
# This function provides a quick summary of code metrics for the entire
# workspace, including lines of code, comments, and blank lines.
#
# Features:
# - Fast line counting optimized for Rust projects
# - Breakdown by file type
# - Workspace-aware (respects Cargo.toml workspace members)
#
# Prerequisites:
# - cargo-warloc must be installed (via install-cargo-tools)
#
# Usage:
#   fish run.fish cloc
function cloc
    cargo warloc
end

# Updates Rust toolchain to a month-old nightly version and cleans up old toolchains.
#
# This function runs the rust-toolchain-update.fish script which automatically:
# - Updates rust-toolchain.toml to use a nightly version from 1 month ago
# - Installs the target toolchain if not already present
# - Installs rust-analyzer component (required by VSCode, RustRover, and cargo)
# - Removes all other nightly toolchains (keeping only stable + target nightly)
# - Performs aggressive cleanup to save disk space
#
# The strategy avoids instability issues with bleeding-edge nightly builds
# while still providing access to nightly features. The script is designed
# to run weekly via systemd timer for automated maintenance.
#
# Features:
# - Uses date from 1 month ago for stability
# - Validates rust-toolchain.toml before updating
# - Comprehensive logging to ~/Downloads/rust-toolchain-update.log
# - Disk usage reporting before/after cleanup
#
# Usage:
#   fish run.fish toolchain-update
function toolchain-update
    fish rust-toolchain-update.fish
end

# Syncs Rust environment to match the rust-toolchain.toml file.
#
# This function runs the rust-toolchain-sync-to-toml.fish script which:
# - Reads the channel value from rust-toolchain.toml (doesn't modify it)
# - Installs the exact toolchain specified in the TOML
# - Installs rust-analyzer and rust-src components automatically (required by IDEs and cargo)
# - Removes all other nightly toolchains (keeping only stable + target from TOML)
# - Performs aggressive cleanup to save disk space
#
# Use this when rust-toolchain.toml changes via git operations or manual edits
# and you need to install the specified toolchain with all required components.
# Also fixes IDE crashes caused by missing rust-analyzer.
#
# Features:
# - Respects existing rust-toolchain.toml value
# - Automatic component installation
# - Comprehensive logging to ~/Downloads/rust-toolchain-sync-to-toml.log
# - Disk usage reporting before/after cleanup
#
# Usage:
#   fish run.fish toolchain-sync
function toolchain-sync
    fish rust-toolchain-sync-to-toml.fish
end

# Removes ALL Rust toolchains for testing upgrade progress display.
#
# ⚠️ WARNING: This is a DESTRUCTIVE testing utility that removes ALL toolchains!
#
# This function runs the remove_toolchains.sh script which is used for testing
# the upgrade progress display in cmdr apps (edi, giti). It creates a clean slate
# by removing all toolchains so you can observe the full rustup installation process.
#
# Use case:
# - Testing cmdr/src/analytics_client/upgrade_check.rs functionality
# - Observing full rustup download and installation progress
# - Debugging upgrade UI components
#
# Recovery after testing:
#   rustup toolchain install stable && rustup default stable
#   # Or: fish run.fish toolchain-update
#
# Usage:
#   fish run.fish toolchain-remove
function toolchain-remove
    bash remove_toolchains.sh
end

function toolchain-validate
    fish rust-toolchain-validate.fish quick
end

function toolchain-validate-complete
    fish rust-toolchain-validate.fish complete
end

function check-full
    fish check.fish
end

function check-full-watch
    fish check.fish --watch
end

function check-full-watch-test
    fish check.fish --watch-test
end

function check-full-watch-doc
    fish check.fish --watch-doc
end

function build
    cargo build
end

function build-full
    install-cargo-tools
    cargo clean
    toolchain-update
    cargo build
end

function clean
    cargo clean
end

function test_workspace
    ensure_mcp_test_dependencies || return 1
    for folder in $workspace_folders
        cd $folder
        echo (set_color magenta)"≡ Running tests in $folder .. ≡"(set_color normal)
        cargo test -q -- --test-threads=20
        cd ..
    end
end

# Runs targeted code coverage with cargo-llvm-cov, filtering output to avoid large dumps.
#
# Usage:
#   fish run.fish cov <package> [test_filter] [file_filter] [--html]
#
# Examples:
#   fish run.fish cov r3bl_tui osc_color
#   fish run.fish cov r3bl_tui osc_color osc_color.rs
#   fish run.fish cov r3bl_tui osc_color --html
#   fish run.fish cov r3bl_analytics_schema
function coverage
    set -l num_args (count $argv)
    if test $num_args -eq 0
        echo "Usage: fish run.fish cov <package> [test_filter] [file_filter] [--html]"
        echo ""
        echo "Runs targeted cargo-llvm-cov with filtered output to avoid large dumps."
        echo ""
        echo "Arguments:"
        echo "  <package>      Cargo package to measure (e.g. r3bl_tui, r3bl_analytics_schema, cmdr)"
        echo "  [test_filter]  Optional test name filter (e.g. osc_color)"
        echo "  [file_filter]  Optional file pattern to filter output (e.g. osc_color.rs)"
        echo "  [--html]       Generate HTML report and open in browser"
        echo ""
        echo "Examples:"
        echo "  fish run.fish cov r3bl_tui osc_color"
        echo "  fish run.fish cov r3bl_tui osc_color osc_color.rs"
        echo "  fish run.fish cov r3bl_tui osc_color --html"
        echo "  fish run.fish cov r3bl_analytics_schema"
        return 1
    end

    set -l pkg $argv[1]
    # Allow passing crate folder name or full package name
    switch $pkg
        case tui
            set pkg "r3bl_tui"
        case cmdr
            set pkg "r3bl-cmdr"
        case analytics_schema
            set pkg "r3bl_analytics_schema"
        case build-infra
            set pkg "r3bl-build-infra"
        case rust-analyzer-mcp-server
            set pkg "r3bl-rust-analyzer-mcp-server"
    end

    set -l test_filter ""
    set -l file_filter ""
    set -l is_html false

    for arg in $argv[2..-1]
        if test "$arg" = "--html" -o "$arg" = "-html"
            set is_html true
        else if test -z "$test_filter"
            set test_filter "$arg"
        else if test -z "$file_filter"
            set file_filter "$arg"
        end
    end

    # If file_filter was not specified, default to test_filter
    if test -z "$file_filter"; and test -n "$test_filter"
        set file_filter "$test_filter"
    end

    # Build cargo llvm-cov command
    set -l cmd_args cargo llvm-cov test -p "$pkg"

    if test -n "$test_filter"
        set -a cmd_args --lib "$test_filter"
    end

    if test "$is_html" = true
        set -a cmd_args --html --open
        echo (set_color cyan)"Running: "(set_color normal)"$cmd_args"
        $cmd_args
    else
        set -a cmd_args --show-missing-lines
        if test -n "$file_filter"
            echo (set_color cyan)"Running: "(set_color normal)"$cmd_args | grep -E \"(Filename.*Cover|$file_filter)\""
            $cmd_args | grep -E "(Filename.*Cover|$file_filter)"
        else
            echo (set_color cyan)"Running: "(set_color normal)"$cmd_args"
            $cmd_args
        end
    end
end

function check
    cargo check --workspace
end

# Verifies that platform-specific code compiles correctly for Windows.
#
# This function uses cross-compilation metadata emission to verify that
# #[cfg(unix)], #[cfg(not(unix))], and other platform gates are syntactically
# correct. Uses `--emit=metadata` to skip linking, but still requires the
# mingw-w64 cross-compiler toolchain because crates like libmimalloc-sys use
# cc-rs build scripts that probe for `x86_64-w64-mingw32-gcc`.
#
# Technical details:
# - Uses `--emit=metadata` to skip code generation and linking
# - Only checks syntax and type correctness for Windows target
# - Requires x86_64-pc-windows-gnu target (installed via install-cargo-tools)
# - Requires mingw-w64 GCC and binutils (dlltool) for build script support
#
# When to use:
# - After modifying #[cfg(unix)] or #[cfg(not(unix))] gates
# - Before committing platform-specific code changes
# - Automatically run as part of `./check.fish --full`
#
# Prerequisites:
# - Windows target installed: `rustup target add x86_64-pc-windows-gnu`
#   Or run: `fish run.fish install-cargo-tools`
# - mingw-w64 GCC and binutils (dlltool) installed via `./bootstrap.sh`
#   (Fedora: mingw64-gcc, Arch: mingw-w64-gcc, Ubuntu: gcc-mingw-w64-x86-64,
#    openSUSE: cross-x86_64-w64-mingw32-gcc)
#    macOS: brew install mingw-w64)
#
# Usage:
#   fish run.fish check-windows-build
function check-windows-build
    set -l target "x86_64-pc-windows-gnu"

    ensure_windows_build_dependencies || return 1

    echo (set_color cyan --bold)"Verifying Windows cross-compilation for r3bl_tui..."(set_color normal)
    echo "Target: $target"
    echo "Mode: metadata only (no linking required)"
    echo ""

    if cargo rustc -p r3bl_tui --target $target -- --emit=metadata
        echo ""
        echo (set_color green)"✅ Windows cross-compilation check passed"(set_color normal)
        echo "Platform-specific cfg gates compile correctly for Windows."
        return 0
    else
        echo ""
        echo (set_color red)"❌ Windows cross-compilation check failed"(set_color normal)
        echo "Check #[cfg(unix)] and #[cfg(not(unix))] gates for errors."
        return 1
    end
end

# Runs comprehensive clippy linting with automatic fixes for all workspace projects.
#
# This function performs multiple passes of clippy with different lint levels,
# automatically fixing issues where possible. It applies a curated set of lints
# that improve code quality, safety, and idiomaticity.
#
# Workflow:
# 1. Runs cargo fix for basic issues
# 2. Applies specific clippy lints with auto-fix
# 3. Runs rustfmt after fixes
# 4. Final pass with pedantic lints
#
# Lints applied include:
# - Code clarity: needless_return, redundant_closure, unreadable_literal
# - Type safety: cast_sign_loss, cast_possible_truncation
# - Best practices: must_use_candidate, items_after_statements
# - Performance: manual_instant_elapsed, map_unwrap_or
# - Documentation: doc_markdown, missing_panics_doc
#
# Note: Check `tui/src/lib.rs` and `cmdr/src/lib.rs` to ensure these lints
# also generate warnings during normal clippy runs.
#
# Usage:
#   fish run.fish clippy
function clippy
    for folder in $workspace_folders
        cd $folder
        echo (set_color magenta)"≡ Running cargo clippy in $folder .. ≡"(set_color normal)
        cargo fix --allow-dirty --allow-staged

        # fix clippy lints.
        cargo clippy --fix --allow-dirty -- -W clippy::manual_is_multiple_of
        cargo clippy --fix --allow-dirty -- -W clippy::needless_return
        cargo clippy --fix --allow-dirty -- -W clippy::doc_markdown
        cargo clippy --fix --allow-dirty -- -W clippy::redundant_closure
        cargo clippy --fix --allow-dirty -- -W clippy::redundant_closure_for_method_calls
        cargo clippy --fix --allow-dirty -- -W clippy::cast_sign_loss
        cargo clippy --fix --allow-dirty -- -W clippy::cast_lossless
        cargo clippy --fix --allow-dirty -- -W clippy::cast_possible_truncation
        cargo clippy --fix --allow-dirty -- -W clippy::semicolon_if_nothing_returned
        cargo clippy --fix --allow-dirty -- -W clippy::must_use_candidate
        cargo clippy --fix --allow-dirty -- -W clippy::items_after_statements
        cargo clippy --fix --allow-dirty -- -W clippy::unreadable_literal
        cargo clippy --fix --allow-dirty -- -W clippy::redundant_closure
        cargo clippy --fix --allow-dirty -- -W clippy::redundant_else
        cargo clippy --fix --allow-dirty -- -W clippy::iter_without_into_iter
        cargo clippy --fix --allow-dirty -- -W clippy::explicit_iter_loop
        cargo clippy --fix --allow-dirty -- -W clippy::ignored_unit_patterns
        cargo clippy --fix --allow-dirty -- -W clippy::match_wildcard_for_single_variants
        cargo clippy --fix --allow-dirty -- -W clippy::default_trait_access
        cargo clippy --fix --allow-dirty -- -W clippy::manual_instant_elapsed
        cargo clippy --fix --allow-dirty -- -W clippy::map_unwrap_or
        cargo clippy --fix --allow-dirty -- -W clippy::missing_panics_doc
        cargo clippy --fix --allow-dirty -- -W clippy::unwrap_in_result
        cargo clippy --fix --allow-dirty -- -W clippy::unused_self
        cargo clippy --fix --allow-dirty -- -W clippy::single_char_pattern
        cargo clippy --fix --allow-dirty -- -W clippy::manual_let_else
        cargo clippy --fix --allow-dirty -- -W clippy::unnecessary_semicolon
        cargo clippy --fix --allow-dirty -- -W clippy::cast_precision_loss
        cargo clippy --fix --allow-dirty -- -W clippy::if_not_else
        cargo clippy --fix --allow-dirty -- -W clippy::unnecessary_wraps
        cargo clippy --fix --allow-dirty -- -W clippy::return_self_not_must_use
        cargo clippy --fix --allow-dirty -- -W clippy::match_bool
        cargo clippy --fix --allow-dirty -- -W clippy::comparison_chain
        cargo clippy --fix --allow-dirty -- -W clippy::elidable_lifetime_names
        cargo clippy --fix --allow-dirty -- -W clippy::wildcard_imports

        # fix rustc lints.
        cargo clippy --fix --allow-dirty -- -W unused_imports
        cargo clippy --fix --allow-dirty -- -W missing_debug_implementations

        # run rustfmt.
        cargo fmt --all

        # run clippy with pedantic lints.
        cargo clippy --fix --allow-dirty -- -W clippy::pedantic

        cd ..
    end
end

function clippy-pedantic
    # Don't use experimental linting options: -W clippy::nursery
    cargo clippy -- -W clippy::all -W clippy::pedantic >~/Downloads/clippy-fix-pedantic.rs 2>&1
    bat ~/Downloads/clippy-fix-pedantic.rs --paging=always --color=always
end

function docs
    for folder in $workspace_folders
        cd $folder
        echo (set_color magenta)"≡ Running cargo doc in $folder .. ≡"(set_color normal)
        cargo doc --no-deps --all-features
        cargo readme >README.md
        cd ..
    end
end

function serve-docs
    if not command -v npm >/dev/null
        echo (set_color red)"Error: npm is not installed. Please install Node.js and npm to use serve-docs."(set_color normal)
        return 1
    end
    npm i -g serve
    serve target/doc
end

# Upgrades dependencies across the entire workspace to the latest versions
# (including breaking major releases via `--incompatible`), then refreshes
# `Cargo.lock` (honoring Cargo's `min-publish-age` cooldown).
function upgrade-deps
    echo (set_color magenta)"≡ Checking outdated workspace dependencies .. ≡"(set_color normal)
    cargo outdated --workspace --verbose
    echo (set_color magenta)"≡ Upgrading workspace dependencies (--incompatible) .. ≡"(set_color normal)
    cargo upgrade --incompatible --verbose
    echo (set_color magenta)"≡ Updating Cargo.lock .. ≡"(set_color normal)
    cargo update
end

# Updates all installed cargo development tools to their latest versions.
#
# This function checks for and installs updates to all cargo-installed binaries
# using cargo-update (cargo install-update), and also rebuilds local source
# packages (cmdr, build-infra, rust-analyzer-mcp-server) from source.
#
# Features:
# - Automatic update process (uses --all flag for crates.io tools)
# - Updates all installed cargo tools in one command
# - Only updates tools that have newer versions available
# - Rebuilds local source packages (cmdr, build-infra, rust-analyzer-mcp-server) with current toolchain
# - Provides clear feedback on update status
# - Safe to run regularly (idempotent)
#
# Tools updated from crates.io:
# - bacon: Background rust code checker
# - flamegraph & inferno: Performance profiling
# - cargo-deny: Security auditing
# - And all other cargo-installed tools
#
# Local source packages rebuilt:
# - cmdr: edi, giti, env-source binaries
# - build-infra: cargo-rustdoc-fmt
# - rust-analyzer-mcp-server: rust-analyzer-mcp-server
#
# Prerequisites:
# - cargo-update must be installed (installed via install-cargo-tools)
#
# Usage:
#   fish run.fish update-cargo-tools
#
# This command is also called automatically by:
# - rust-toolchain-update.fish (weekly systemd timer)
function update-cargo-tools
    echo (set_color cyan --bold)"Checking for cargo tool updates..."(set_color normal)
    echo ""

    # Check if cargo-update is installed
    if not command -v cargo-install-update >/dev/null
        echo (set_color red)"Error: cargo-update not installed"(set_color normal)
        echo "Run: "(set_color yellow)"fish run.fish install-cargo-tools"(set_color normal)
        return 1
    end

    # Show what needs updating
    echo (set_color magenta)"≡ Current status (crates.io tools) ≡"(set_color normal)
    cargo install-update --list

    echo ""
    echo (set_color cyan --bold)"Updating all crates.io tools..."(set_color normal)

    # Update all tools from crates.io
    # Note: --all updates all packages, no --force means only update if newer version exists
    if cargo install-update --all
        echo ""
        echo (set_color green)"✓ All crates.io tools updated successfully!"(set_color normal)
    else
        echo ""
        echo (set_color yellow)"⚠️  Some crates.io updates may have failed. Continuing with local packages..."(set_color normal)
    end

    # Rebuild local source packages
    # This ensures cmdr, build-infra, and rust-analyzer-mcp-server are compiled with the current toolchain
    echo ""
    install-all

    echo ""
    echo (set_color green)"✓ Cargo tools update complete!"(set_color normal)
    return 0
end

function rustfmt
    cargo fmt --all
end

# Formats rustdoc comments in the workspace using cargo-rustdoc-fmt.
#
# This function runs cargo-rustdoc-fmt (from build-infra) from the workspace root
# to ensure consistent rustdoc comment formatting. The tool handles:
# - Proper line wrapping in doc comments
# - Consistent spacing and indentation
# - Markdown formatting within doc blocks
#
# Features:
# - Auto-installs cargo-rustdoc-fmt if not found
# - Runs from workspace root for correct path resolution
#
# Usage:
#   fish run.fish rustdoc-fmt
function rustdoc-fmt
    # Check if cargo-rustdoc-fmt is installed, install if missing
    if not command -v cargo-rustdoc-fmt >/dev/null
        echo (set_color yellow)"cargo-rustdoc-fmt not found, installing..."(set_color normal)
        pushd build-infra
        cargo install --path .
        popd
    end

    echo (set_color magenta)"≡ Running cargo rustdoc-fmt .. ≡"(set_color normal)
    cargo rustdoc-fmt
end

# More info: https://github.com/EmbarkStudios/cargo-deny
# To allow exceptions, please edit the `deny.toml` file.
function audit-deps
    cargo deny check licenses advisories
end

# TUI-specific commands

# Runs TUI example programs with optional release mode and logging control.
#
# This function provides an interactive menu to select and run examples from
# the tui/examples directory. Examples are automatically discovered from both
# standalone .rs files and subdirectories.
#
# Arguments:
# - --release: Build and run in release mode for optimized performance
# - --no-log: Disable logging output
#
# Features:
# - Fuzzy search for example selection
# - Automatic example discovery
# - Support for both debug and release builds
# - Optional logging control
#
# Usage:
#   fish run.fish examples              # Debug mode with logging
#   fish run.fish examples --release    # Release mode with logging
#   fish run.fish examples --no-log     # Debug mode without logging
#   fish run.fish examples --release --no-log  # Release mode without logging
function examples
    # Ensure target symlink and backing store exist.
    set -l repo_root (cd (dirname (status --current-filename)) && pwd)
    $repo_root/check.fish --ensure-target >/dev/null 2>&1

    set original_dir $PWD
    cd tui

    set example_binaries (get_example_binaries)

    set release false
    set no_log false

    for arg in $argv
        if test "$arg" = --release
            set release true
        else if test "$arg" = --no-log
            set no_log true
        end
    end

    run_example $example_binaries $release $no_log
    cd $original_dir
end

# Generates an SVG flamegraph for performance profiling of TUI examples.
#
# This function runs a selected example with detailed performance profiling
# and generates an interactive SVG flamegraph for visualization. Uses the
# 'profiling-detailed' cargo profile for optimal symbol resolution.
#
# Features:
# - Interactive example selection
# - Frame pointer-based call graphs
# - Enhanced symbol resolution with readable names
# - Automatic browser opening for visualization
# - Kernel parameter management for profiling
#
# Technical details:
# - Uses perf with 99Hz sampling rate
# - Forces frame pointers for accurate stack traces
# - Prevents inlining to preserve function boundaries
# - 8-level call graph depth limit
#
# Prerequisites:
# - perf installed (via setup-dev-tools.sh)
# - cargo-flamegraph installed (via install-cargo-tools)
# - sudo access for kernel parameters
#
# Output:
# - flamegraph.svg: Interactive visualization file
#
# Usage:
#   fish run.fish examples-flamegraph-svg
function examples-flamegraph-svg
    set original_dir $PWD
    cd tui

    set example_binaries (get_example_binaries)
    run_example_with_flamegraph_profiling_svg $example_binaries

    cd $original_dir
end

# Generates collapsed stack format (perf-folded) for detailed performance analysis.
#
# This function profiles a selected example and outputs the data in collapsed
# stack format, which is more compact than SVG and useful for further analysis
# or integration with other profiling tools.
#
# Features:
# - Same profiling capabilities as SVG version
# - Outputs text-based collapsed stack format
# - Shows total sample counts
# - Much smaller file size than SVG
# - Can be converted to various formats later
# - Benchmark mode for reproducible performance testing with scripted input
#
# Automated Benchmarking for Consistent Flamegraph Data:
# The --benchmark flag enables automated benchmarking using the same ex_editor
# input sequence that stress tests the rendering pipeline. This ensures that
# .perf-folded files generated are comparable across code changes.
#
# Command: ./run.fish examples-flamegraph-fold --benchmark
#
# Benchmark methodology:
# - 8-second continuous workload with 999 Hz sampling
# - Scripted input: pangrams, lorem ipsum, rapid cursor movements
# - ~85% active rendering time (vs 20% in interactive mode)
# - Reproducible results for performance regression analysis
# - Accurately captures rendering hot path, not initialization overhead
#
# Output format:
# Each line contains: stack_trace sample_count
# Example: main;foo;bar 42
#
# Prerequisites:
# - perf installed
# - inferno tools installed (via install-cargo-tools)
# - expect installed (via bootstrap.sh) - required for --benchmark mode
# - sudo access for kernel parameters
#
# Output:
# - flamegraph.perf-folded: Collapsed stack trace file (interactive mode)
# - flamegraph-benchmark.perf-folded: Collapsed stack trace file (benchmark mode)
#
# Usage:
#   fish run.fish examples-flamegraph-fold              # Interactive mode (manual input)
#   fish run.fish examples-flamegraph-fold --benchmark  # Benchmark mode (automated, reproducible)
function examples-flamegraph-fold
    set original_dir $PWD
    cd tui

    set example_binaries (get_example_binaries)

    # Check for --benchmark flag in arguments
    set benchmark_mode false
    for arg in $argv
        if test "$arg" = "--benchmark"
            set benchmark_mode true
        end
    end

    run_example_with_flamegraph_profiling_perf_fold $example_binaries $benchmark_mode

    cd $original_dir
end

# Runs performance benchmarks for the TUI crate.
#
# This function executes all benchmarks defined in the TUI crate and provides
# both real-time output and a summary of results. Benchmark results are saved
# for later analysis.
#
# Features:
# - Real-time benchmark output with tee
# - Filtered summary showing only benchmark results
# - Full output saved to ~/Downloads/bench.txt
# - Graceful Ctrl+C handling
#
# Output:
# - Console: Real-time progress and filtered results
# - File: Complete output saved to ~/Downloads/bench.txt
#
# Usage:
#   fish run.fish bench
#
# Note: Benchmarks must be marked with #[bench] attribute
function bench
    set original_dir $PWD
    cd tui

    echo "Running benchmarks and saving to "(set_color blue --bold)"~/Downloads/bench.txt"(set_color normal)"..."
    echo (set_color yellow)"Real-time output:"(set_color normal)

    if cargo bench 2>&1 | tee ~/Downloads/bench.txt
        echo ""
        echo (set_color green)"Benchmarks complete! Showing benchmark results:"(set_color normal)
        rg bench ~/Downloads/bench.txt | bat
        echo ""
        echo "Full output with compilation and test discovery saved to ~/Downloads/bench.txt"
    end

    cd $original_dir
end

# cmdr-specific commands

function binaries
    set original_dir $PWD
    cd cmdr

    set binaries edi giti env-source
    set selection (string join \n $binaries | fzf --prompt 'Select a binary to run: ')
    set fzf_status $status

    if test $fzf_status -ne 0
        # User pressed Ctrl+C, exit gracefully
        cd $original_dir
        return
    end

    if test -n "$selection"
        cargo run --bin $selection
    end

    cd $original_dir
end

# Installs all local workspace binaries from source.
#
# Builds and installs every published binary across all workspace crates:
# - build-infra: cargo-rustdoc-fmt
# - cmdr: edi, giti, env-source
# - rust-analyzer-mcp-server: rust-analyzer-mcp-server
#
# Usage:
#   fish run.fish install-all
function install-all
    set_color cyan --bold
    echo "Installing all local workspace binaries from source..."
    set_color normal
    install-build-infra; or return 1
    install-cmdr; or return 1
    install-rust-analyzer-mcp-server; or return 1
    set_color green
    echo "✓ All local workspace binaries installed successfully"
    set_color normal
end

function install-cmdr
    set original_dir $PWD
    cd cmdr

    set_color cyan --bold
    echo "Installing cmdr binaries (edi, giti, env-source) from source..."
    set_color normal
    if cargo install --path . --force
        set_color green
        echo "✓ cmdr binaries installed successfully"
        set_color normal
    else
        set_color red
        echo "⚠️  Failed to install cmdr binaries"
        set_color normal
        cd $original_dir
        return 1
    end

    cd $original_dir
end

# Installs build-infra tools from source.
#
# This function installs the r3bl-build-infra tools (cargo-rustdoc-fmt) from source
# using `cargo install --path .`. This ensures you have the latest version with
# any local modifications.
#
# Tools installed:
# - cargo-rustdoc-fmt: Formats rustdoc comments in Rust source files
#
# Usage:
#   fish run.fish install-build-infra
function install-build-infra
    set original_dir $PWD
    cd build-infra

    set_color cyan --bold
    echo "Installing build-infra tools (cargo-rustdoc-fmt) from source..."
    set_color normal
    if cargo install --path . --force
        set_color green
        echo "✓ build-infra tools installed successfully"
        set_color normal
    else
        set_color red
        echo "⚠️  Failed to install build-infra tools"
        set_color normal
        cd $original_dir
        return 1
    end

    cd $original_dir
end

# Installs rust-analyzer-mcp-server from source.
#
# This function installs the r3bl-rust-analyzer-mcp-server (rust-analyzer-mcp-server binary)
# from source using `cargo install --path . --force`.
#
# Tools installed:
# - rust-analyzer-mcp-server: MCP server for rust-analyzer
#
# Usage:
#   fish run.fish install-rust-analyzer-mcp-server
function install-rust-analyzer-mcp-server
    set original_dir $PWD
    cd rust-analyzer-mcp-server

    set_color cyan --bold
    echo "Installing rust-analyzer-mcp-server from source..."
    set_color normal
    if cargo install --path . --force
        set_color green
        echo "✓ rust-analyzer-mcp-server installed successfully"
        set_color normal
    else
        set_color red
        echo "⚠️  Failed to install rust-analyzer-mcp-server"
        set_color normal
        cd $original_dir
        return 1
    end

    cd $original_dir
end

# Tests r3bl-cmdr installation on all supported Linux distributions.
#
# This is the main command for verifying the install script works across
# Ubuntu, Fedora, and Arch Linux using systemd-nspawn containers.
#
# What it does:
# 1. Checks that we're on Linux (not macOS)
# 2. Creates containers if they don't exist
# 3. Runs install.bash in each container (ephemeral mode)
# 4. Reports pass/fail for each distro
#
# Prerequisites:
# - Linux with systemd (Ubuntu, Fedora, Arch, etc.)
# - sudo access
#
# Usage:
#   fish run.fish test-cmdr-install-on-all-linux-distros
function test-cmdr-install-on-all-linux-distros
    # Check for macOS
    if test (uname) = "Darwin"
        echo "Error: systemd-nspawn is Linux-only."
        echo "This command cannot run on macOS."
        echo ""
        echo "Options:"
        echo "  - Run on a Linux machine"
        echo "  - Use a Linux VM"
        return 1
    end

    set original_dir $PWD
    cd cmdr/systemd-nspawn

    echo "=== Testing r3bl-cmdr Installation on All Linux Distros ==="
    echo ""

    # Create containers if they don't exist
    set containers_needed false
    for container in cmdr-ubuntu cmdr-fedora cmdr-arch
        if not test -d "/var/lib/machines/$container"
            set containers_needed true
            break
        end
    end

    if test "$containers_needed" = true
        echo "Creating missing containers..."
        ./create-containers.fish all
        echo ""
    end

    # Run tests in ephemeral mode (clean-room)
    echo "Running installation tests (ephemeral mode)..."
    echo ""
    ./run-test.fish --ephemeral all
    set test_status $status

    cd $original_dir
    return $test_status
end

# Unified commands

# Monitors log files from TUI examples or cmdr binaries in real-time.
#
# This function provides intelligent log file monitoring with automatic detection
# of available log files. It uses tail -f for continuous output streaming.
#
# Features:
# - Auto-detects log files in tui/ and cmdr/ directories
# - Interactive selection when multiple logs exist
# - Real-time streaming with tail -f
# - Graceful Ctrl+C handling
# - Clear user feedback about log sources
#
# Log sources:
# - /tmp/r3bl_tui/log.txt: Generated by examples and binaries
#
# Usage:
#   fish run.fish log
#
# Prerequisites:
#   Run 'fish run.fish examples' or 'fish run.fish binaries' first to generate logs
function log
    clear

    set log_file "/tmp/r3bl_tui/log.txt"

    if not test -f $log_file
        echo "No log file found at $log_file. Run 'fish run.fish examples' or 'fish run.fish binaries' with logging enabled first to generate logs."
        return
    end

    echo (set_color magenta)"Monitoring log file: "(set_color green)"$log_file"(set_color normal)
    tail -f -s 5 $log_file
end

# Starts a 2-pane tmux development dashboard for development monitoring.
#
# This function creates a persistent tmux session with two panes:
#
# Layout: 2 vertical panes
#   ├─ Top:     ./check.fish --watch-doc (watch mode doc build)
#   └─ Bottom:  (empty, focused for your commands)
#
# Features:
# - Session name: "r3bl" (can reconnect from other terminals)
# - Top pane runs doc watch mode for continuous documentation feedback
# - Bottom pane is focused and ready for your commands
# - Persistent session survives terminal disconnects
#
# Usage:
#   fish run.fish dev-dashboard
#
# To reconnect to an existing session:
#   tmux attach-session -t r3bl
#
# To kill the session:
#   tmux kill-session -t r3bl
function dev-dashboard
    fish tmux-r3bl-dev.fish
end

# Call main function with all arguments
main $argv
