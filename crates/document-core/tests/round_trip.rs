use std::fs;
use std::path::PathBuf;

use jotter_document_core::{Bom, Document, DocumentError, LineEnding};

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    fs::read(path).expect("synthetic fixture must be readable")
}

#[test]
fn unchanged_documents_are_byte_identical_after_parse_and_serialization() {
    for name in [
        "basic.md",
        "structures.md",
        "unicode.md",
        "crlf.md",
        "bom.md",
        "no-final-newline.md",
        "empty.md",
    ] {
        let bytes = fixture_bytes(name);
        let document = Document::from_bytes(&bytes)
            .unwrap_or_else(|error| panic!("{name} must parse: {error}"));
        assert_eq!(
            document.to_bytes(),
            bytes,
            "{name} must round-trip byte-for-byte"
        );
        assert_eq!(document.as_str().as_bytes(), &bytes[document.bom().map_or(0, |_| 3)..]);
    }
}

#[test]
fn empty_document_has_no_blocks_and_round_trips() {
    let document = Document::from_bytes(b"").unwrap();
    assert!(document.blocks().is_empty());
    assert_eq!(document.to_bytes(), b"");
    assert_eq!(document.line_ending(), LineEnding::None);
    assert!(!document.has_final_newline());
}

#[test]
fn bom_is_preserved_and_not_part_of_editable_source() {
    let bytes = fixture_bytes("bom.md");
    let document = Document::from_bytes(&bytes).unwrap();
    assert_eq!(document.bom(), Some(Bom::Utf8));
    assert!(!document.as_str().starts_with('\u{feff}'));
    assert!(document.as_str().starts_with("# BOM fixture\n"));
    assert_eq!(document.to_bytes(), bytes);
}

#[test]
fn malformed_utf8_is_rejected_by_policy() {
    let error = Document::from_bytes(&[b'#', b' ', 0xff, 0xfe]).unwrap_err();
    assert!(matches!(error, DocumentError::MalformedUtf8 { .. }));
}

#[test]
fn crlf_line_endings_are_preserved() {
    let bytes = fixture_bytes("crlf.md");
    let document = Document::from_bytes(&bytes).unwrap();
    assert_eq!(document.line_ending(), LineEnding::CrLf);
    assert_eq!(document.to_bytes(), bytes);
}

#[test]
fn missing_final_newline_is_preserved() {
    let bytes = fixture_bytes("no-final-newline.md");
    let document = Document::from_bytes(&bytes).unwrap();
    assert!(!document.has_final_newline());
    assert_eq!(document.to_bytes(), bytes);
    assert!(document.as_str().ends_with("without a newline."));
}

#[test]
fn unicode_text_and_emoji_survive_untouched() {
    let bytes = fixture_bytes("unicode.md");
    let document = Document::from_bytes(&bytes).unwrap();
    assert!(document.as_str().contains("中文文本：你好，世界。"));
    assert!(document.as_str().contains("👨‍👩‍👧‍👦"));
    assert!(document.as_str().contains("é"));
    assert_eq!(document.to_bytes(), bytes);
}