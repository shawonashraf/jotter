use jotter_document_core::{
    Block, Bom, Document, DocumentError, LineEnding, Patch, RemotePatch,
};
use jotter_md::Flavor;

#[test]
fn untouched_document_is_byte_identical() {
    let cases: &[(&str, &[u8])] = &[
        ("empty", b""),
        ("bom_only", b"\xEF\xBB\xBF"),
        ("lf", b"# Title\n\nBody paragraph.\n"),
        ("crlf", b"# Title\r\n\r\nBody paragraph.\r\n"),
        ("cr", b"# Title\r\rBody paragraph.\r"),
        ("mixed", b"# Title\r\n\nBody paragraph.\r"),
        ("utf8_bom", b"\xEF\xBB\xBF# Title\n\nBody.\n"),
        ("missing_final_newline", b"No newline at EOF"),
        ("trailing_spaces", b"Line with trailing spaces   \n\nNext  \n"),
        ("whitespace_only", b"   \n\n\t\n"),
        (
            "setext_headings",
            b"Heading One\n===========\n\nHeading Two\n-----------\n",
        ),
        (
            "reference_links",
            b"Read [a].\n\n[a]: https://example.com\n",
        ),
        (
            "front_matter",
            b"---\ntitle: Test\ntags: [a, b]\n---\n\nBody.\n",
        ),
        ("math_block", b"$$\na^2 + b^2 = c^2\n$$\n"),
        (
            "raw_html",
            b"<div class=\"note\">\n  <span>raw</span>\n</div>\n",
        ),
    ];

    for (name, raw) in cases {
        let doc = Document::from_bytes(raw).unwrap_or_else(|err| {
            panic!("case {name} failed to parse: {err}");
        });
        assert_eq!(doc.to_bytes(), *raw, "case {name} must stay byte-identical");
    }

    let empty = Document::from_bytes(b"").unwrap();
    assert_eq!(empty.bom(), None);
    assert_eq!(empty.line_ending(), LineEnding::None);
    assert!(!empty.has_final_newline());
    assert_eq!(empty.as_str(), "");

    let no_nl = Document::from_bytes(b"No newline at EOF").unwrap();
    assert_eq!(no_nl.line_ending(), LineEnding::None);
    assert!(!no_nl.has_final_newline());

    let lf = Document::from_bytes(b"Hello\n").unwrap();
    assert_eq!(lf.line_ending(), LineEnding::Lf);
    assert!(lf.has_final_newline());

    let crlf = Document::from_bytes(b"Hello\r\n").unwrap();
    assert_eq!(crlf.line_ending(), LineEnding::CrLf);
    assert!(crlf.has_final_newline());

    let cr = Document::from_bytes(b"Hello\r").unwrap();
    assert_eq!(cr.line_ending(), LineEnding::Cr);
    assert!(cr.has_final_newline());

    let mixed = Document::from_bytes(b"Hello\r\nWorld\n").unwrap();
    assert_eq!(mixed.line_ending(), LineEnding::Mixed);
    assert!(mixed.has_final_newline());
}

#[test]
fn malformed_utf8_is_rejected() {
    let err = Document::from_bytes(b"ok\xffbad").unwrap_err();
    assert_eq!(
        err,
        DocumentError::MalformedUtf8 {
            valid_up_to: 2,
            error_len: Some(1),
        }
    );

    let bom_err = Document::from_bytes(b"\xEF\xBB\xBF\x80").unwrap_err();
    assert!(matches!(
        bom_err,
        DocumentError::MalformedUtf8 {
            valid_up_to: 0,
            error_len: Some(1),
        }
    ));
}

