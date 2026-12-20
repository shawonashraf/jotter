use jotter::export_bridge::{RenderPayload, RenderedItem, build_svg_map_from_payload};
use jotter_document_core::Document;
use jotter_export_service::{ExportOptions, ExportService};

#[test]
fn export_bridge_assembles_sanitized_svgs_for_html_export() {
    let source = concat!(
        "# Export Math & Diagrams\n\n",
        "Inline $E = mc^2$ formula.\n\n",
        "$$\n\\int_0^1 x^2\\,dx = \\frac{1}{3}\n$$\n\n",
        "```mermaid\n",
        "graph TD;\n",
        "  A-->B;\n",
        "```\n"
    );
    let document = Document::from_utf8(source);
    let before = document.to_bytes();
    let options = ExportOptions::default();

    let assets = ExportService::collect_renderables(&document, &options);
    assert!(
        assets.math.contains(&("E = mc^2".to_string(), false)),
        "expected inline math asset, got {:?}",
        assets.math
    );
    assert!(
        assets
            .math
            .contains(&("\\int_0^1 x^2\\,dx = \\frac{1}{3}".to_string(), true)),
        "expected display math asset, got {:?}",
        assets.math
    );
    assert!(
        assets
            .diagrams
            .contains(&("mermaid".to_string(), "graph TD;\n  A-->B;".to_string())),
        "expected mermaid asset, got {:?}",
        assets.diagrams
    );

    let payload = RenderPayload {
        math: vec![
            RenderedItem {
                source: "E = mc^2".to_string(),
                display: false,
                kind: String::new(),
                svg: concat!(
                    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 40 16\" onload=\"alert(1)\">",
                    "<script>alert(1)</script>",
                    "<a xlink:href=\"javascript:alert(1)\"><text x=\"0\" y=\"12\">E=mc2</text></a>",
                    "</svg>"
                )
                .to_string(),
            },
            RenderedItem {
                source: "\\int_0^1 x^2\\,dx = \\frac{1}{3}".to_string(),
                display: true,
                kind: String::new(),
                svg: "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 120 40\"><text x=\"4\" y=\"24\">1/3</text></svg>"
                    .to_string(),
            },
        ],
        diagrams: vec![RenderedItem {
            source: "graph TD;\n  A-->B;".to_string(),
            display: false,
            kind: "mermaid".to_string(),
            svg: concat!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"mermaid-svg\" viewBox=\"0 0 100 60\">",
                "<rect x=\"10\" y=\"10\" width=\"30\" height=\"20\" onclick=\"steal()\"/>",
                "<text x=\"25\" y=\"24\">A-&gt;B</text>",
                "</svg>"
            )
            .to_string(),
        }],
    };

    let renderer = build_svg_map_from_payload(payload);
    let output = ExportService::export_html_with_renderer(&document, None, &options, &renderer)
        .expect("standalone HTML export should succeed");

    let lower = output.html.to_ascii_lowercase();
    assert!(
        output.html.contains("E=mc2")
            && output.html.contains("1/3")
            && output.html.contains("class=\"mermaid-svg\""),
        "expected all rendered SVG fragments in exported HTML:\n{}",
        output.html
    );
    assert!(
        output.html.matches("<svg ").count() >= 3,
        "expected 3 <svg> elements in exported HTML:\n{}",
        output.html
    );
    assert!(
        !lower.contains("<script"),
        "exported HTML must contain zero <script> tags:\n{}",
        output.html
    );
    assert!(
        !lower.contains("onload="),
        "exported HTML must contain zero onload= handlers:\n{}",
        output.html
    );
    assert!(
        !lower.contains("onclick="),
        "exported HTML must contain zero onclick= handlers:\n{}",
        output.html
    );
    assert!(
        !lower.contains("javascript:"),
        "exported HTML must contain zero javascript: URLs:\n{}",
        output.html
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("<script>")),
        "expected <script> removal recorded in transformations: {:?}",
        output.report.transformations
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("inline event handler")),
        "expected event handler removal recorded in transformations: {:?}",
        output.report.transformations
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("script URL")),
        "expected script URL neutralization recorded in transformations: {:?}",
        output.report.transformations
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("inline math as static SVG")),
        "expected inline math SVG transformation: {:?}",
        output.report.transformations
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("display math as static SVG")),
        "expected display math SVG transformation: {:?}",
        output.report.transformations
    );
    assert!(
        output
            .report
            .transformations
            .iter()
            .any(|entry| entry.contains("mermaid diagram as static SVG")),
        "expected mermaid diagram SVG transformation: {:?}",
        output.report.transformations
    );
    assert_eq!(
        document.to_bytes(),
        before,
        "export must never mutate canonical document bytes"
    );
}
