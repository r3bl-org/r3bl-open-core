// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Core client structure and lifecycle state machine for `rust-analyzer`.

use crate::{constants::lsp_methods,
            error::McpServerError,
            lsp::{protocol::{primitive_types::{JsonRpcRequestId, LspWriter},
                             readiness_types::ServerReadiness,
                             table_types::{DocumentUri, SafeDiagnosticsTable,
                                           SafePendingRequestsTable}},
                  readiness_monitor::ServerReadinessMonitor}};
use r3bl_tui::ok;
use serde_json::json;
use std::{fmt::{self, Debug},
          path::{Component, Path, PathBuf},
          process::Child,
          sync::Arc};

/// Synchronous JSON-RPC translation client that communicates with a background
/// `rust-analyzer` child process. Construct via [`Self::new`].
///
/// All fields are private or scoped to `pub(in crate::lsp)` so construction always
/// canonicalizes `workspace_root` via [`resolve_to_canonical_path`] and child-process
/// lifecycle remains managed by [`Self::try_start`], [`Self::shutdown`], and [`Drop`].
pub struct RustAnalyzerClient {
    /// Canonical workspace root directory.
    pub(in crate::lsp) workspace_root: PathBuf,

    /// Handle to the spawned `rust-analyzer` child process.
    rust_analyzer_child_proc: Option<Child>,

    /// Thread-safe registry mapping in-flight JSON-RPC request IDs to single-use reply
    /// channels.
    pub(in crate::lsp) pending_requests: SafePendingRequestsTable,

    /// Monotonically increasing request ID counter.
    pub(in crate::lsp) request_id: JsonRpcRequestId,

    /// Thread-safe writer handle to `rust-analyzer` [`stdin`].
    ///
    /// [`stdin`]: std::io::stdin
    pub(in crate::lsp) lsp_writer: Option<LspWriter>,

    /// Current handshake state with the language server.
    handshake_status: HandshakeStatus,

    /// Set of document URIs currently opened via `textDocument/didOpen`.
    pub(in crate::lsp) open_documents: Vec<DocumentUri>,

    /// Cache of compiler diagnostics received via `textDocument/publishDiagnostics`
    /// notifications, keyed by document URI.
    pub(in crate::lsp) diagnostics: SafeDiagnosticsTable,

    /// Live server readiness and indexing status monitor.
    readiness_monitor: Arc<ServerReadinessMonitor>,
}

/// Lifecycle state of the Language Server Protocol (LSP) handshake with `rust-analyzer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandshakeStatus {
    /// Handshake has not yet started or has completed shutdown.
    #[default]
    Uninitialized,
    /// Handshake has completed successfully and the client is ready for LSP queries.
    Initialized,
}

impl Debug for RustAnalyzerClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RustAnalyzerClient")
            .field("workspace_root", &self.workspace_root)
            .field("handshake_status", &self.handshake_status)
            .finish_non_exhaustive()
    }
}

/// Canonicalizes a workspace path with a fallback to resolving relative to the current
/// working directory. On Windows, verbatim UNC prefixes (`\\?\`) are stripped for
/// compatibility with tools and language servers.
#[must_use]
pub fn resolve_to_canonical_path(path: &Path) -> PathBuf {
    let canonical = path.canonicalize().unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from(Component::CurDir.as_os_str()))
                .join(path)
        }
    });

    #[cfg(windows)]
    {
        let s = canonical.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }

    canonical
}

/// Converts a path to a valid RFC 3986 `file://` URI string.
/// On Windows, backslashes are converted to forward slashes and prefixed with `file:///`.
#[must_use]
pub fn path_to_file_uri(path: &Path) -> String {
    let path_buf = resolve_to_canonical_path(path);
    let s = path_buf.to_string_lossy();
    #[cfg(windows)]
    {
        let normalized = s.replace('\\', "/");
        if normalized.starts_with('/') {
            format!("file://{normalized}")
        } else {
            format!("file:///{normalized}")
        }
    }
    #[cfg(not(windows))]
    {
        if s.starts_with('/') {
            format!("file://{s}")
        } else {
            format!("file:///{s}")
        }
    }
}

