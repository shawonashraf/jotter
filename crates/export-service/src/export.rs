use std::collections::HashSet;
use std::path::Path;

use comrak::{Arena, parse_document};
use jotter_document_core::Document;
use jotter_theme_service::ThemeBundle;

use crate::error::ExportError;
use crate::extensions;
use crate::options::{ExportOptions, ExportReport};
use crate::render::{BinaryExportOutput, ImageOptions, PdfOptions};
use crate::resources;
use crate::sanitize;
use crate::svg::{ExportAssets, NoopSvgRenderer, StaticSvgRenderer};
use crate::yaml;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOutput {
    pub html: String,
    pub report: ExportReport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeStylesheet {
    pub css: String,
    pub report: ExportReport,
}

/// Renders a dedicated export document from canonical Markdown.
pub struct ExportService;

impl ExportService {
    pub fn theme_stylesheet(theme: &ThemeBundle, options: &ExportOptions) -> ThemeStylesheet {
        let mut report = ExportReport::default();
        let css = build_styles(theme, options, &mut report);
        ThemeStylesheet { css, report }
    }

    pub fn collect_renderables(document: &Document, _options: &ExportOptions) -> ExportAssets {
        extensions::collect_renderables(document.as_str())
    }

    pub fn export_pdf(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
        pdf_options: &PdfOptions,
    ) -> Result<BinaryExportOutput, ExportError> {
        Self::export_pdf_with_renderer(document, theme, options, pdf_options, &NoopSvgRenderer)
    }

    pub fn export_pdf_with_renderer(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
        pdf_options: &PdfOptions,
        renderer: &dyn StaticSvgRenderer,
    ) -> Result<BinaryExportOutput, ExportError> {
        crate::render::export_pdf(document, theme, options, pdf_options, renderer)
    }

    pub fn export_png(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
        image_options: &ImageOptions,
    ) -> Result<BinaryExportOutput, ExportError> {
        Self::export_png_with_renderer(document, theme, options, image_options, &NoopSvgRenderer)
    }

    pub fn export_png_with_renderer(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
        image_options: &ImageOptions,
        renderer: &dyn StaticSvgRenderer,
    ) -> Result<BinaryExportOutput, ExportError> {
        crate::render::export_png(document, theme, options, image_options, renderer)
    }

    pub fn export_html(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
    ) -> Result<ExportOutput, ExportError> {
        Self::export_html_with_renderer(document, theme, options, &NoopSvgRenderer)
    }

    pub fn export_html_with_renderer(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
        renderer: &dyn StaticSvgRenderer,
    ) -> Result<ExportOutput, ExportError> {
        let mut report = ExportReport::default();
        let yaml_settings = yaml::read_export_settings(document, options.allow_yaml_export_settings);
        report.ignored_yaml_settings = yaml_settings.ignored_keys.clone();

        if let Some(theme) = theme {
            for blocked in &theme.blocked {
                push_unique(&mut report.blocked_resources, blocked.url.clone());
            }
        }

        let comrak_opts = extensions::comrak_options();
        let arena = Arena::new();
        let root = parse_document(&arena, document.as_str(), &comrak_opts);
        let headings = extensions::collect_headings(root);
        let rendered = extensions::render_ast(
            root,
            &comrak_opts,
            &headings,
            options.compatibility_dom,
            renderer,
            &mut report,
        )?;
        let rendered = if options.compatibility_dom {
            extensions::apply_compatibility(&rendered)
        } else {
            rendered
        };
        let (cleaned, mut transformations) = sanitize::sanitize(&rendered);
        report.transformations.append(&mut transformations);
        let content = resources::process_html(&cleaned, options, &mut report);

        let styles = if options.styled {
            theme
                .map(|theme| build_styles(theme, options, &mut report))
                .unwrap_or_default()
        } else {
            String::new()
        };

        let title = options
            .title
            .clone()
            .or_else(|| extensions::first_heading_text(root))
            .unwrap_or_else(|| "jotter export".to_string());

        let header = yaml_settings
            .header
            .as_deref()
            .map(escape_html)
            .map(|value| format!("<header>{value}</header>\n"))
            .unwrap_or_default();
        let footer = yaml_settings
            .footer
            .as_deref()
            .map(escape_html)
            .map(|value| format!("<footer>{value}</footer>\n"))
            .unwrap_or_default();

        let mut html = String::new();
        html.push_str("<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n");
        html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
        html.push_str(&format!("<title>{}</title>\n", escape_html(&title)));
        if !styles.is_empty() {
            html.push_str("<style>\n");
            html.push_str(&styles);
            html.push_str("</style>\n");
        }
        html.push_str("</head>\n<body>\n");
        html.push_str(&header);
        html.push_str("<div id=\"write\">\n");
        html.push_str(&content);
        html.push_str("</div>\n");
        html.push_str(&footer);
        html.push_str("</body>\n</html>\n");

        dedupe(&mut report.transformations);
        dedupe(&mut report.blocked_resources);

        Ok(ExportOutput { html, report })
    }
}

pub(crate) fn binary_export_html(
    document: &Document,
    theme: Option<&ThemeBundle>,
    options: &ExportOptions,
    renderer: &dyn StaticSvgRenderer,
) -> Result<(String, ExportReport), ExportError> {
    let output = ExportService::export_html_with_renderer(document, theme, options, renderer)?;
    Ok((output.html, output.report))
}

fn build_styles(
    theme: &ThemeBundle,
    options: &ExportOptions,
    report: &mut ExportReport,
) -> String {
    let mut styles = String::new();
    for entry in &theme.entries {
        let processed = match &entry.path {
            Some(path) => {
                let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
                resources::process_css(&entry.css, base_dir, options, report)
            }
            None => entry.css.clone(),
        };
        styles.push_str(&format!("/* jotter export: {:?} */\n", entry.role));
        styles.push_str(&processed);
        if !processed.ends_with('\n') {
            styles.push('\n');
        }
    }
    styles
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn push_unique(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

fn dedupe(values: &mut Vec<String>) {
    let mut seen = HashSet::new();
    values.retain(|value| seen.insert(value.clone()));
}
