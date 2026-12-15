// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! AST navigation, hover, completion, definitions, references, and code actions queries.

use crate::{constants::{lsp_framing, lsp_methods, timing},
            error::McpServerError,
            lsp::{client::RustAnalyzerClient,
                  primitive_types::{LspCharPosition, LspLineNumber},
                  table_types::DocumentUriRef}};
use r3bl_tui::ok;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};

impl RustAnalyzerClient {
    /// A workspace query has no file argument. Refresh just the documents already
    /// opened by this client, using the file URIs produced by `path_to_file_uri`.
    pub(crate) fn refresh_open_documents(&mut self) -> Result<bool, McpServerError> {
        let mut changed = false;
        for (uri, previous) in self.open_documents.clone() {
            let Some(path) = uri.strip_prefix("file://") else {
                continue;
            };
            #[cfg(windows)]
            let path = path.strip_prefix('/').unwrap_or(path);
            match std::fs::read_to_string(path) {
                Ok(text) => {
                    self.open_document(&uri, &text)?;
                    changed |= self.open_documents[&uri] != previous;
                }
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    let params = json!({"textDocument": {"uri": uri}});
                    self.send_notification(lsp_methods::DID_CLOSE, Some(params))?;
                    self.open_documents.remove(&uri);
                    if let Ok(mut cache) = self.diagnostics.lock() {
                        cache.remove(&uri);
                    }
                    changed = true;
                }
                Err(err) => return Err(err.into()),
            }
        }
        Ok(changed)
    }

    /// Open the document once and synchronize subsequent disk edits before querying.
    ///
    /// # Errors
    ///
    /// Returns [`McpServerError`] if reading the file from disk or sending the
    /// notification fails.
    pub fn open_document(
        &mut self,
        uri: DocumentUriRef<'_>,
        content: &str,
    ) -> Result<(), McpServerError> {
        let mut hasher = DefaultHasher::new();
        content.hash(&mut hasher);
        let fingerprint = hasher.finish();
        if let Some(&(version, previous)) = self.open_documents.get(uri) {
            if previous == fingerprint {
                return ok!();
            }
            let next = version + 1;
            let params = json!({
                "textDocument": { "uri": uri, "version": next },
                "contentChanges": [{ "text": content }]
            });
            if let Ok(mut cache) = self.diagnostics.lock() {
                cache.remove(uri);
            }
            self.send_notification(lsp_methods::DID_CHANGE, Some(params))?;
            self.open_documents
                .insert(uri.to_owned(), (next, fingerprint));
            if let Some(include_text) = self.save_include_text {
                let mut save = json!({ "textDocument": { "uri": uri } });
                if include_text {
                    save["text"] = json!(content);
                }
                self.send_notification(lsp_methods::DID_SAVE, Some(save))?;
            }
            return ok!();
        }

        let params = json!({
            "textDocument": {
                "uri": uri,
                "languageId": lsp_framing::RUST_LANGUAGE_ID,
                "version": 1,
                "text": content
            }
        });

        self.send_notification(lsp_methods::DID_OPEN, Some(params))?;
        self.open_documents.insert(uri.to_owned(), (1, fingerprint));

        ok!()
    }

    /// Requests hover type signatures and documentation for a specific file position.
    ///
    /// # Errors
    ///
    /// Returns an error if the LSP request fails.
    pub fn hover(
        &mut self,
        uri: DocumentUriRef<'_>,
        line: LspLineNumber,
        character: LspCharPosition,
    ) -> Result<Value, McpServerError> {
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character }
        });

        self.send_request(lsp_methods::HOVER, Some(params))
    }

    /// Requests symbol definition locations for a specific file position.
    ///
    /// # Errors
    ///
    /// Returns an error if the LSP request fails.
    pub fn definition(
        &mut self,
        uri: DocumentUriRef<'_>,
        line: LspLineNumber,
        character: LspCharPosition,
    ) -> Result<Value, McpServerError> {
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character }
        });

        self.send_request(lsp_methods::DEFINITION, Some(params))
    }

    /// Requests all references to the symbol at a given position across the workspace.
    ///
    /// # Errors
    ///
    /// Returns an error if the LSP request fails.
    pub fn references(
        &mut self,
        uri: DocumentUriRef<'_>,
        line: LspLineNumber,
        character: LspCharPosition,
    ) -> Result<Value, McpServerError> {
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character },
            "context": { "includeDeclaration": true }
        });

        self.send_request(lsp_methods::REFERENCES, Some(params))
    }

    /// Requests context-aware code completion items for a given file position.
    ///
    /// # Errors
    ///
    /// Returns an error if the LSP request fails.
    pub fn completion(
        &mut self,
        uri: DocumentUriRef<'_>,
        line: LspLineNumber,
        character: LspCharPosition,
    ) -> Result<Value, McpServerError> {
        let params = json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character }
        });

        self.send_request(lsp_methods::COMPLETION, Some(params))
    }

    /// Requests document outline symbols (functions, structs, traits, modules).
    ///
    /// # Errors
    ///
    /// Returns an error if the LSP request fails.
    pub fn document_symbols(
        &mut self,
        uri: DocumentUriRef<'_>,
    ) -> Result<Value, McpServerError> {
        let params = json!({
            "textDocument": { "uri": uri }
        });

        self.send_request(lsp_methods::DOCUMENT_SYMBOL, Some(params))
    }

    /// Requests document formatting edits from `rust-analyzer`.
    ///
    /// # Errors
    ///
    /// Returns an error if the LSP request fails.
    pub fn formatting(
        &mut self,
        uri: DocumentUriRef<'_>,
    ) -> Result<Value, McpServerError> {
        let params = json!({
            "textDocument": { "uri": uri },
            "options": {
                "tabSize": timing::DEFAULT_TAB_SIZE,
                "insertSpaces": true
            }
        });

        self.send_request(lsp_methods::FORMATTING, Some(params))
    }

    /// Checks whether an LSP diagnostic intersects the given selection line range.
    pub fn diagnostic_intersects_line_range(
        diag: &Value,
        start_line: LspLineNumber,
        end_line: LspLineNumber,
    ) -> bool {
        let Some(range) = diag.get("range") else {
            return false;
        };
        let Some(diag_start) = range
            .get("start")
            .and_then(|s| s.get("line"))
            .and_then(Value::as_u64)
        else {
            return false;
        };
        let Some(diag_end) = range
            .get("end")
            .and_then(|e| e.get("line"))
            .and_then(Value::as_u64)
        else {
            return false;
        };

        let Ok(diag_start_line) = LspLineNumber::try_from(diag_start) else {
            return false;
        };
        let Ok(diag_end_line) = LspLineNumber::try_from(diag_end) else {
            return false;
        };

        diag_start_line <= end_line && diag_end_line >= start_line
    }

    /// Requests available code actions for a given text range.
    ///
    /// # Errors
    ///
    /// Returns an error if the code actions request fails.
    pub fn code_actions(
        &mut self,
        uri: DocumentUriRef<'_>,
        start_line: LspLineNumber,
        start_char: LspCharPosition,
        end_line: LspLineNumber,
        end_char: LspCharPosition,
    ) -> Result<Value, McpServerError> {
        let diagnostics = self.diagnostics(uri).unwrap_or_else(|_| json!([]));

        let filtered_diagnostics: Vec<Value> =
            diagnostics.as_array().map_or_default(|diags| {
                diags
                    .iter()
                    .filter(|d| {
                        Self::diagnostic_intersects_line_range(d, start_line, end_line)
                    })
                    .cloned()
                    .collect()
            });

        let params = json!({
            "textDocument": { "uri": uri },
            "range": {
                "start": { "line": start_line, "character": start_char },
                "end": { "line": end_line, "character": end_char }
            },
            "context": {
                "diagnostics": filtered_diagnostics,
                "only": [
                    "quickfix",
                    "refactor",
                    "refactor.extract",
                    "refactor.inline",
                    "refactor.rewrite",
                    "source"
                ]
            }
        });

        self.send_request(lsp_methods::CODE_ACTION, Some(params))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_edits_update_an_open_document_once() {
        use std::sync::{Arc, Mutex};

        #[derive(Clone, Default)]
        struct Output(Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Output {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }

            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }

        let out = Output::default();
        let mut client = RustAnalyzerClient::default();
        client.lsp_writer = Some(Box::new(out.clone()));
        let file =
            std::env::temp_dir().join(format!("mcp sync {}.rs", std::process::id()));
        std::fs::write(&file, "one").unwrap();
        let uri = crate::lsp::path_to_file_uri(&file);
        client.open_document(&uri, "one").unwrap();
        client.open_document(&uri, "one").unwrap();
        client
            .diagnostics
            .lock()
            .unwrap()
            .insert(uri.clone(), vec![json!({})]);
        client.open_document(&uri, "two").unwrap();
        assert!(client.diagnostics.lock().unwrap().is_empty());
        assert!(client.refresh_open_documents().unwrap());
        assert!(!client.refresh_open_documents().unwrap());
        std::fs::remove_file(file).unwrap();
        assert!(client.refresh_open_documents().unwrap());
        assert!(client.open_documents.is_empty());
        let bytes = out.0.lock().unwrap();
        let frames = String::from_utf8_lossy(&bytes);
        let messages: Vec<Value> = frames
            .split("Content-Length: ")
            .skip(1)
            .map(|frame| {
                serde_json::from_str(frame.split_once("\r\n\r\n").unwrap().1).unwrap()
            })
            .collect();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["method"], "textDocument/didOpen");
        assert_eq!(messages[3]["method"], "textDocument/didClose");
        for (index, text) in [(1, "two"), (2, "one")] {
            assert_eq!(messages[index]["method"], "textDocument/didChange");
            let params = &messages[index]["params"];
            assert_eq!(params["textDocument"]["version"], index + 1);
            assert_eq!(params["contentChanges"][0]["text"], text);
        }
    }

    #[test]
    fn test_diagnostic_intersects_line_range_contained() {
        let diag = json!({
            "range": {
                "start": { "line": 10, "character": 0 },
                "end": { "line": 12, "character": 5 }
            }
        });
        assert!(RustAnalyzerClient::diagnostic_intersects_line_range(
            &diag, 5, 15
        ));
    }

    #[test]
    fn test_diagnostic_intersects_line_range_overlapping() {
        let diag = json!({
            "range": {
                "start": { "line": 8, "character": 0 },
                "end": { "line": 12, "character": 5 }
            }
        });
        // Selection starts at 10 (inside the diag)
        assert!(RustAnalyzerClient::diagnostic_intersects_line_range(
            &diag, 10, 20
        ));
        // Selection ends at 10 (inside the diag)
        assert!(RustAnalyzerClient::diagnostic_intersects_line_range(
            &diag, 0, 10
        ));
    }

    #[test]
    fn test_diagnostic_intersects_line_range_disjoint() {
        let diag = json!({
            "range": {
                "start": { "line": 10, "character": 0 },
                "end": { "line": 12, "character": 5 }
            }
        });
        // Disjoint before
        assert!(!RustAnalyzerClient::diagnostic_intersects_line_range(
            &diag, 0, 9
        ));
        // Disjoint after
        assert!(!RustAnalyzerClient::diagnostic_intersects_line_range(
            &diag, 13, 20
        ));
    }

    #[test]
    fn test_diagnostic_intersects_line_range_malformed() {
        assert!(!RustAnalyzerClient::diagnostic_intersects_line_range(
            &json!({}),
            0,
            10
        ));
        assert!(!RustAnalyzerClient::diagnostic_intersects_line_range(
            &json!({ "range": null }),
            0,
            10
        ));
        assert!(!RustAnalyzerClient::diagnostic_intersects_line_range(
            &json!({ "range": { "start": {} } }),
            0,
            10
        ));
    }
}