impl RustAnalyzerClient {
    /// Creates a new `RustAnalyzerClient` instance targeting the specified workspace
    /// root, canonicalizing `workspace_root` via [`resolve_to_canonical_path`] so
    /// `file://` URIs match `rust-analyzer`'s workspace root.
    #[must_use]
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            workspace_root: resolve_to_canonical_path(&workspace_root),
            rust_analyzer_child_proc: None,
            pending_requests: SafePendingRequestsTable::default(),
            request_id: JsonRpcRequestId::default(),
            lsp_writer: None,
            handshake_status: HandshakeStatus::default(),
            open_documents: Vec::new(),
            diagnostics: SafeDiagnosticsTable::default(),
            readiness_monitor: Arc::new(ServerReadinessMonitor::default()),
        }
    }

    /// Returns `true` if the background `rust-analyzer` process is currently running and
    /// initialized.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.handshake_status == HandshakeStatus::Initialized
            && self.rust_analyzer_child_proc.is_some()
    }

    /// Spawns the `rust-analyzer` subprocess, starts the background I/O reader threads,
    /// and performs the initial LSP initialization handshake.
    ///
    /// # Errors
    ///
    /// Returns [`McpServerError`] if the binary cannot be found, process spawning fails,
    /// or the initialization handshake times out.
    pub fn try_start(&mut self) -> Result<(), McpServerError> {
        if self.is_running() {
            return ok!();
        }

        let ra_path = Self::try_locate_rust_analyzer_binary()?;
        let mut child = self.try_spawn_rust_analyzer_child_process(&ra_path)?;

        let lsp_stdin = child.stdin.take().ok_or_else(|| {
            McpServerError::ProcessPipe("Failed to capture stdin".to_string())
        })?;
        let lsp_stdout = child.stdout.take().ok_or_else(|| {
            McpServerError::ProcessPipe("Failed to capture stdout".to_string())
        })?;
        let lsp_stderr = child.stderr.take().ok_or_else(|| {
            McpServerError::ProcessPipe("Failed to capture stderr".to_string())
        })?;

        self.lsp_writer = Some(Box::new(lsp_stdin));
        self.rust_analyzer_child_proc = Some(child);

        // Spawn background reader threads.
        let _stderr_handle = Self::spawn_stderr_reader_thread(lsp_stderr);
        let _stdout_handle = Self::spawn_stdout_reader_thread(
            lsp_stdout,
            Arc::clone(&self.pending_requests),
            Arc::clone(&self.diagnostics),
            Arc::clone(&self.readiness_monitor),
        );

        // Perform LSP handshake.
        self.initialize()?;

        ok!()
    }

    /// Sends the LSP `initialize` request and subsequent `initialized` notification to
    /// complete the protocol startup handshake.
    fn initialize(&mut self) -> Result<(), McpServerError> {
        let workspace_uri = path_to_file_uri(&self.workspace_root);
        let current_pid = std::process::id();

        let init_params = json!({
            "processId": current_pid,
            "rootUri": workspace_uri,
            "workspaceFolders": [
                {
                    "uri": workspace_uri,
                    "name": self.workspace_root.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                }
            ],
            "initializationOptions": {
                "checkOnSave": false,
                "diagnostics": {
                    "enable": true
                },
                "cargo": {
                    "loadOutDirsFromCheck": true
                },
                "procMacro": {
                    "enable": true
                }
            },
            "capabilities": {
                "experimental": {
                    "serverStatusNotification": true
                },
                "textDocument": {
                    "hover": {
                        "contentFormat": ["markdown", "plaintext"]
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": true
                        }
                    },
                    "definition": {
                        "linkSupport": true
                    },
                    "references": {},
                    "documentSymbol": {},
                    "codeAction": {
                        "codeActionLiteralSupport": {
                            "codeActionKind": {
                                "valueSet": [
                                    "quickfix",
                                    "refactor",
                                    "refactor.extract",
                                    "refactor.inline",
                                    "refactor.rewrite",
                                    "source",
                                    "source.organizeImports"
                                ]
                            }
                        },
                        "resolveSupport": {
                            "properties": ["edit"]
                        }
                    },
                    "publishDiagnostics": {
                        "relatedInformation": true,
                        "tagSupport": {
                            "valueSet": [1, 2]
                        }
                    },
                    "formatting": {},
                    "diagnostic": {
                        "dynamicRegistration": false,
                        "relatedDocumentSupport": false
                    }
                },
                "workspace": {
                    "didChangeConfiguration": {
                        "dynamicRegistration": false
                    },
                    "diagnostics": {
                        "refreshSupport": false
                    }
                }
            }
        });

        self.try_send_request(lsp_methods::INITIALIZE, Some(init_params))?;
        self.try_send_notification(lsp_methods::INITIALIZED, Some(json!({})))?;

        // Request workspace reload to trigger initial check.
        let _ignored = self.try_send_request("rust-analyzer/reloadWorkspace", None);

        self.handshake_status = HandshakeStatus::Initialized;
        ok!()
    }

    /// Waits until `rust-analyzer` finishes indexing (`is_indexed == true`) or until the
    /// specified timeout expires.
    ///
    /// Returns the latest [`ServerReadiness`] snapshot.
    #[must_use]
    pub fn wait_until_indexed(&self, timeout: std::time::Duration) -> ServerReadiness {
        self.readiness_monitor.wait_until_indexed(timeout)
    }

    /// Sets the server readiness state directly for unit testing.
    #[cfg(test)]
    pub fn set_readiness_for_test(&self, readiness: ServerReadiness) {
        self.readiness_monitor.update(readiness);
    }

    /// Shuts down the LSP session cleanly and terminates the background child process.
    ///
    /// # Errors
    ///
    /// Returns [`McpServerError`] if sending the shutdown request fails.
    pub fn shutdown(&mut self) -> Result<(), McpServerError> {
        if self.handshake_status == HandshakeStatus::Initialized {
            let _ignored_shutdown = self.try_send_request(lsp_methods::SHUTDOWN, None);
            let _ignored_exit = self.try_send_notification(lsp_methods::EXIT, None);
        }

        self.lsp_writer = None;

        if let Some(mut child_proc) = self.rust_analyzer_child_proc.take() {
            let _ignored_kill = child_proc.kill();
            let _ignored_wait = child_proc.wait();
        }

        self.open_documents.clear();
        if let Ok(mut diag_guard) = self.diagnostics.lock() {
            diag_guard.clear();
        }
        self.readiness_monitor.reset();
        self.handshake_status = HandshakeStatus::Uninitialized;
        ok!()
    }
}

