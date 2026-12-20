use comrak::nodes::NodeValue;
use comrak::{Arena, parse_document};
use jotter_document_core::Document;
use jotter_md::{Flavor, options as md_options};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct YamlExportSettings {
    pub(crate) header: Option<String>,
    pub(crate) footer: Option<String>,
    pub(crate) ignored_keys: Vec<String>,
}

/// Read YAML front matter for export settings via the `comrak` AST.
/// Export-related keys are only applied when the caller explicitly opted in;
/// otherwise their names are reported as ignored. The Markdown source is never
/// modified.
pub(crate) fn read_export_settings(document: &Document, allow: bool) -> YamlExportSettings {
    let arena = Arena::new();
    let root = parse_document(&arena, document.as_str(), &md_options(&Flavor::default()));
    let Some(raw) = root.children().find_map(|child| match &child.data().value {
        NodeValue::FrontMatter(raw) => Some(raw.to_string()),
        _ => None,
    }) else {
        return YamlExportSettings::default();
    };

    let content = front_matter_body(&raw);
    let mut settings = YamlExportSettings::default();
    let mut in_export_section = false;

    for raw_line in content.lines() {
        let indented = raw_line.starts_with([' ', '\t']);
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !indented {
            in_export_section = false;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches(|c| c == '\'' || c == '"');
        let lower = key.to_ascii_lowercase();

        if in_export_section {
            if !allow {
                settings.ignored_keys.push(format!("export.{key}"));
                continue;
            }
            apply_setting(&mut settings, &lower, value);
            continue;
        }

        if lower == "export" && value.is_empty() {
            in_export_section = true;
            if !allow {
                settings.ignored_keys.push(key.to_string());
            }
            continue;
        }

        if !is_export_key(&lower) {
            continue;
        }
        if !allow {
            settings.ignored_keys.push(key.to_string());
            continue;
        }
        apply_setting(&mut settings, &lower, value);
    }

    settings
}

fn apply_setting(settings: &mut YamlExportSettings, lower_key: &str, value: &str) {
    match lower_key {
        "header" => settings.header = Some(value.to_string()),
        "footer" => settings.footer = Some(value.to_string()),
        _ => {}
    }
}

fn is_export_key(lower_key: &str) -> bool {
    lower_key == "header"
        || lower_key == "footer"
        || lower_key == "toc"
        || lower_key.starts_with("typora-")
        || lower_key.starts_with("export")
}

fn front_matter_body(raw: &str) -> &str {
    let raw = raw.trim_end();
    let body = raw.strip_prefix("---").unwrap_or(raw);
    let body = body.strip_suffix("---").unwrap_or(body);
    body.trim_start_matches(['\r', '\n'])
        .trim_end_matches(['\r', '\n'])
}
