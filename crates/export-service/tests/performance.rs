use std::time::Instant;

use jotter_document_core::Document;
use jotter_export_service::{ExportOptions, ExportService};

fn large_document() -> String {
    let mut source = String::from("# Performance Fixture\n\n");
    for index in 0..1_000 {
        source.push_str(&format!(
            "Paragraph {index} with **bold**, *italic*, `code`, and [a link](https://example.com/{index}).\n\n"
        ));
        if index % 100 == 0 {
            source.push_str("| A | B |\n| --- | --- |\n| 1 | 2 |\n\n");
        }
    }
    source
}

#[test]
fn large_document_html_export_meets_candidate_budget() {
    let source = large_document();
    let start = Instant::now();
    let document = Document::from_utf8(&source);
    let output = ExportService::export_html(
        &document,
        None,
        &ExportOptions {
            compatibility_dom: true,
            ..ExportOptions::default()
        },
    )
    .unwrap();
    let elapsed = start.elapsed();

    assert!(output.html.len() > source.len());
    assert!(output.html.contains("Paragraph 999"));
    eprintln!(
        "large HTML export: {} bytes in {elapsed:?}",
        output.html.len()
    );
    assert!(
        elapsed.as_secs() < 5,
        "candidate budget is 5 seconds, took {elapsed:?}"
    );
}