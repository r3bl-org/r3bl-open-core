// Copyright (c) 2022-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{DisplayPreference, GlobalLogFileGuard, ThreadLocalLogFileGuard,
            TracingConfig, TracingInitError, WriterConfig};
use std::{fs::OpenOptions, io::Write, ops::Add, path::Path};

pub const DEFAULT_LOG_FILE_NAME: &str = "/tmp/r3bl_tui/log.txt";

/// Global default subscriber, which once set, can't be unset or changed - meant for use
/// in apps.
/// - Logging is **DISABLED** by **default**.
/// - Configure this using [`TracingConfig`] (which supports [`Into<TracingConfig>]` from
///   multiple argument types). Look at [`TracingConfig`] for default configuration.
/// - [`tracing`] docs for [Global default tracing subscriber]
///
/// If you don't call this function w/ a value other than
/// [`tracing_core::LevelFilter::OFF`], then logging won't be enabled. It won't matter if
/// you call any of the other logging functions in this module, or directly use the
/// [`tracing::info`!], [`tracing::debug`!], etc. macros.
///
/// This is a convenience method to setup Tokio [`tracing_subscriber`] with [`stdout`] as
/// the output destination. This method also ensures that the [`crate::SharedWriter`] is
/// used for concurrent writes to [`stdout`]. You can also use the [`TracingConfig`]
/// struct to customize the behavior of the tracing setup, by choosing whether to display
/// output to [`stdout`], [`stderr`], or a [`crate::SharedWriter`]. By default, both
/// display and file logging are enabled. You can also customize the log level, and the
/// file path and prefix for the log file.
///
/// You can use the functions in this module or just use the [`mod@crate::log`] functions
/// directly, along with using [`tracing::info`!], [`tracing::debug`!], etc. macros.
///
/// If you don't want to use sophisticated logging, you can use the
/// [`try_fallback_file_log`] function to log messages to a file.
///
/// # Examples
///
/// ```no_run
/// use r3bl_tui::log::{
///     TracingConfig, DisplayPreference, WriterConfig,
///     try_initialize_logging_global, try_initialize_logging_thread_local
/// };
///
/// let level = tracing::Level::DEBUG;
/// let config_1: TracingConfig = level.into();
///
/// let level_filter = tracing_core::LevelFilter::DEBUG;
/// let config_2: TracingConfig = level_filter.into();
///
/// let preferred_display = DisplayPreference::Stdout;
/// let config_3: TracingConfig = preferred_display.into();
///
/// let writer_config = WriterConfig::File("log.txt".to_string());
/// let config_4: TracingConfig = writer_config.into();
///
/// let config_compose: TracingConfig = config_2 + config_3;
///
/// _ = try_initialize_logging_global(config_compose);
/// _ = try_initialize_logging_thread_local(config_1 + config_4);
/// ```
///
/// # Errors
///
/// Returns an error in any of these cases:
/// - The global subscriber is already set.
/// - The log file cannot be created or written to.
/// - The tracing layers cannot be initialized.
///
/// [`Into<TracingConfig>`]: TracingConfig
/// [`stderr`]: std::io::stderr
/// [`stdout`]: std::io::stdout
/// [Global default tracing subscriber]: tracing::subscriber::set_global_default
pub fn try_initialize_logging_global(
    arg_options: impl Into<TracingConfig>,
) -> Result<GlobalLogFileGuard, TracingInitError> {
    let config: TracingConfig = arg_options.into();

    // Early return if the level filter is off.
    if matches!(config.get_level_filter(), tracing_core::LevelFilter::OFF) {
        return ok!(GlobalLogFileGuard::new());
    }

    // Try to initialize the tracing system w/ (rolling) file log output.
    config.try_install_global()
}

