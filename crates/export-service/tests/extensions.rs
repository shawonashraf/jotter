use std::collections::HashMap;

use jotter_document_core::Document;
use jotter_export_service::{ExportOptions, ExportService, MapSvgRenderer};

fn render(source: &str) -> String {
    let document = Document::from_utf8(source);
    let options = ExportOptions {
        compatibility_dom: true,
        ..ExportOptions::default()
    };
    ExportService::export_html(&document, None, &options)
        .unwrap()
        .html
}

#[test]
fn toc_is_rendered_from_headings_with_stable_ids() {
    let html = render("[toc]\n\n# Hello World\n\n## Hello World\n\n## Café & Tea\n");

    assert!(!html.contains("[toc]"));
    assert!(html.contains("class=\"md-toc"));
    assert!(html.contains("href=\"#hello-world\""));
    assert!(html.contains("href=\"#hello-world-2\""));
    assert!(html.contains("href=\"#caf-tea\""));
    assert!(html.contains("<h1 id=\"hello-world\""));
    assert!(html.contains("<h2 id=\"hello-world-2\""));
    assert!(html.contains("<h2 id=\"caf-tea\""));
}

#[test]
fn gfm_alerts_become_typed_compatibility_blocks() {
    let html = render("> [!NOTE]\n> Useful information.\n\n> [!WARNING]\n> Be careful.\n");

    assert!(html.contains("md-alert-note"));
    assert!(html.contains("md-alert-warning"));
    assert!(html.contains("Useful information."));
    assert!(html.contains("Be careful."));
    assert!(!html.contains("[!NOTE]"));
    assert!(!html.contains("[!WARNING]"));
}

#[test]
fn highlight_super_subscript_and_emoji_render_as_html() {
    let html = render("==marked== H~2~O x^2^ :rocket:\n");

    assert!(html.contains("<mark>marked</mark>"));
    assert!(html.contains("<sub>2</sub>"));
    assert!(html.contains("<sup>2</sup>"));
    assert!(html.contains("🚀"));
    assert!(!html.contains(":rocket:"));
}

#[test]
fn math_renders_as_static_mathml() {
    let html = render("Inline $a^2 + b^2 = c^2$.\n\n$$\\frac{-b \\pm \\sqrt{b^2-4ac}}{2a}$$\n");

    assert!(html.contains("<math"));
    assert!(html.contains("<msup>"));
    assert!(html.contains("<mfrac>"));
    assert!(html.contains("<msqrt>"));
    assert!(html.contains("md-inline-math"));
    assert!(html.contains("md-math-block"));
    assert!(!html.contains("$a^2"));
}

#[test]
fn mermaid_flowcharts_render_to_static_svg() {
    let html = render("```mermaid\ngraph TD\n  A[Start] --> B{Choice}\n  B -->|Yes| C((Done))\n  B -->|No| D[Retry]\n```\n");

    assert!(html.contains("md-diagram-panel"));
    assert!(html.contains("<svg"));
    assert!(html.contains("Start"));
    assert!(html.contains("Choice"));
    assert!(html.contains("Done"));
    assert!(html.contains("Yes"));
    assert!(!html.contains("language-mermaid"));
}

#[test]
fn mermaid_sequence_diagrams_render_to_static_svg() {
    let html = render("```mermaid\nsequenceDiagram\n  participant A as Alice\n  participant B as Bob\n  A->>B: Hello\n  B-->>A: Hi\n```\n");

    assert!(html.contains("<svg"));
    assert!(html.contains("Alice"));
    assert!(html.contains("Bob"));
    assert!(html.contains("Hello"));
    assert!(html.contains("Hi"));
    assert!(!html.contains("sequenceDiagram"));
}

#[test]
fn compatibility_classes_are_added_without_editing_dom() {
    let html = render("# Heading\n\nText with [link](https://example.com).\n\n- [ ] task\n\n```rust\nfn main() {}\n```\n");

    assert!(html.contains("md-heading"));
    assert!(html.contains("md-paragraph"));
    assert!(html.contains("md-link"));
    assert!(html.contains("md-task-list"));
    assert!(html.contains("md-fences"));
    for forbidden in ["contenteditable", "data-jotter", "ProseMirror", "cm-editor"] {
        assert!(!html.contains(forbidden));
    }
}

