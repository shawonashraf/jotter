//! Render a local theme corpus without bundling any theme into jotter.
//!
//! Usage:
//!   cargo run -p jotter-export-service --example theme_corpus -- \
//!     <themes-dir> <output-dir>
//!
//! The themes and generated PNG/JSON reports stay in the caller-selected
//! directory. The runner exits non-zero if any theme fails to load or render.

use std::path::{Path, PathBuf};
use std::time::Instant;

use jotter_document_core::Document;
use jotter_export_service::{
    ExportOptions, ExportService, ImageOptions, ResourceMode, browser_executable,
};
use jotter_theme_service::{ResourceStatus, ThemeService};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Debug, Serialize)]
struct ThemeReport {
    name: String,
    ok: bool,
    error: Option<String>,
    css_entries: usize,
    css_bytes: usize,
    css_roles: Vec<String>,
    resources: usize,
    missing_resources: Vec<String>,
    blocked_resources: Vec<String>,
    transformations: Vec<String>,
    png_bytes: usize,
    png_sha256: Option<String>,
    png_file: Option<String>,
    load_ms: u128,
    render_ms: u128,
    browser_messages: Vec<String>,
}

#[derive(Debug, Serialize)]
struct CorpusReport {
    themes_dir: String,
    browser: String,
    theme_count: usize,
    passed: usize,
    failed: usize,
    themes: Vec<ThemeReport>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let themes_dir = PathBuf::from(args.next().ok_or("missing themes directory")?);
    let output_dir = PathBuf::from(args.next().ok_or("missing output directory")?);
    std::fs::create_dir_all(&output_dir)?;

    let browser = browser_executable()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "none".to_string());
    if browser == "none" {
        return Err("no Edge/Chromium browser found; set JOTTER_EDGE_PATH".into());
    }

    let service = ThemeService::new(&themes_dir);
    let filter = std::env::var("JOTTER_THEME_FILTER").ok();
    let themes: Vec<_> = service
        .discover()?
        .into_iter()
        .filter(|info| filter.as_ref().is_none_or(|filter| info.name == *filter))
        .collect();
    let mut reports = Vec::new();
    for info in &themes {
        let report = run_theme(&service, &themes_dir, &output_dir, &info.name);
        let status = if report.ok { "PASS" } else { "FAIL" };
        println!(
            "{status} {:<24} css={} resources={} missing={} blocked={} png={} messages={}",
            report.name,
            report.css_entries,
            report.resources,
            report.missing_resources.len(),
            report.blocked_resources.len(),
            report.png_bytes,
            report.browser_messages.len()
        );
        if let Some(error) = &report.error {
            println!("     {error}");
        }
        reports.push(report);
    }

    let passed = reports.iter().filter(|report| report.ok).count();
    let corpus = CorpusReport {
        themes_dir: themes_dir.display().to_string(),
        browser,
        theme_count: reports.len(),
        passed,
        failed: reports.len() - passed,
        themes: reports,
    };
    let report_path = output_dir.join("theme-corpus-report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&corpus)?)?;
    println!(
        "{} themes: {} passed, {} failed; report {}",
        corpus.theme_count, corpus.passed, corpus.failed,
        report_path.display()
    );
    if corpus.failed > 0 {
        std::process::exit(1);
    }
    Ok(())
}

