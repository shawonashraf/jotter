use jotter::text::{document_from_editor_text, normalize_line_endings};
use jotter_document_core::{Bom, Document, LineEnding};

#[test]
fn normalizes_editor_text_to_the_document_line_ending() {
    assert_eq!(
        normalize_line_endings("a\r\nb\rc\n", LineEnding::CrLf),
        "a\r\nb\r\nc\r\n"
    );
    assert_eq!(
        normalize_line_endings("a\r\nb\rc\n", LineEnding::Lf),
        "a\nb\nc\n"
    );
    assert_eq!(
        normalize_line_endings("a\nb\n", LineEnding::Cr),
        "a\rb\r"
    );
}

#[test]
fn editor_round_trip_preserves_crlf_and_bom() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"# Title\r\n\r\nold\r\n");
    let original = Document::from_bytes(&bytes).unwrap();

    let edited = document_from_editor_text(&original, "# Title\n\nnew\n").unwrap();

    assert_eq!(edited.bom(), Some(Bom::Utf8));
    assert_eq!(edited.line_ending(), LineEnding::CrLf);
    assert_eq!(
        edited.to_bytes(),
        [vec![0xEF, 0xBB, 0xBF], b"# Title\r\n\r\nnew\r\n".to_vec()].concat()
    );
}

#[test]
fn editor_round_trip_without_bom_does_not_add_one() {
    let original = Document::from_utf8("old\n");
    let edited = document_from_editor_text(&original, "new\n").unwrap();
    assert_eq!(edited.bom(), None);
    assert_eq!(edited.to_bytes(), b"new\n");
}