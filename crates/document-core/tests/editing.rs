use std::fs;
use std::path::PathBuf;

use jotter_document_core::{BlockKind, Document, DocumentError};

fn fixture_bytes(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    fs::read(path).unwrap()
}

fn first_paragraph(document: &Document) -> usize {
    document
        .blocks()
        .iter()
        .position(|block| matches!(block.kind(), BlockKind::Paragraph))
        .unwrap()
}

#[test]
fn editing_one_block_changes_only_that_blocks_bytes() {
    let original = fixture_bytes("basic.md");
    let mut document = Document::from_bytes(&original).unwrap();
    let index = first_paragraph(&document);
    let span = document.block(index).unwrap().span();

    let mut expected = original.clone();
    expected.splice(span.clone(), b"A replacement paragraph.\n".iter().copied());

    document
        .replace_block(index, "A replacement paragraph.")
        .unwrap();

    assert_eq!(document.to_bytes(), expected);
    assert_eq!(&document.to_bytes()[..span.start], &original[..span.start]);
    assert_eq!(
        &document.to_bytes()[span.start + b"A replacement paragraph.\n".len()..],
        &original[span.end..]
    );
}

#[test]
fn replacing_a_block_in_crlf_document_uses_crlf() {
    let original = fixture_bytes("crlf.md");
    let mut document = Document::from_bytes(&original).unwrap();
    let index = first_paragraph(&document);
    let span = document.block(index).unwrap().span();
    assert_eq!(
        &original[span.clone()],
        b"First line.\r\nSecond line with **bold**.\r\n"
    );

    document.replace_block(index, "Replacement line.").unwrap();

    let mut expected = original.clone();
    expected.splice(span, b"Replacement line.\r\n".iter().copied());
    assert_eq!(document.to_bytes(), expected);
}

#[test]
fn replacement_at_eof_without_final_newline_does_not_add_one() {
    let original = fixture_bytes("no-final-newline.md");
    let mut document = Document::from_bytes(&original).unwrap();
    let last = document.blocks().len() - 1;
    let span = document.block(last).unwrap().span();
    assert_eq!(span.end, document.as_str().len());

    document.replace_block(last, "New final paragraph.").unwrap();

    assert!(document.as_str().ends_with("New final paragraph."));
    assert!(!document.has_final_newline());
    assert!(!document.to_bytes().ends_with(b"\n"));
}

#[test]
fn untouched_blocks_keep_exact_bytes_after_an_edit() {
    let original = fixture_bytes("structures.md");
    let mut document = Document::from_bytes(&original).unwrap();
    let before: Vec<(usize, Vec<u8>)> = document
        .blocks()
        .iter()
        .enumerate()
        .map(|(index, block)| {
            let span = block.span();
            (index, original[span].to_vec())
        })
        .collect();

    let target = document
        .blocks()
        .iter()
        .position(|block| matches!(block.kind(), BlockKind::Paragraph))
        .unwrap();
    document.replace_block(target, "Changed only here.").unwrap();

    for (index, bytes) in before {
        if index == target {
            continue;
        }
        let span = document.block(index).unwrap().span();
        assert_eq!(&document.to_bytes()[span], &bytes[..], "block {index} changed");
    }
}

#[test]
fn replacing_a_block_with_multiple_lines_reparses_the_document() {
    let mut document = Document::from_utf8("# Title\n\nold paragraph\n");
    let index = first_paragraph(&document);
    document
        .replace_block(index, "new paragraph\n\n- a\n- b")
        .unwrap();
    assert_eq!(
        document.as_str(),
        "# Title\n\nnew paragraph\n\n- a\n- b\n"
    );
    assert!(document
        .blocks()
        .iter()
        .any(|block| matches!(block.kind(), BlockKind::List { .. })));
}

#[test]
fn invalid_block_index_is_an_error_and_does_not_mutate() {
    let mut document = Document::from_utf8("text\n");
    let before = document.to_bytes();
    let error = document.replace_block(99, "nope").unwrap_err();
    assert!(matches!(
        error,
        DocumentError::BlockIndexOutOfBounds { index: 99, .. }
    ));
    assert_eq!(document.to_bytes(), before);
}

#[test]
fn replacement_rejects_malformed_control_bytes() {
    let mut document = Document::from_utf8("text\n");
    let error = document.replace_block(0, "bad\u{0}text").unwrap_err();
    assert!(matches!(error, DocumentError::InvalidReplacement(_)));
    assert_eq!(document.as_str(), "text\n");
}