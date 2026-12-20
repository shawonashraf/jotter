use std::path::{Path, PathBuf};
use std::process::Command;

use jotter_document_core::Document;
use jotter_theme_service::ThemeBundle;

use crate::error::ExportError;
use crate::export::binary_export_html;
use crate::options::{ExportOptions, ExportReport};
use crate::svg::StaticSvgRenderer;

#[derive(Debug, Clone, PartialEq)]
pub struct PdfOptions {
    pub landscape: bool,
    pub print_background: bool,
}

impl Default for PdfOptions {
    fn default() -> Self {
        Self {
            landscape: false,
            print_background: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageOptions {
    pub width: u32,
    pub height: u32,
}

impl Default for ImageOptions {
    fn default() -> Self {
        Self {
            width: 1200,
            height: 900,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryExportOutput {
    pub bytes: Vec<u8>,
    pub report: ExportReport,
    pub browser_log: String,
}

pub(crate) fn export_pdf(
    document: &Document,
    theme: Option<&ThemeBundle>,
    options: &ExportOptions,
    pdf_options: &PdfOptions,
    renderer: &dyn StaticSvgRenderer,
) -> Result<BinaryExportOutput, ExportError> {
    let (html, report) = binary_export_html(document, theme, options, renderer)?;
    let temp = tempfile::Builder::new()
        .prefix("jotter-pdf-")
        .tempdir()
        .map_err(|error| ExportError::Message(format!("create PDF temp dir: {error}")))?;
    let html_path = temp.path().join("export.html");
    let pdf_path = temp.path().join("export.pdf");
    std::fs::write(&html_path, html.as_bytes())
        .map_err(|error| ExportError::Message(format!("write PDF HTML: {error}")))?;

    let mut command = browser_command()?;
    command
        .arg("--headless")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-background-networking")
        .arg("--disable-sync")
        .arg("--no-pings")
        .arg("--enable-logging=stderr")
        .arg("--v=0")
        .arg("--host-resolver-rules=MAP * ~NOTFOUND")
        .arg(format!("--user-data-dir={}", temp.path().join("profile").display()))
        .arg("--no-pdf-header-footer")
        .arg("--print-to-pdf-no-header")
        .arg(format!("--print-to-pdf={}", pdf_path.display()));
    if pdf_options.print_background {
        command.arg("--print-background");
    }
    if pdf_options.landscape {
        command.arg("--landscape");
    }
    command.arg(file_url(&html_path));
    let browser_log = run_browser(command, "PDF")?;

    let bytes = std::fs::read(&pdf_path)
        .map_err(|error| ExportError::Message(format!("read generated PDF: {error}")))?;
    if !bytes.starts_with(b"%PDF-") {
        return Err(ExportError::Message(
            "headless browser did not produce a PDF file".to_string(),
        ));
    }
    Ok(BinaryExportOutput {
        bytes,
        report,
        browser_log,
    })
}

pub(crate) fn export_png(
    document: &Document,
    theme: Option<&ThemeBundle>,
    options: &ExportOptions,
    image_options: &ImageOptions,
    renderer: &dyn StaticSvgRenderer,
) -> Result<BinaryExportOutput, ExportError> {
    if image_options.width == 0 || image_options.height == 0 {
        return Err(ExportError::Message(
            "image dimensions must be greater than zero".to_string(),
        ));
    }
    let (html, report) = binary_export_html(document, theme, options, renderer)?;
    let temp = tempfile::Builder::new()
        .prefix("jotter-png-")
        .tempdir()
        .map_err(|error| ExportError::Message(format!("create image temp dir: {error}")))?;
    let html_path = temp.path().join("export.html");
    let png_path = temp.path().join("export.png");
    std::fs::write(&html_path, html.as_bytes())
        .map_err(|error| ExportError::Message(format!("write image HTML: {error}")))?;

    let mut command = browser_command()?;
    command
        .arg("--headless")
        .arg("--disable-gpu")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--disable-extensions")
        .arg("--disable-background-networking")
        .arg("--disable-sync")
        .arg("--no-pings")
        .arg("--enable-logging=stderr")
        .arg("--v=0")
        .arg("--host-resolver-rules=MAP * ~NOTFOUND")
        .arg("--force-device-scale-factor=1")
        .arg("--hide-scrollbars")
        .arg(format!("--user-data-dir={}", temp.path().join("profile").display()))
        .arg(format!(
            "--window-size={},{}",
            image_options.width, image_options.height
        ))
        .arg(format!("--screenshot={}", png_path.display()))
        .arg(file_url(&html_path));
    let browser_log = run_browser(command, "PNG")?;

    let bytes = std::fs::read(&png_path)
        .map_err(|error| ExportError::Message(format!("read generated PNG: {error}")))?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(ExportError::Message(
            "headless browser did not produce a PNG file".to_string(),
        ));
    }
    Ok(BinaryExportOutput {
        bytes,
        report,
        browser_log,
    })
}

fn run_browser(mut command: Command, kind: &str) -> Result<String, ExportError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|error| ExportError::Message(format!("launch headless browser: {error}")))?;
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(ExportError::Message(format!(
            "headless browser {kind} export failed ({}): {}",
            output.status,
            stderr.trim()
        )));
    }
    Ok(stderr)
}

fn browser_command() -> Result<Command, ExportError> {
    let path = browser_executable().ok_or_else(|| {
        ExportError::Message(
            "no Edge/Chromium browser found; set JOTTER_EDGE_PATH to msedge or chrome".to_string(),
        )
    })?;
    Ok(Command::new(path))
}

pub fn browser_executable() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("JOTTER_EDGE_PATH") {
        return Some(PathBuf::from(path));
    }
    let known = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    for path in known {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    for name in [
        "msedge",
        "microsoft-edge",
        "microsoft-edge-stable",
        "chromium",
        "chromium-browser",
        "google-chrome",
    ] {
        if let Some(path) = find_on_path(name) {
            return Some(path);
        }
    }
    None
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let locator = if cfg!(windows) { "where" } else { "which" };
    let output = Command::new(locator).arg(name).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    stdout
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
}

fn file_url(path: &Path) -> String {
    let mut value = path.to_string_lossy().replace('\\', "/");
    if !value.starts_with('/') {
        value.insert(0, '/');
    }
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b' ' => encoded.push_str("%20"),
            b'#' => encoded.push_str("%23"),
            b'?' => encoded.push_str("%3F"),
            b'%' => encoded.push_str("%25"),
            0x21..=0x7e => encoded.push(byte as char),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    format!("file://{encoded}")
}