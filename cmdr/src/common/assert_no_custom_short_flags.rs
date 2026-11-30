// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

/// Recursively asserts (via `debug_assert!`) that no argument in `cmd` or its subcommands
/// defines a custom single-letter short flag or short alias (keeping only [`clap`]'s
/// built-in `-h`/`--help` and `-V`/`--version`).
///
/// Call this from every binary's `verify_cli_schema()` test alongside
/// [`clap::Command::debug_assert`].
///
/// # Why Both Short Flags and Short Aliases Are Checked
///
/// [`clap`] stores primary short flags and short aliases in separate fields on
/// [`clap::Arg`]:
///
/// - Primary short flag (`short = 'x'`):
///   - At most one per argument; displayed in `--help` and error messages.
///   - Checked via [`Arg::get_short`].
/// - Short alias (`short_alias = 'x'`, `short_aliases`, `visible_short_alias`):
///   - Secondary single-letter spelling (hidden from `--help` by default; multiple
///     allowed).
///   - Checked via [`Arg::get_all_short_aliases`].
///
/// Checking only [`Arg::get_short`] would allow silent backward-compatibility shims
/// (`#[arg(long = "input-file", short_alias = 'i')]`) to slip through while still
/// reserving `-i` and risking collisions across flattened [`Args`] structs.
///
/// # Panics
///
/// Panics in debug builds if any non-`help`, non-`version` argument in `cmd` or any
/// nested subcommand defines a custom short flag or short alias.
///
/// [`Arg::get_all_short_aliases`]: clap::Arg::get_all_short_aliases
/// [`Arg::get_short`]: clap::Arg::get_short
/// [`Args`]: clap::Args
/// [`clap`]: mod@clap
pub fn assert_no_custom_short_flags(cmd: &clap::Command) {
    // Inspect all direct and flattened arguments on this command.
    for arg in cmd.get_arguments() {
        // Allow clap's built-in -h/--help and -V/--version flags.
        let id = arg.get_id().as_str();
        if id == "help" || id == "version" {
            continue;
        }

        // Reject custom primary short flags (e.g., `short = 'x'`).
        debug_assert!(
            arg.get_short().is_none(),
            "Command `{}` arg `{id}` must not define a custom short flag (found `-{}`)",
            cmd.get_name(),
            arg.get_short().unwrap_or('?'),
        );

        // Reject custom short aliases (e.g., `short_alias = 'x'`).
        let maybe_first_short_alias = match arg.get_all_short_aliases() {
            Some(aliases) => aliases.first().copied(),
            None => None,
        };
        debug_assert!(
            maybe_first_short_alias.is_none(),
            "Command `{}` arg `{id}` must not define a custom short alias (found `-{}`)",
            cmd.get_name(),
            maybe_first_short_alias.unwrap_or('?'),
        );
    }

    // Recurse into nested subcommands to validate the entire command tree.
    for subcmd in cmd.get_subcommands() {
        assert_no_custom_short_flags(subcmd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assert_no_custom_short_flags_allows_long_only_and_builtins() {
        let mut cmd = clap::Command::new("sample")
            .version("1.0.0")
            .arg(clap::Arg::new("verbose").long("verbose"))
            .subcommand(
                clap::Command::new("child")
                    .arg(clap::Arg::new("dry-run").long("dry-run")),
            );
        cmd.build();
        assert_no_custom_short_flags(&cmd);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "must not define a custom short flag (found `-v`)")]
    fn test_assert_no_custom_short_flags_rejects_short_flag() {
        let cmd = clap::Command::new("sample")
            .arg(clap::Arg::new("verbose").short('v').long("verbose"));
        assert_no_custom_short_flags(&cmd);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "must not define a custom short alias (found `-x`)")]
    fn test_assert_no_custom_short_flags_rejects_short_alias() {
        let cmd = clap::Command::new("sample")
            .arg(clap::Arg::new("verbose").long("verbose").short_alias('x'));
        assert_no_custom_short_flags(&cmd);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(
        expected = "Command `child` arg `force` must not define a custom short flag (found `-f`)"
    )]
    fn test_assert_no_custom_short_flags_rejects_nested_subcommand_short_flag() {
        let cmd = clap::Command::new("sample").subcommand(
            clap::Command::new("child")
                .arg(clap::Arg::new("force").short('f').long("force")),
        );
        assert_no_custom_short_flags(&cmd);
    }
}
