use std::fs;
use std::path::PathBuf;

use jotter_document_core::{BlockKind, Document};

fn fixture(name: &str) -> Document {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    Document::from_bytes(&fs::read(path).unwrap()).unwrap()
}

fn find_block(document: &Document, predicate: impl Fn(&BlockKind) -> bool) -> usize {
    document
        .blocks()
        .iter()
        .position(|block| predicate(block.kind()))
        .expect("expected block kind to be present")
}

#[test]
fn front_matter_span_includes_both_delimiters() {
    let document = fixture("structures.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::FrontMatter));
    assert_eq!(index, 0, "front matter must be the first block");
    let text = document.block_text(index).unwrap();
    assert!(text.starts_with("---\ntitle: Synthetic structures\n"));
    assert!(text.ends_with("---\n"));
}

#[test]
fn setext_headings_include_their_underline() {
    let document = fixture("structures.md");
    let headings: Vec<usize> = document
        .blocks()
        .iter()
        .enumerate()
        .filter_map(|(index, block)| match block.kind() {
            BlockKind::Heading { setext: true, .. } => Some(index),
            _ => None,
        })
        .collect();
    assert_eq!(headings.len(), 2);
    assert_eq!(
        document.block_text(headings[0]).unwrap(),
        "Setext Heading\n==============\n"
    );
    assert_eq!(
        document.block_text(headings[1]).unwrap(),
        "Another *setext* heading\n------------------------\n"
    );
}

#[test]
fn fenced_code_span_includes_info_and_closing_fence() {
    let document = fixture("basic.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::CodeBlock { .. }));
    let text = document.block_text(index).unwrap();
    assert!(text.starts_with("```rust\n"));
    assert!(text.contains("println!(\"synthetic\");"));
    assert!(text.ends_with("```\n"));
    assert!(matches!(
        document.block(index).unwrap().kind(),
        BlockKind::CodeBlock { fenced: true, info } if info == "rust"
    ));
}

#[test]
fn raw_html_span_covers_the_whole_block() {
    let document = fixture("structures.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::Html));
    assert_eq!(
        document.block_text(index).unwrap(),
        "<div class=\"synthetic\">\n  <span>raw HTML</span>\n</div>\n"
    );
}

#[test]
fn math_span_covers_both_delimiters() {
    let document = fixture("structures.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::Math));
    assert_eq!(
        document.block_text(index).unwrap(),
        "$$\na^2 + b^2 = c^2\n$$\n"
    );
}

#[test]
fn task_list_span_and_task_count_are_exact() {
    let document = fixture("structures.md");
    let index = find_block(&document, |kind| {
        matches!(kind, BlockKind::List { task_items: 2, .. })
    });
    assert_eq!(
        document.block_text(index).unwrap(),
        "- [ ] open task\n- [x] completed task\n"
    );
}

#[test]
fn table_span_includes_header_delimiter_and_rows() {
    let document = fixture("basic.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::Table));
    assert_eq!(
        document.block_text(index).unwrap(),
        "| Name | Value |\n| :--- | ----: |\n| A    | 1     |\n"
    );
}

#[test]
fn footnote_span_includes_indented_continuation() {
    let document = fixture("structures.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::Footnote { .. }));
    assert_eq!(
        document.block_text(index).unwrap(),
        "[^note]: Footnote text\n    with an indented continuation.\n"
    );
    assert!(matches!(
        document.block(index).unwrap().kind(),
        BlockKind::Footnote { label } if label == "note"
    ));
}

#[test]
fn nested_quote_and_list_keep_exact_outer_and_inner_spans() {
    let document = fixture("structures.md");
    let index = find_block(&document, |kind| matches!(kind, BlockKind::BlockQuote));
    let quote = document.block(index).unwrap();
    assert_eq!(
        document.block_text(index).unwrap(),
        "> Outer quote\n> > Nested quote\n>\n> - nested list item\n"
    );
    assert!(
        quote
            .children()
            .iter()
            .any(|child| matches!(child.kind(), BlockKind::BlockQuote)),
        "nested quote must be parsed as a child block"
    );
    assert!(
        quote
            .children()
            .iter()
            .any(|child| matches!(child.kind(), BlockKind::List { .. })),
        "nested list must be parsed as a child block"
    );
}

#[test]
fn toc_and_thematic_break_are_distinct_blocks() {
    let document = fixture("structures.md");
    assert!(document
        .blocks()
        .iter()
        .any(|block| matches!(block.kind(), BlockKind::Toc)));
    assert!(document
        .blocks()
        .iter()
        .any(|block| matches!(block.kind(), BlockKind::ThematicBreak)));
}

#[test]
fn every_block_span_is_on_a_utf8_boundary_and_covers_the_source() {
    for name in ["basic.md", "structures.md", "unicode.md", "crlf.md"] {
        let document = fixture(name);
        let mut covered = 0;
        for block in document.blocks() {
            let span = block.span();
            assert!(span.start <= span.end);
            assert!(span.end <= document.as_str().len());
            assert!(document.as_str().is_char_boundary(span.start));
            assert!(document.as_str().is_char_boundary(span.end));
            assert_eq!(span.start, covered, "blocks must be contiguous in {name}");
            covered = span.end;
        }
        assert_eq!(covered, document.as_str().len(), "blocks must cover {name}");
    }
}