fn run_theme(
    service: &ThemeService,
    themes_dir: &Path,
    output_dir: &Path,
    name: &str,
) -> ThemeReport {
    let load_start = Instant::now();
    let bundle = match service.load(name) {
        Ok(bundle) => bundle,
        Err(error) => {
            return ThemeReport {
                name: name.to_string(),
                ok: false,
                error: Some(format!("theme load failed: {error}")),
                css_entries: 0,
                css_bytes: 0,
                css_roles: Vec::new(),
                resources: 0,
                missing_resources: Vec::new(),
                blocked_resources: Vec::new(),
                transformations: Vec::new(),
                png_bytes: 0,
                png_sha256: None,
                png_file: None,
                load_ms: load_start.elapsed().as_millis(),
                render_ms: 0,
                browser_messages: Vec::new(),
            };
        }
    };
    let load_ms = load_start.elapsed().as_millis();

    let css_entries = bundle.entries.len();
    let css_bytes = bundle.entries.iter().map(|entry| entry.css.len()).sum();
    let css_roles = bundle
        .entries
        .iter()
        .map(|entry| format!("{:?}", entry.role))
        .collect();
    let resources = bundle.resources.len();
    let missing_resources = bundle
        .resources
        .iter()
        .filter(|resource| resource.status == ResourceStatus::Missing)
        .map(|resource| resource.url.clone())
        .collect();
    let blocked_resources = bundle
        .blocked
        .iter()
        .map(|resource| resource.url.clone())
        .collect();

    let document = Document::from_utf8(
        "# Theme Corpus\n\nA **synthetic** paragraph with [a link](https://example.com), ==highlight==, and `code`.\n\n> [!NOTE]\n> Alert body.\n\n- [ ] task\n- [x] done\n\n| Left | Right |\n| :--- | ---: |\n| A | B |\n\n```rust\nfn main() { println!(\"synthetic\"); }\n```\n\n```mermaid\ngraph LR\n  A[Start] --> B[Done]\n```\n",
    );
    let options = ExportOptions {
        styled: true,
        resource_mode: ResourceMode::Standalone,
        allow_remote: false,
        base_dir: Some(themes_dir.to_path_buf()),
        compatibility_dom: true,
        ..ExportOptions::default()
    };

    if let Ok(html) = ExportService::export_html(&document, Some(&bundle), &options) {
        let _ = std::fs::write(
            output_dir.join(format!("{}.html", safe_name(name))),
            html.html,
        );
    }
    let render_start = Instant::now();
    match ExportService::export_png(&document, Some(&bundle), &options, &ImageOptions::default()) {
        Ok(output) => {
            let render_ms = render_start.elapsed().as_millis();
            let mut hasher = Sha256::new();
            hasher.update(&output.bytes);
            let digest = format!("{:x}", hasher.finalize());
            let file_name = format!("{}.png", safe_name(name));
            let path = output_dir.join(&file_name);
            let write_result = std::fs::write(&path, &output.bytes);
            let browser_messages = interesting_browser_messages(&output.browser_log);
            let ok = write_result.is_ok()
                && output.bytes.starts_with(b"\x89PNG\r\n\x1a\n")
                && output.bytes.len() > 1_000;
            ThemeReport {
                name: name.to_string(),
                ok,
                error: write_result.err().map(|error| error.to_string()),
                css_entries,
                css_bytes,
                css_roles,
                resources,
                missing_resources,
                blocked_resources,
                transformations: output.report.transformations,
                png_bytes: output.bytes.len(),
                png_sha256: Some(digest),
                png_file: Some(file_name),
                load_ms,
                render_ms,
                browser_messages,
            }
        }
        Err(error) => ThemeReport {
            name: name.to_string(),
            ok: false,
            error: Some(format!("render failed: {error}")),
            css_entries,
            css_bytes,
            css_roles,
            resources,
            missing_resources,
            blocked_resources,
            transformations: Vec::new(),
            png_bytes: 0,
            png_sha256: None,
            png_file: None,
            load_ms,
            render_ms: render_start.elapsed().as_millis(),
            browser_messages: Vec::new(),
        },
    }
}

fn safe_name(name: &str) -> String {
    let mut output: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '-'
            }
        })
        .collect();
    if output.is_empty() {
        output.push_str("theme");
    }
    output
}

fn interesting_browser_messages(log: &str) -> Vec<String> {
    log.lines()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            if lower.contains("chrome-extension://")
                || lower.contains("protocollaunch")
                || lower.contains("gpu")
            {
                return false;
            }
            lower.contains("uncaught")
                || lower.contains("failed to load")
                || lower.contains("err_name_not_resolved")
                || lower.contains("err_file_not_found")
                || lower.contains("console")
        })
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}