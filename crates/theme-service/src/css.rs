use std::path::{Component, Path, PathBuf};

use crate::service::{ResourceReport, ResourceStatus};

/// Extract `url(...)` and quoted `@import` references without modifying CSS.
pub(crate) fn extract_urls(css: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let lower = css.to_ascii_lowercase();
    let mut index = 0;

    while let Some(found) = lower[index..].find("url(") {
        let open = index + found + 4;
        let Some(close_relative) = css[open..].find(')') else {
            break;
        };
        let close = open + close_relative;
        let raw = css[open..close].trim();
        let url = raw
            .strip_prefix('\'')
            .and_then(|value| value.strip_suffix('\''))
            .or_else(|| {
                raw.strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'))
            })
            .unwrap_or(raw)
            .trim();
        if !url.is_empty() {
            urls.push(url.to_string());
        }
        index = close + 1;
    }

    // Quoted @import forms: @import "theme.css";
    let mut index = 0;
    while let Some(found) = lower[index..].find("@import") {
        let after = index + found + "@import".len();
        let rest = css[after..].trim_start();
        if let Some(quote) = rest.chars().next().filter(|c| *c == '\'' || *c == '"') {
            if let Some(end) = rest[1..].find(quote) {
                let url = &rest[1..1 + end];
                if !url.is_empty() {
                    urls.push(url.to_string());
                }
                index = after + 1 + end + 1;
                continue;
            }
        }
        index = after;
    }

    urls
}

pub(crate) fn classify(
    url: &str,
    base_dir: &Path,
) -> ResourceReport {
    if url.starts_with("data:") {
        return ResourceReport {
            url: url.to_string(),
            resolved: None,
            status: ResourceStatus::Data,
        };
    }

    let lower = url.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("//")
        || lower.starts_with("file://")
    {
        return ResourceReport {
            url: url.to_string(),
            resolved: None,
            status: ResourceStatus::RemoteBlocked,
        };
    }

    let path_part = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url);
    let candidate = Path::new(path_part);
    let joined = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_dir.join(candidate)
    };
    let resolved = normalize(&joined);
    let status = if resolved.is_file() {
        ResourceStatus::Ok
    } else {
        ResourceStatus::Missing
    };

    ResourceReport {
        url: url.to_string(),
        resolved: Some(resolved),
        status,
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !result.pop() {
                    result.push("..");
                }
            }
            other => result.push(other.as_os_str()),
        }
    }
    result
}