impl Drop for RustAnalyzerClient {
    fn drop(&mut self) { let _ignored_shutdown = self.shutdown(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lsp::readiness_types::IndexingStatus;

    #[test]
    fn test_resolve_to_canonical_path_relative_and_absolute() {
        let current_dir = std::env::current_dir().unwrap();
        let canonical_current =
            resolve_to_canonical_path(Path::new(Component::CurDir.as_os_str()));
        assert_eq!(canonical_current, resolve_to_canonical_path(&current_dir));

        let non_existent = std::env::temp_dir().join("non_existent_folder_abc123");
        let fallback = resolve_to_canonical_path(&non_existent);
        assert_eq!(fallback, non_existent);
    }

    #[test]
    fn test_client_new_initial_state() {
        let client =
            RustAnalyzerClient::new(PathBuf::from(Component::CurDir.as_os_str()));
        assert_eq!(client.handshake_status, HandshakeStatus::Uninitialized);
        assert!(!client.is_running());
        assert!(client.open_documents.is_empty());
    }

    #[test]
    fn test_wait_until_indexed_already_indexed() {
        let client =
            RustAnalyzerClient::new(PathBuf::from(Component::CurDir.as_os_str()));
        client.set_readiness_for_test(ServerReadiness {
            status: IndexingStatus::Complete,
            health: "ok".to_string(),
            message: None,
        });

        let status = client.wait_until_indexed(std::time::Duration::from_millis(50));
        assert_eq!(status.status, IndexingStatus::Complete);
        assert_eq!(status.health, "ok");
    }

    #[test]
    fn test_wait_until_indexed_timeout_when_not_indexed() {
        let client =
            RustAnalyzerClient::new(PathBuf::from(Component::CurDir.as_os_str()));
        // Remains status == IndexingStatus::InProgress
        let status = client.wait_until_indexed(std::time::Duration::from_millis(20));
        assert_eq!(status.status, IndexingStatus::InProgress);
        assert_eq!(status.health, "ok");
    }

    #[test]
    fn test_wait_until_indexed_signaled_by_background_thread() {
        let client =
            RustAnalyzerClient::new(PathBuf::from(Component::CurDir.as_os_str()));
        let monitor = Arc::clone(&client.readiness_monitor);

        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(15));
            monitor.update(ServerReadiness {
                status: IndexingStatus::Complete,
                health: "ok".to_string(),
                message: None,
            });
        });

        let status = client.wait_until_indexed(std::time::Duration::from_millis(500));
        assert_eq!(status.status, IndexingStatus::Complete);
    }
}