#[test]
fn collect_renderables_extracts_inline_block_math_and_diagrams() {
    let source = concat!(
        "Inline $a^2+b^2$ math and `$not_math$` code.\n\n",
        "$$\\int x\\,dx$$\n\n",
        "```mermaid\ngraph TD; A-->B;\n```\n\n",
        "```flow\nst=>start\n```\n\n",
        "```rust\nlet x = \"$not_math$\";\n```\n",
    );
    let document = Document::from_utf8(source);
    let assets = ExportService::collect_renderables(&document, &ExportOptions::default());

    assert_eq!(
        assets.math,
        vec![
            ("a^2+b^2".to_string(), false),
            ("\\int x\\,dx".to_string(), true),
        ]
    );
    assert_eq!(
        assets.diagrams,
        vec![
            ("mermaid".to_string(), "graph TD; A-->B;".to_string()),
            ("flow".to_string(), "st=>start".to_string()),
        ]
    );
}

#[test]
fn export_html_injects_sanitized_static_svgs_without_scripts() {
    let source = concat!(
        "Inline $a^2+b^2$.\n\n",
        "$$\\int x\\,dx$$\n\n",
        "```mermaid\ngraph TD; A-->B;\n```\n",
    );
    let document = Document::from_utf8(source);
    let before = document.to_bytes();

    let evil_svg = "<svg onload=\"alert(1)\"><script>evil()</script><path d=\"M0 0\"/></svg>";
    let mut math = HashMap::new();
    math.insert(("a^2+b^2".to_string(), false), evil_svg.to_string());
    math.insert(("\\int x\\,dx".to_string(), true), evil_svg.to_string());
    let mut diagrams = HashMap::new();
    diagrams.insert(
        ("mermaid".to_string(), "graph TD; A-->B;".to_string()),
        evil_svg.to_string(),
    );
    let renderer = MapSvgRenderer { math, diagrams };

    let output = ExportService::export_html_with_renderer(
        &document,
        None,
        &ExportOptions {
            compatibility_dom: true,
            ..ExportOptions::default()
        },
        &renderer,
    )
    .unwrap();

    assert_eq!(document.to_bytes(), before);
    let lower = output.html.to_ascii_lowercase();
    assert!(!lower.contains("<script"), "HTML leaked <script>: {}", output.html);
    assert!(!lower.contains("onload="), "HTML leaked onload=: {}", output.html);
    assert_eq!(
        output.html.matches("<svg><path d=\"M0 0\"/></svg>").count(),
        3,
        "expected sanitized SVG for inline math, block math, and diagram; got: {}",
        output.html
    );
    assert!(output.html.contains("md-inline-math"));
    assert!(output.html.contains("md-math-block"));
    assert!(output.html.contains("md-diagram-panel"));
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("script")),
        "expected script removal recorded in report: {:?}",
        output.report.transformations
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("event handler")),
        "expected event handler removal recorded in report: {:?}",
        output.report.transformations
    );
}

#[test]
fn toc_emits_heading_ids_without_compatibility_dom() {
    let document = Document::from_utf8("[toc]\n\n# Alpha\n\n## Beta\n");
    let output = ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert!(output.html.contains("class=\"md-toc\""));
    assert!(output.html.contains("href=\"#alpha\""));
    assert!(output.html.contains("href=\"#beta\""));
    assert!(
        output.html.contains("<h1 id=\"alpha\">"),
        "missing h1 anchor id for TOC link: {}",
        output.html
    );
    assert!(
        output.html.contains("<h2 id=\"beta\">"),
        "missing h2 anchor id for TOC link: {}",
        output.html
    );
    assert!(!output.html.contains("md-heading"));
}

#[test]
fn export_html_strips_obfuscated_script_uris_in_svg() {
    let document = Document::from_utf8("```mermaid\ngraph TD; A-->B;\n```\n");
    let malicious_svg = concat!(
        "<svg>",
        "<a xlink:href=\"java&#x09;script:alert(1)\"><path d=\"M0 0\"/></a>",
        "<a href=\"javascript&#58;alert(2)\">x</a>",
        "</svg>",
    );
    let mut diagrams = HashMap::new();
    diagrams.insert(
        ("mermaid".to_string(), "graph TD; A-->B;".to_string()),
        malicious_svg.to_string(),
    );
    let renderer = MapSvgRenderer {
        math: HashMap::new(),
        diagrams,
    };

    let output =
        ExportService::export_html_with_renderer(&document, None, &ExportOptions::default(), &renderer)
            .unwrap();

    let lower = output.html.to_ascii_lowercase();
    assert!(output.html.contains("<path d=\"M0 0\"/>"));
    assert!(!lower.contains("xlink:href"), "leaked xlink:href: {}", output.html);
    assert!(!lower.contains("href="), "leaked href=: {}", output.html);
    assert!(!lower.contains("java&#x09;script"), "leaked obfuscated URI: {}", output.html);
    assert!(!lower.contains("javascript"), "leaked javascript URI: {}", output.html);
    assert!(!lower.contains("alert("), "leaked alert payload: {}", output.html);
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("script URL")),
        "expected script URL stripping recorded in report: {:?}",
        output.report.transformations
    );
}