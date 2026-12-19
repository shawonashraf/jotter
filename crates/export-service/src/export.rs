use std::collections::HashSet;
use std::path::Path;

use comrak::{markdown_to_html, Options};
use jotter_document_core::{BlockKind, Document};
use jotter_theme_service::ThemeBundle;

use crate::error::ExportError;
use crate::options::{ExportOptions, ExportReport};
use crate::resources;
use crate::sanitize;
use crate::yaml;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOutput {
    pub html: String,
    pub report: ExportReport,
}

/// Renders a dedicated export document from canonical Markdown.
pub struct ExportService;

impl ExportService {
    pub fn export_html(
        document: &Document,
        theme: Option<&ThemeBundle>,
        options: &ExportOptions,
    ) -> Result<ExportOutput, ExportError> {
        let mut report = ExportReport::default();
        let yaml_settings = yaml::read_export_settings(document, options.allow_yaml_export_settings);
        report.ignored_yaml_settings = yaml_settings.ignored_keys.clone();

        if let Some(theme) = theme {
            for blocked in &theme.blocked {
                push_unique(&mut report.blocked_resources, blocked.url.clone());
            }
        }

        let mut markdown = document.as_str().to_string();
        if let Some(range) = yaml::front_matter_range(document) {
            markdown.replace_range(range, "");
        }

        let mut comrak_options = Options::default();
        comrak_options.extension.table = true;
        comrak_options.extension.tasklist = true;
        comrak_options.extension.footnotes = true;
        comrak_options.extension.strikethrough = true;
        comrak_options.extension.autolink = true;
        comrak_options.extension.math_dollars = true;
        comrak_options.extension.math_code = true;
        comrak_options.extension.front_matter_delimiter = Some("---".to_string());
        comrak_options.render.unsafe_ = true;

        let rendered = markdown_to_html(&markdown, &comrak_options);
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
            .or_else(|| first_heading_text(document))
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

fn first_heading_text(document: &Document) -> Option<String> {
    let block = document.blocks().iter().find(|block| {
        matches!(block.kind(), BlockKind::Heading { level: 1, .. })
    })?;
    let span = block.content_span();
    document
        .as_str()
        .get(span)?
        .lines()
        .next()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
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