/// Thread local subscriber, which is thread local, and you can assign different ones to
/// different threads - meant for use in tests.
/// - Logging is **DISABLED** by **default**.
/// - Configure this using [`TracingConfig`] (which supports `Into<TracingConfig>` from
///   multiple argument types). Look at [`TracingConfig`] for default configuration.
/// - [`tracing`] docs for [Thread local tracing subscriber]
///
/// If you don't call this function w/ a value other than
/// [`tracing_core::LevelFilter::OFF`], then logging won't be enabled. It won't matter if
/// you call any of the other logging functions in this module, or directly use the
/// [`tracing::info`!], [`tracing::debug`!], etc. macros.
///
/// Unlike [`try_initialize_logging_global`], this function initializes the logging system
/// per thread. This is useful when you want to have different log levels for different
/// threads, eg in different tests.
///
/// If you don't want to use sophisticated logging, you can use the
/// [`try_fallback_file_log`] function to log messages to a file.
///
/// # Example
///
/// ```no_run
/// # use r3bl_tui::log::{
/// #     TracingConfig, DisplayPreference, WriterConfig,
/// #     try_initialize_logging_thread_local
/// # };
/// fn test_logging_setup() {
///     try_initialize_logging_thread_local(
///        DisplayPreference::Stdout
///     ).expect("conversion error");
///     tracing::info!("This is an info message");
/// }
/// ```
///
/// # Errors
///
/// Returns an error if:
/// - The log file cannot be created or written to
/// - The tracing layers cannot be initialized
///
/// [Thread local tracing subscriber]: tracing::subscriber::set_default
pub fn try_initialize_logging_thread_local(
    arg_options: impl Into<TracingConfig>,
) -> Result<Option<ThreadLocalLogFileGuard>, TracingInitError> {
    let config: TracingConfig = arg_options.into();

    // Early return if the level filter is off.
    if matches!(config.get_level_filter(), tracing_core::LevelFilter::OFF) {
        return Ok(None);
    }

    // Try to initialize the tracing system w/ (rolling) file log output.
    config.try_install_thread_local().map(Some)
}

