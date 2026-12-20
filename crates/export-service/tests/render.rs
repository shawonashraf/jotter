use jotter_document_core::Document;
use jotter_export_service::{
    ExportOptions, ExportService, ImageOptions, PdfOptions,
};

fn document() -> Document {
    Document::from_utf8(
        "# Export Heading\n\nClean **PDF** text with ==highlight==.\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n> [!NOTE]\n> Exported alert.\n\n```mermaid\ngraph LR\n  A[Start] --> B[Done]\n```\n",
    )
}

fn options() -> ExportOptions {
    ExportOptions {
        compatibility_dom: true,
        ..ExportOptions::default()
    }
}

fn browser_available() -> bool {
    if std::env::var_os("JOTTER_EDGE_PATH").is_some() {
        return true;
    }
    [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]
    .iter()
    .any(|path| std::path::Path::new(path).is_file())
        || ["msedge", "microsoft-edge", "chromium", "google-chrome"]
            .iter()
            .any(|name| which(name))
}

fn which(name: &str) -> bool {
    std::process::Command::new(if cfg!(windows) { "where" } else { "which" })
        .arg(name)
        .output()
        .is_ok_and(|output| output.status.success())
}

#[test]
fn pdf_uses_clean_export_and_has_text_and_page_geometry() {
    if !browser_available() {
        eprintln!("SKIP: no Edge/Chromium browser available");
        return;
    }
    let output = ExportService::export_pdf(
        &document(),
        None,
        &options(),
        &PdfOptions::default(),
    )
    .unwrap();

    assert!(output.bytes.starts_with(b"%PDF-"));
    assert!(output.bytes.len() > 1_000);
    let raw = String::from_utf8_lossy(&output.bytes);
    assert!(raw.contains("/MediaBox") || raw.contains("/CropBox"));
    assert!(!raw.contains("contenteditable"));
    assert!(!raw.contains("data-jotter"));

    let pdf = lopdf::Document::load_mem(&output.bytes).unwrap();
    let pages = pdf.get_pages();
    assert!(!pages.is_empty());
    let page_numbers: Vec<u32> = pages.keys().copied().collect();
    let text = pdf.extract_text(&page_numbers).unwrap();
    let normalized = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" .", ".");
    assert!(normalized.contains("Export Heading"), "PDF text was: {text}");
    assert!(
        normalized.contains("Clean PDF text with highlight."),
        "PDF text was: {text}"
    );
    assert!(
        normalized.contains("Exported alert."),
        "PDF text was: {text}"
    );
}

#[test]
fn png_uses_clean_export_and_has_requested_dimensions() {
    if !browser_available() {
        eprintln!("SKIP: no Edge/Chromium browser available");
        return;
    }
    let image_options = ImageOptions {
        width: 1200,
        height: 900,
    };
    let output = ExportService::export_png(
        &document(),
        None,
        &options(),
        &image_options,
    )
    .unwrap();

    assert!(output.bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(output.bytes.len() > 1_000);
    let width = u32::from_be_bytes(output.bytes[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(output.bytes[20..24].try_into().unwrap());
    assert_eq!(width, 1200);
    assert_eq!(height, 900);
}