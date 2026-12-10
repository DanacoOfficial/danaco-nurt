// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::clixml
// Responsibility:   CLIXML for -OutputFormat xml, -InputFormat xml and the results of jobs.
// Dependencies:     nurt_ps_runtime, nurt_ps_cmdlets
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! CLIXML in the facade.
//!
//! The writer and the reader of the format are in
//! `nurt_ps_cmdlets::clixml`; this module adds what the process needs: the
//! document `pwsh -OutputFormat xml` writes to the standard output, the
//! document of an error for the standard error, and the
//! [`nurt_ps_runtime::JobSerializer`] that carries the results of jobs.

use nurt_ps_cmdlets::clixml::{from_clixml, to_clixml, to_clixml_with};
use nurt_ps_runtime::{JobSerializer, RuntimeError, Session, Value};

/// Levels of nested containers written in full, as `Export-Clixml` does by
/// default.
const DEPTH: usize = 2;

/// Namespace of the CLIXML documents.
const NAMESPACE: &str = "http://schemas.microsoft.com/powershell/2004/04";

/// Version of the CLIXML documents.
const VERSION: &str = "1.1.0.1";

/// Serializer of the results of jobs: CLIXML.
pub(crate) struct ClixmlSerializer;

impl JobSerializer for ClixmlSerializer {
    /// Serializes the values to the CLIXML text.
    fn serialize(&self, values: &[Value]) -> Result<String, RuntimeError> {
        Ok(to_clixml(values, DEPTH))
    }

    /// Reads the values from the CLIXML text.
    fn deserialize(&self, text: &str) -> Result<Vec<Value>, RuntimeError> {
        from_clixml(text)
    }
}

/// The document `pwsh -OutputFormat xml` writes for the output of a script:
/// the marker line, the objects and a line break.
pub(crate) fn output_document(session: &mut Session, values: &[Value]) -> String {
    let mut text_of = |value: &Value| session.text_of(value);
    let body = to_clixml_with(values, DEPTH, &mut text_of);
    format!("#< CLIXML\n{body}\n")
}

/// The text of the content of an element: markup characters escaped and
/// every line break written as `_x000D__x000A_`, as PowerShell writes it.
fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => {}
            '\n' => out.push_str("_x000D__x000A_"),
            other => out.push(other),
        }
    }
    out
}

/// The document of a message of the error stream, for the standard error
/// when the output format is XML.
pub(crate) fn error_document(text: &str) -> String {
    format!(
        "#< CLIXML\n<Objs Version=\"{VERSION}\" xmlns=\"{NAMESPACE}\"><S S=\"Error\">{}</S></Objs>\n",
        escape_text(text)
    )
}

/// The values of a CLIXML document read from the standard input
/// (`-InputFormat xml`). The marker line `#< CLIXML` is skipped.
///
/// # Errors
///
/// The error of the reader.
pub(crate) fn read_document(text: &str) -> Result<Vec<Value>, RuntimeError> {
    let body = match text.strip_prefix("#< CLIXML") {
        Some(rest) => rest.trim_start_matches(['\r', '\n']),
        None => text,
    };
    from_clixml(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: escape text escapes markup and line breaks.
    #[test]
    fn escape_text_escapes_markup_and_line_breaks() {
        assert_eq!(escape_text("a<b>&c"), "a&lt;b&gt;&amp;c");
        assert_eq!(
            escape_text("one\r\ntwo\n"),
            "one_x000D__x000A_two_x000D__x000A_"
        );
    }

    /// Covers the case: error document has the marker and the error stream.
    #[test]
    fn error_document_has_the_marker_and_the_error_stream() {
        let document = error_document("boom\n");
        assert!(document.starts_with("#< CLIXML\n<Objs "));
        assert!(document.contains("<S S=\"Error\">boom_x000D__x000A_</S>"));
        assert!(document.ends_with("</Objs>\n"));
    }

    /// Covers the case: the serializer round trips strings.
    #[test]
    fn the_serializer_round_trips_strings() {
        let serializer = ClixmlSerializer;
        let text = serializer
            .serialize(&[Value::from("alpha"), Value::from(7)])
            .unwrap();
        let values = serializer.deserialize(&text).unwrap();
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].as_str(), Some("alpha"));
    }

    /// Covers the case: read document skips the marker line.
    #[test]
    fn read_document_skips_the_marker_line() {
        let text = serializer_text();
        let marked = format!("#< CLIXML\n{text}");
        let values = read_document(&marked).unwrap();
        assert_eq!(values.len(), 1);
    }

    /// Returns the CLIXML text of one string value.
    fn serializer_text() -> String {
        ClixmlSerializer.serialize(&[Value::from("x")]).unwrap()
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