/// This is a simple function that logs a message to a file. This is meant to be used when
/// there are no other logging facilities available, such as
/// [`try_initialize_logging_global`] or [`try_initialize_logging_thread_local`].
///
/// # Arguments
/// * `file_path` - The path to the file to log to. If `None`, the default path is
///   [`DEFAULT_LOG_FILE_NAME`].
/// * `message` - The message to log.
pub fn try_fallback_file_log(file_path: Option<&Path>, message: &str) {
    let file_path = file_path.unwrap_or(Path::new(DEFAULT_LOG_FILE_NAME));
    let message = if message.ends_with('\n') {
        message.to_string()
    } else {
        format!("{message}\n")
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(file_path) {
        let _unused = file.write_all(message.as_bytes());
    }
}

// XMARK: Elegant Constructor DSL.

/// This module implements the "heavy lifting" for the Elegant Constructor DSL Pattern.
///
/// This enables an elegant, type-safe, and ergonomic DSL for configuring the logging
/// system. By leveraging [`impl Into<TracingConfig>`] and operator overloading (`+`),
/// callers can progressively disclose their configuration needs.
///
/// It implements [`From`] traits to convert various configuration types
/// ([`tracing::Level`], [`WriterConfig`], [`DisplayPreference`], etc) into
/// [`TracingConfig`], and [`Add`] traits to combine them with `+`. This is what allows
/// [`try_initialize_logging_global`] and [`try_initialize_logging_thread_local`] to
/// accept multiple types of inputs via [`impl Into<TracingConfig>`].
///
/// # Architecture: Constructor DSL Tokens vs Storage Types
///
/// 1. **Constructor DSL Tokens / Inputs** ([`tracing::Level`], [`DisplayPreference`],
///    [`WriterConfig`]):
///    - Modular configuration types that can be passed individually or composed via `+`.
///
/// 2. **Canonical Storage Struct** ([`TracingConfig`]):
///    - Aggregates resolved logging parameters used to initialize the tracing subscriber.
///
/// [`impl Into<TracingConfig>`]: TracingConfig
mod impl_elegant_constructor_dsl_pattern {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    impl From<tracing::Level> for TracingConfig {
        fn from(level: tracing::Level) -> TracingConfig {
            TracingConfig {
                level_filter: level.into(),
                writer_config: WriterConfig::File(DEFAULT_LOG_FILE_NAME.to_string()),
            }
        }
    }

    impl From<tracing_core::LevelFilter> for TracingConfig {
        fn from(level_filter: tracing_core::LevelFilter) -> TracingConfig {
            TracingConfig {
                level_filter,
                writer_config: WriterConfig::File(DEFAULT_LOG_FILE_NAME.to_string()),
            }
        }
    }

    impl From<DisplayPreference> for TracingConfig {
        fn from(preferred_display: DisplayPreference) -> TracingConfig {
            TracingConfig {
                level_filter: tracing_core::LevelFilter::DEBUG,
                writer_config: WriterConfig::Display(preferred_display),
            }
        }
    }

    impl From<WriterConfig> for TracingConfig {
        fn from(writer_config: WriterConfig) -> TracingConfig {
            TracingConfig {
                level_filter: tracing_core::LevelFilter::DEBUG,
                writer_config,
            }
        }
    }

    /// Merge two [`TracingConfig`] instances together. This is useful when you want to
    /// combine multiple configurations into one.
    impl Add<TracingConfig> for TracingConfig {
        type Output = Self;

        fn add(self, rhs: Self) -> Self::Output {
            Self {
                level_filter: self.level_filter.max(rhs.level_filter),
                writer_config: match self.writer_config {
                    WriterConfig::None => rhs.writer_config,
                    _ => self.writer_config + rhs.writer_config,
                },
            }
        }
    }

    /// Merge two [`WriterConfig`] instances together. The `rhs` will clobber the `self`
    /// if it has a "some" value. That is, the value in `rhs` has higher specificity.
    ///
    /// Here are some examples:
    /// - `{a: "foo"} + {a: "bar"} = {a: "bar"}`.
    /// - `{a: None } + {a: "bar"} = {a: "bar"}`.
    /// - `{a: "foo"} + {a: None } = {a: "foo"}`.
    ///
    /// If a field is not set (set to `None`) and it is on the `lhs`, it will be
    /// overwritten with a non-`None` value. This is a largely arbitrary decision, but
    /// there has to be a single rule to reason about the code and
    /// convert the configurations.
    impl Add<WriterConfig> for WriterConfig {
        type Output = Self;

        fn add(self, rhs: WriterConfig) -> Self::Output {
            use WriterConfig::{Display, DisplayAndFile, File, None};

            match (self, rhs) {
                // No collision merge.
                (None, wc_rhs) => wc_rhs,
                (wc_lhs, None) => wc_lhs,
                (Display(dp_lhs), File(f_rhs)) => DisplayAndFile(dp_lhs, f_rhs),
                (File(f_lhs), Display(dp_rhs)) => DisplayAndFile(dp_rhs, f_lhs),

                // Collision (rhs has higher specificity). DisplayPreference can't be
                // merged.
                (Display(_dp_lhs), DisplayAndFile(dp_rhs, f_rhs)) => {
                    DisplayAndFile(dp_rhs, f_rhs)
                }

                // Collision (rhs has higher specificity). DisplayPreference can't be
                // merged.
                (Display(_dp_lhs), Display(dp_rhs)) => Display(dp_rhs),

                // Collision (rhs has higher specificity). String can't be merged.
                (File(_f_lhs), File(f_rhs)) => File(f_rhs),

                // Collision (rhs has higher specificity). String can't be merged.
                (File(_f_lhs), DisplayAndFile(dp_rhs, f_rhs)) => {
                    DisplayAndFile(dp_rhs, f_rhs)
                }

                // Collision (rhs has higher specificity). DisplayPreference can't be
                // merged.
                (DisplayAndFile(_dp_lhs, f_rhs), Display(dp_rhs)) => {
                    DisplayAndFile(dp_rhs, f_rhs)
                }

                // Collision (rhs has higher specificity). String can't be merged.
                (DisplayAndFile(dp_lhs, _f_lhs), File(f_rhs)) => {
                    DisplayAndFile(dp_lhs, f_rhs)
                }

                // Collision (rhs has higher specificity). DisplayPreference and String
                // can't be merged.
                (DisplayAndFile(_dp_lhs, _f_lhs), DisplayAndFile(dp_rhs, f_rhs)) => {
                    DisplayAndFile(dp_rhs, f_rhs)
                }
            }
        }
    }

    #[cfg(test)]
    mod tests_add_writer_configs {
        use crate::SharedWriter;

        #[allow(clippy::too_many_lines)]
        #[test]
        fn test_add_writer_configs() {
            use super::*;

            // Underlying data.
            let (line_sender, _) = tokio::sync::mpsc::channel(1_000);
            let shared_writer = SharedWriter::new(line_sender);
            let dp_shared = DisplayPreference::SharedWriter(shared_writer);
            let dp_stdout = DisplayPreference::Stdout;
            let dp_stderr = DisplayPreference::Stderr;
            let fname = "/tmp/r3bl_tui/log.txt".to_string();

            // Setup test configs.
            let none = WriterConfig::None;
            let display_stdout = WriterConfig::Display(dp_stdout.clone());
            let display_stderr = WriterConfig::Display(dp_stderr.clone());
            let display_sharedwriter = WriterConfig::Display(dp_shared.clone());
            let file = WriterConfig::File(fname.clone());
            let display_stdout_and_file =
                WriterConfig::DisplayAndFile(dp_stdout, fname.clone());
            let display_stderr_and_file =
                WriterConfig::DisplayAndFile(dp_stderr, fname.clone());
            let display_sharedwriter_and_file =
                WriterConfig::DisplayAndFile(dp_shared, fname.clone());

            // No collision merge.
            assert_eq!(none.clone() + none.clone(), none);
            assert_eq!(display_stdout.clone() + none.clone(), display_stdout);
            assert_eq!(none.clone() + display_stdout.clone(), display_stdout);
            assert_eq!(
                display_stdout.clone() + display_stderr.clone(),
                display_stderr
            );
            assert_eq!(
                display_stderr.clone() + display_stdout.clone(),
                display_stdout
            );
            assert_eq!(file.clone() + none.clone(), file);
            assert_eq!(none.clone() + file.clone(), file);
            assert_eq!(
                display_stdout_and_file.clone() + none.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                none.clone() + display_stdout_and_file.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                display_stdout_and_file.clone() + display_stderr.clone(),
                display_stderr_and_file
            );
            assert_eq!(
                display_stderr.clone() + display_stdout_and_file.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                display_sharedwriter.clone() + none.clone(),
                display_sharedwriter
            );
            assert_eq!(
                none.clone() + display_sharedwriter.clone(),
                display_sharedwriter
            );
            assert_eq!(
                display_sharedwriter.clone() + display_stdout.clone(),
                display_stdout
            );
            assert_eq!(
                display_stdout.clone() + display_sharedwriter.clone(),
                display_sharedwriter
            );
            assert_eq!(
                display_sharedwriter.clone() + file.clone(),
                display_sharedwriter_and_file.clone()
            );
            assert_eq!(
                file.clone() + display_sharedwriter.clone(),
                display_sharedwriter_and_file.clone()
            );

            // Collision (rhs has higher specificity). DisplayPreference can't be merged.
            assert_eq!(
                display_stdout.clone() + display_stderr_and_file.clone(),
                display_stderr_and_file
            );
            assert_eq!(
                display_stderr_and_file.clone() + display_stdout.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                display_stdout.clone() + display_stderr.clone(),
                display_stderr
            );
            assert_eq!(
                display_stderr.clone() + display_stdout.clone(),
                display_stdout
            );
            assert_eq!(
                display_sharedwriter.clone() + display_stdout_and_file.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                display_stdout_and_file.clone() + display_sharedwriter.clone(),
                display_sharedwriter_and_file
            );

            // Collision (rhs has higher specificity). String can't be merged.
            assert_eq!(
                file.clone() + display_stderr_and_file.clone(),
                display_stderr_and_file
            );
            assert_eq!(
                display_stderr_and_file.clone() + file.clone(),
                display_stderr_and_file
            );
            assert_eq!(
                file.clone() + display_stdout.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                display_stdout_and_file.clone() + file.clone(),
                display_stdout_and_file
            );
            assert_eq!(
                display_sharedwriter_and_file.clone() + file.clone(),
                display_sharedwriter_and_file
            );
            assert_eq!(
                file.clone() + display_sharedwriter_and_file.clone(),
                display_sharedwriter_and_file
            );

            // Collision (rhs has higher specificity). DisplayPreference and String can't
            // be merged.
            assert_eq!(
                display_stdout_and_file.clone() + display_stderr_and_file.clone(),
                display_stderr_and_file
            );
            assert_eq!(
                display_sharedwriter_and_file.clone() + display_stdout_and_file.clone(),
                display_stdout_and_file
            );
        }
    }
}
