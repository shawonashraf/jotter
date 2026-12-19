//! Editor-text normalization that preserves the canonical document's line
//! endings and BOM. Browser textareas normalize to LF, so the shell must
//! restore the original byte conventions before saving.

use jotter_document_core::{Bom, Document, DocumentError, LineEnding};

pub fn normalize_line_endings(text: &str, ending: LineEnding) -> String {
    let lf = text.replace("\r\n", "\n").replace('\r', "\n");
    match ending {
        LineEnding::CrLf => lf.replace('\n', "\r\n"),
        LineEnding::Cr => lf.replace('\n', "\r"),
        LineEnding::Lf | LineEnding::Mixed | LineEnding::None => lf,
    }
}

/// Build a new canonical document from editor text while preserving the
/// original document's BOM and line-ending style.
pub fn document_from_editor_text(
    original: &Document,
    text: &str,
) -> Result<Document, DocumentError> {
    let normalized = normalize_line_endings(text, original.line_ending());
    if original.bom() == Some(Bom::Utf8) {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(normalized.as_bytes());
        Document::from_bytes(&bytes)
    } else {
        Ok(Document::from_utf8(normalized))
    }
}