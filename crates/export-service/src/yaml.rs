use jotter_document_core::{BlockKind, Document};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct YamlExportSettings {
    pub(crate) header: Option<String>,
    pub(crate) footer: Option<String>,
    pub(crate) ignored_keys: Vec<String>,
}

/// Read YAML front matter for export settings. Export-related keys are only
/// applied when the caller explicitly opted in; otherwise their names are
/// reported as ignored. The Markdown source is never modified.
pub(crate) fn read_export_settings(
    document: &Document,
    allow: bool,
) -> YamlExportSettings {
    let Some(block) = document
        .blocks()
        .iter()
        .find(|block| matches!(block.kind(), BlockKind::FrontMatter))
    else {
        return YamlExportSettings::default();
    };

    let content = &document.as_str()[block.content_span()];
    let mut settings = YamlExportSettings::default();

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().trim_matches(|c| c == '\'' || c == '"');
        if !is_export_key(key) {
            continue;
        }
        if !allow {
            settings.ignored_keys.push(key.to_string());
            continue;
        }
        match key.to_ascii_lowercase().as_str() {
            "header" => settings.header = Some(value.to_string()),
            "footer" => settings.footer = Some(value.to_string()),
            _ => {}
        }
    }

    settings
}

fn is_export_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key == "header"
        || key == "footer"
        || key == "toc"
        || key.starts_with("typora-")
        || key.starts_with("export")
}

pub(crate) fn front_matter_range(document: &Document) -> Option<std::ops::Range<usize>> {
    document
        .blocks()
        .iter()
        .find(|block| matches!(block.kind(), BlockKind::FrontMatter))
        .map(|block| block.span())
}