#[test]
fn single_block_patch_preserves_crlf_bom_and_untouched_blocks() {
    let body = concat!(
        "# Title 你好 👨‍👩‍👧‍👦\r\n\r\n",
        "Middle block with [a]\r\n\r\n",
        "[a]: https://example.com\r\n",
    );
    let mut raw = vec![0xEF, 0xBB, 0xBF];
    raw.extend_from_slice(body.as_bytes());

    let mut doc = Document::from_bytes(&raw).unwrap();
    assert_eq!(doc.bom(), Some(Bom::Utf8));
    assert_eq!(doc.line_ending(), LineEnding::CrLf);
    assert_eq!(doc.blocks().len(), 3);

    let original_block_0 = doc.blocks()[0].clone();
    let original_block_2 = doc.blocks()[2].clone();

    let next_version = doc
        .apply(&Patch {
            base_version: 0,
            start: 1,
            delete: 1,
            insert: vec!["Updated\nline".into()],
        })
        .unwrap();

    assert_eq!(next_version, 1);
    assert_eq!(doc.version(), 1);
    assert_eq!(doc.bom(), Some(Bom::Utf8));
    assert_eq!(doc.line_ending(), LineEnding::CrLf);
    assert_eq!(doc.blocks()[0], original_block_0);
    assert_eq!(
        doc.blocks()[1],
        Block {
            text: "Updated\r\nline".into(),
            sep: "\r\n\r\n".into(),
        }
    );
    assert_eq!(doc.blocks()[2], original_block_2);

    let expected_body = concat!(
        "# Title 你好 👨‍👩‍👧‍👦\r\n\r\n",
        "Updated\r\nline\r\n\r\n",
        "[a]: https://example.com\r\n",
    );
    assert_eq!(doc.as_str(), expected_body);

    let mut expected_bytes = vec![0xEF, 0xBB, 0xBF];
    expected_bytes.extend_from_slice(expected_body.as_bytes());
    assert_eq!(doc.to_bytes(), expected_bytes);
}

#[test]
fn stale_version_and_out_of_range_patch_rejected() {
    let mut doc = Document::from_utf8("First\n\nSecond\n");
    assert_eq!(doc.version(), 0);

    let stale = doc
        .apply(&Patch {
            base_version: 9,
            start: 0,
            delete: 1,
            insert: vec!["Edit".into()],
        })
        .unwrap_err();
    assert_eq!(stale, DocumentError::StaleVersion { base: 9, current: 0 });

    let out_of_range = doc
        .apply(&Patch {
            base_version: 0,
            start: 1,
            delete: 2,
            insert: vec!["Edit".into()],
        })
        .unwrap_err();
    assert_eq!(
        out_of_range,
        DocumentError::OutOfRange {
            start: 1,
            delete: 2,
            len: 2,
        }
    );

    let overflow = doc
        .apply(&Patch {
            base_version: 0,
            start: usize::MAX,
            delete: 1,
            insert: vec!["Edit".into()],
        })
        .unwrap_err();
    assert_eq!(
        overflow,
        DocumentError::OutOfRange {
            start: usize::MAX,
            delete: 1,
            len: 2,
        }
    );

    let nul = doc
        .apply(&Patch {
            base_version: 0,
            start: 0,
            delete: 1,
            insert: vec!["bad\0text".into()],
        })
        .unwrap_err();
    assert!(matches!(nul, DocumentError::InvalidReplacement(_)));
    assert_eq!(doc.version(), 0);
    assert_eq!(doc.as_str(), "First\n\nSecond\n");

    let ctrl = doc
        .replace_all("bad\x07text\n", &Flavor::default())
        .unwrap_err();
    assert!(matches!(ctrl, DocumentError::InvalidReplacement(_)));
    assert_eq!(doc.version(), 0);
    assert_eq!(doc.as_str(), "First\n\nSecond\n");
}

