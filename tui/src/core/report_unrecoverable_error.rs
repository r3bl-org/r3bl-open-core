// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Shared CLI error presenter for interactive and command-line binaries. See
//! [`report_unrecoverable_error()`] for details.

use crate::{InlineString, fg_slate_gray, fg_soft_pink};
use std::process::ExitCode;

/// Logs and prints an unrecoverable CLI error to `stderr` using [`miette`]'s graphical
/// diagnostic formatter, and returns [`ExitCode::FAILURE`].
///
/// Call this before dropping any logging guard so the error flushes to the log file.
/// Pass `env!("CARGO_BIN_NAME")` from `src/bin/*.rs` (or `src/main.rs`) for `bin_name`,
/// and `Some(url)` to print an issue-tracker footer or `None` to omit it.
///
/// [`miette`]: mod@miette
#[must_use]
pub fn report_unrecoverable_error(
    bin_name: &str,
    maybe_issue_url: Option<&str>,
    error: impl Into<miette::Report>,
) -> ExitCode {
    let report: miette::Report = error.into();
    let (headline, stderr_body) =
        format_unrecoverable_error(bin_name, maybe_issue_url, &report);

    // % is Display, ? is Debug.
    tracing::error!(message = %headline, error = ?report);

    eprint!("{stderr_body}");

    ExitCode::FAILURE
}

/// Builds the plain-text tracing headline and `ANSI`-styled `stderr` payload (including
/// trailing newlines) for [`report_unrecoverable_error()`].
fn format_unrecoverable_error(
    bin_name: &str,
    maybe_issue_url: Option<&str>,
    report: &miette::Report,
) -> (InlineString, String) {
    let headline =
        inline_string!("Could not run {bin_name} due to the following problem");
    let mut stderr_body = format!(
        "{a}{b}\n{report:?}\n",
        a = fg_soft_pink(&headline),
        b = fg_slate_gray(":"),
    );
    if let Some(issue_url) = maybe_issue_url {
        let footer = inline_string!("Please report issues: {issue_url}");
        stderr_body.push_str(&format!("{}\n", fg_slate_gray(&footer)));
    }
    (headline, stderr_body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, thiserror::Error, miette::Diagnostic)]
    #[error("terminal device unavailable")]
    #[diagnostic(code(test::terminal_unavailable))]
    struct SampleCliError;

    #[test]
    fn test_format_unrecoverable_error_with_issue_url() {
        let report = miette::Report::new(SampleCliError);
        let issue_url = "https://example.com/issues";

        let (headline, stderr_body) =
            format_unrecoverable_error("giti", Some(issue_url), &report);
        let stripped = strip_ansi_escapes::strip_str(&stderr_body);

        assert_eq!(
            headline.as_str(),
            "Could not run giti due to the following problem"
        );
        assert!(stripped.contains("Could not run giti due to the following problem:"));
        assert!(stripped.contains("terminal device unavailable"));
        assert!(stripped.contains("Please report issues: https://example.com/issues"));
    }

    #[test]
    fn test_format_unrecoverable_error_without_issue_url() {
        let report = miette::Report::new(SampleCliError);

        let (headline, stderr_body) = format_unrecoverable_error("edi", None, &report);
        let stripped = strip_ansi_escapes::strip_str(&stderr_body);

        assert_eq!(
            headline.as_str(),
            "Could not run edi due to the following problem"
        );
        assert!(stripped.contains("Could not run edi due to the following problem:"));
        assert!(stripped.contains("terminal device unavailable"));
        assert!(!stripped.contains("Please report issues:"));
    }
}