#[test]
fn replace_all_computes_minimal_remote_patch() {
    let flavor = Flavor::default();
    let mut doc = Document::from_utf8("Alpha\n\nBeta\n\nGamma\n");
    let updated = "Alpha\n\nBeta updated\n\nGamma\n";

    let patch = doc.replace_all(updated, &flavor).unwrap();
    assert_eq!(patch.version, 1);
    assert_eq!(patch.start, 1);
    assert_eq!(patch.delete, 1);
    assert_eq!(patch.insert.len(), 1);
    assert_eq!(patch.insert[0].kind, "paragraph");
    assert_eq!(patch.insert[0].text_content(), "Beta updated");

    assert_eq!(doc.version(), 1);
    assert_eq!(doc.as_str(), updated);
    assert_eq!(doc.line_ending(), LineEnding::Lf);
    assert_eq!(doc.blocks().len(), 3);
    assert_eq!(doc.blocks()[1].text, "Beta updated");

    let crlf_updated = "Alpha\r\n\r\nBeta updated\r\n\r\nGamma\r\n";
    let crlf_patch = doc.replace_all(crlf_updated, &flavor).unwrap();
    assert_eq!(crlf_patch.version, 2);
    assert_eq!(crlf_patch.delete, 0);
    assert!(crlf_patch.insert.is_empty());
    assert_eq!(doc.line_ending(), LineEnding::CrLf);
    assert_eq!(doc.as_str(), crlf_updated);
}

#[test]
fn dirty_and_mark_saved_tracking() {
    let mut doc = Document::from_utf8("One\n\nTwo\n");
    assert!(!doc.is_dirty());

    let v1 = doc
        .apply(&Patch {
            base_version: 0,
            start: 0,
            delete: 1,
            insert: vec!["One edited".into()],
        })
        .unwrap();
    assert!(doc.is_dirty());

    doc.mark_saved(v1);
    assert!(!doc.is_dirty());

    let remote = doc
        .replace_all("One edited\n\nTwo edited\n", &Flavor::default())
        .unwrap();
    assert_eq!(remote.version, doc.version());
    assert!(doc.is_dirty());

    doc.mark_saved(doc.version());
    assert!(!doc.is_dirty());
}

#[test]
fn patch_and_remote_patch_use_camel_case_json() {
    let patch = Patch {
        base_version: 3,
        start: 1,
        delete: 2,
        insert: vec!["x".into()],
    };
    let json = serde_json::to_value(&patch).unwrap();
    assert_eq!(json["baseVersion"], 3);
    assert!(json.get("base_version").is_none());

    let remote = RemotePatch {
        version: 4,
        start: 0,
        delete: 1,
        insert: vec![],
    };
    let rjson = serde_json::to_value(&remote).unwrap();
    assert_eq!(rjson["version"], 4);
    assert_eq!(rjson["start"], 0);
    assert_eq!(rjson["delete"], 1);
    assert_eq!(rjson["insert"], serde_json::json!([]));
}

#[test]
fn apply_appends_separates_and_normalizes_cr() {
    let mut doc = Document::from_utf8("# Heading\nParagraph\n");
    assert_eq!(doc.blocks().len(), 2);

    // Replacing heading with a paragraph must insert a blank line so blocks stay apart.
    doc.apply(&Patch {
        base_version: 0,
        start: 0,
        delete: 1,
        insert: vec!["Now paragraph".into()],
    })
    .unwrap();
    assert_eq!(doc.as_str(), "Now paragraph\n\nParagraph\n");

    // Appending at end carries the final newline to the new final block.
    doc.apply(&Patch {
        base_version: 1,
        start: 2,
        delete: 0,
        insert: vec!["Tail".into()],
    })
    .unwrap();
    assert_eq!(doc.as_str(), "Now paragraph\n\nParagraph\n\nTail\n");

    // Bare CR document normalizes inserted LF and block separator to CR.
    let mut cr_doc = Document::from_utf8("First\r");
    cr_doc
        .apply(&Patch {
            base_version: 0,
            start: 0,
            delete: 1,
            insert: vec!["Line A\nLine B".into(), "Second".into()],
        })
        .unwrap();
    assert_eq!(cr_doc.line_ending(), LineEnding::Cr);
    assert_eq!(cr_doc.as_str(), "Line A\rLine B\r\rSecond\r");
}
