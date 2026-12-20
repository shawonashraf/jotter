use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::html::{map_tags, Tag};
use crate::options::{ExportOptions, ExportReport, ResourceMode};

pub(crate) fn process_css(
    css: &str,
    base_dir: &Path,
    options: &ExportOptions,
    report: &mut ExportReport,
) -> String {
    let mut imports = HashSet::new();
    process_css_inner(css, base_dir, options, report, 0, &mut imports)
}

fn process_css_inner(
    css: &str,
    base_dir: &Path,
    options: &ExportOptions,
    report: &mut ExportReport,
    depth: usize,
    imports: &mut HashSet<PathBuf>,
) -> String {
    let mut out = String::with_capacity(css.len());
    let lower = css.to_ascii_lowercase();
    let mut index = 0;

    while let Some(found) = lower[index..].find("url(") {
        let open = index + found + 4;
        let Some(close_relative) = css[open..].find(')') else {
            break;
        };
        let close = open + close_relative;
        out.push_str(&css[index..open]);

        let raw = &css[open..close];
        let trimmed = raw.trim();
        let (quote, url) = if trimmed.len() >= 2
            && ((trimmed.starts_with('\'') && trimmed.ends_with('\''))
                || (trimmed.starts_with('"') && trimmed.ends_with('"')))
        {
            (&trimmed[..1], &trimmed[1..trimmed.len() - 1])
        } else {
            ("", trimmed)
        };
        let leading_len = raw.len() - raw.trim_start().len();
        let trailing_len = raw.len() - raw.trim_end().len();
        let leading = &raw[..leading_len];
        let trailing = &raw[raw.len() - trailing_len..];

        let replacement = process_url(url, base_dir, options, report);
        out.push_str(leading);
        out.push_str(quote);
        out.push_str(&replacement);
        out.push_str(quote);
        out.push_str(trailing);
        out.push(')');
        index = close + 1;
    }
    out.push_str(&css[index..]);

    process_quoted_imports(&out, base_dir, options, report, depth, imports)
}

fn process_quoted_imports(
    css: &str,
    base_dir: &Path,
    options: &ExportOptions,
    report: &mut ExportReport,
    depth: usize,
    imports: &mut HashSet<PathBuf>,
) -> String {
    let lower = css.to_ascii_lowercase();
    let mut out = String::with_capacity(css.len());
    let mut index = 0;

    while let Some(found) = lower[index..].find("@import") {
        let stmt_start = index + found;
        let after_keyword = stmt_start + "@import".len();
        let mut cursor = after_keyword;
        while cursor < css.len() && css.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }

        if cursor < css.len() && matches!(css.as_bytes()[cursor], b'\'' | b'"') {
            let delimiter = css.as_bytes()[cursor];
            let url_start = cursor + 1;
            if let Some(relative_end) = css[url_start..].find(delimiter as char) {
                let url_end = url_start + relative_end;
                let url = &css[url_start..url_end];
                let mut stmt_end = url_end + 1;
                while stmt_end < css.len() && css.as_bytes()[stmt_end].is_ascii_whitespace() {
                    stmt_end += 1;
                }
                let has_simple_semi = css.as_bytes().get(stmt_end) == Some(&b';');
                let consume_end = if has_simple_semi {
                    stmt_end + 1
                } else {
                    url_end + 1
                };

                out.push_str(&css[index..stmt_start]);

                if is_remote(url) {
                    out.push_str(&css[stmt_start..url_start]);
                    report.blocked_resources.push(url.to_string());
                    if options.allow_remote {
                        out.push_str(url);
                    }
                    out.push(delimiter as char);
                    index = url_end + 1;
                    continue;
                }

                if options.resource_mode == ResourceMode::Standalone && depth < 8 {
                    match contained_import_path(url, base_dir) {
                        ImportPath::Blocked => {
                            report.blocked_resources.push(url.to_string());
                            report.transformations.push(format!(
                                "blocked local CSS import outside base directory {url}"
                            ));
                            index = consume_end;
                            continue;
                        }
                        ImportPath::Missing => {
                            report
                                .transformations
                                .push(format!("missing local CSS import {url}"));
                            out.push_str(&css[stmt_start..consume_end]);
                            index = consume_end;
                            continue;
                        }
                        ImportPath::Contained(canonical) if !has_simple_semi => {
                            let _ = canonical;
                            out.push_str(&css[stmt_start..consume_end]);
                            index = consume_end;
                            continue;
                        }
                        ImportPath::Contained(canonical) => {
                            if imports.contains(&canonical) {
                                report
                                    .transformations
                                    .push(format!("skipped recursive CSS import {url}"));
                                out.push_str(&css[stmt_start..consume_end]);
                            } else if let Ok(imported) = fs::read_to_string(&canonical) {
                                imports.insert(canonical.clone());
                                let imported_base = canonical.parent().unwrap_or(base_dir);
                                out.push_str(&process_css_inner(
                                    &imported,
                                    imported_base,
                                    options,
                                    report,
                                    depth + 1,
                                    imports,
                                ));
                                imports.remove(&canonical);
                                report
                                    .transformations
                                    .push(format!("inlined local CSS import {url}"));
                            } else {
                                report
                                    .transformations
                                    .push(format!("missing local CSS import {url}"));
                                out.push_str(&css[stmt_start..consume_end]);
                            }
                            index = consume_end;
                            continue;
                        }
                    }
                }

                out.push_str(&css[stmt_start..consume_end]);
                index = consume_end;
                continue;
            }
        }
        out.push_str(&css[index..cursor]);
        index = cursor;
    }
    out.push_str(&css[index..]);
    out
}

enum ImportPath {
    Contained(PathBuf),
    Blocked,
    Missing,
}

enum LocalResource {
    Embedded(String, PathBuf),
    Blocked,
    Missing,
}

fn contained_import_path(url: &str, base_dir: &Path) -> ImportPath {
    let trimmed = url.trim();
    let path_part = trimmed.split(['?', '#']).next().unwrap_or(trimmed);
    if path_part.is_empty() {
        return ImportPath::Missing;
    }
    if path_part.contains('\0')
        || path_part.starts_with(['/', '\\'])
        || starts_with_drive_prefix(path_part)
        || path_part
            .split(['/', '\\'])
            .any(|segment| segment == "..")
    {
        return ImportPath::Blocked;
    }
    let rel = Path::new(path_part);
    if rel.is_absolute()
        || rel.components().any(|component| {
            matches!(
                component,
                Component::Prefix(_) | Component::RootDir | Component::ParentDir
            )
        })
        || is_sensitive_segments(path_part)
        || is_sensitive_path(rel)
    {
        return ImportPath::Blocked;
    }

    let Ok(base_canonical) = canonicalize_clean(base_dir) else {
        return ImportPath::Blocked;
    };
    let joined = base_dir.join(rel);
    let canonical = match canonicalize_clean(&joined) {
        Ok(canonical) => canonical,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return ImportPath::Missing,
        Err(_) => return ImportPath::Blocked,
    };
    if !path_starts_with(&canonical, &base_canonical) || is_sensitive_path(&canonical) {
        return ImportPath::Blocked;
    }
    ImportPath::Contained(canonical)
}

fn canonicalize_clean(path: &Path) -> std::io::Result<PathBuf> {
    fs::canonicalize(path).map(strip_verbatim_prefix)
}

fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\")
            && !rest.starts_with("UNC\\")
        {
            return PathBuf::from(rest);
        }
    }
    path
}

fn path_starts_with(path: &Path, root: &Path) -> bool {
    if cfg!(windows) {
        let path = path.to_string_lossy().to_lowercase();
        let root = root.to_string_lossy().to_lowercase();
        let root_trimmed = root.trim_end_matches(['\\', '/']);
        path == root
            || path.starts_with(&format!("{root_trimmed}\\"))
            || path.starts_with(&format!("{root_trimmed}/"))
    } else {
        path.starts_with(root)
    }
}

fn starts_with_drive_prefix(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn is_sensitive_segment_list(segments: &[String]) -> bool {
    for (index, segment) in segments.iter().enumerate() {
        let lower = segment.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            ".ssh"
                | ".gnupg"
                | ".aws"
                | ".kube"
                | ".docker"
                | ".password-store"
                | ".credentials"
                | ".netrc"
                | ".npmrc"
                | ".pypirc"
                | "credentials"
        ) {
            return true;
        }
        if lower == "gcloud"
            && index > 0
            && segments[index - 1].eq_ignore_ascii_case(".config")
        {
            return true;
        }
        if lower.starts_with("id_rsa")
            || lower.starts_with("id_ed25519")
            || lower.starts_with("id_dsa")
            || lower.starts_with("id_ecdsa")
        {
            return true;
        }
    }
    false
}

fn is_sensitive_segments(raw_path: &str) -> bool {
    let segments: Vec<String> = raw_path
        .split(['/', '\\'])
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .map(str::to_string)
        .collect();
    is_sensitive_segment_list(&segments)
}

fn is_sensitive_path(path: &Path) -> bool {
    let segments: Vec<String> = path
        .components()
        .map(|component| component.as_os_str().to_string_lossy().to_string())
        .collect();
    is_sensitive_segment_list(&segments)
}

fn process_url(
    url: &str,
    base_dir: &Path,
    options: &ExportOptions,
    report: &mut ExportReport,
) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.to_ascii_lowercase().starts_with("data:")
    {
        return url.to_string();
    }

    if is_remote(url) {
        report.blocked_resources.push(url.to_string());
        if options.allow_remote {
            report
                .transformations
                .push(format!("allowed remote resource {url}"));
            return url.to_string();
        }
        return String::new();
    }

    if options.resource_mode == ResourceMode::Standalone {
        match local_data_uri(url, base_dir) {
            LocalResource::Embedded(data_uri, path) => {
                report
                    .transformations
                    .push(format!("embedded {} as a data URI", path.display()));
                return data_uri;
            }
            LocalResource::Blocked => {
                report.blocked_resources.push(url.to_string());
                report
                    .transformations
                    .push(format!("blocked local resource {url}"));
                return String::new();
            }
            LocalResource::Missing => {
                report
                    .transformations
                    .push(format!("missing local resource {url}"));
            }
        }
    }
    url.to_string()
}

pub(crate) fn process_html(
    html: &str,
    options: &ExportOptions,
    report: &mut ExportReport,
) -> String {
    let base_dir = options.base_dir.as_deref();
    map_tags(html, |tag| process_image_tag(tag, base_dir, options, report))
}

fn process_image_tag(
    tag: &mut Tag,
    base_dir: Option<&Path>,
    options: &ExportOptions,
    report: &mut ExportReport,
) {
    if !tag.name.eq_ignore_ascii_case("img") {
        return;
    }
    let mut remove_src = false;
    if let Some(attr) = tag
        .attrs
        .iter_mut()
        .find(|attr| attr.name.eq_ignore_ascii_case("src"))
    {
        let Some(url) = attr.value.clone() else {
            return;
        };
        let trimmed = url.trim();
        if trimmed.is_empty() || trimmed.to_ascii_lowercase().starts_with("data:") {
            return;
        }

        if is_remote(&url) {
            report.blocked_resources.push(url.clone());
            if !options.allow_remote {
                remove_src = true;
            }
        } else if options.resource_mode == ResourceMode::Standalone
            && let Some(base_dir) = base_dir
        {
            match local_data_uri(&url, base_dir) {
                LocalResource::Embedded(data_uri, path) => {
                    report
                        .transformations
                        .push(format!("embedded {} as a data URI", path.display()));
                    attr.value = Some(data_uri);
                    attr.quote = Some('"');
                }
                LocalResource::Blocked => {
                    report.blocked_resources.push(url.clone());
                    report
                        .transformations
                        .push(format!("blocked local image {url}"));
                    remove_src = true;
                }
                LocalResource::Missing => {
                    report
                        .transformations
                        .push(format!("missing local image {url}"));
                }
            }
        }
    }

    if remove_src {
        tag.attrs
            .retain(|attr| !attr.name.eq_ignore_ascii_case("src"));
    }
}

fn is_remote(url: &str) -> bool {
    let decoded = crate::sanitize::decode_html_entities(url);
    let normalized: String = decoded
        .trim()
        .chars()
        .filter(|ch| !ch.is_ascii_control())
        .collect();
    let lower = normalized.trim_start().to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("//")
        || lower.starts_with("file://")
}

fn local_data_uri(url: &str, base_dir: &Path) -> LocalResource {
    let canonical = match contained_import_path(url, base_dir) {
        ImportPath::Contained(path) => path,
        ImportPath::Blocked => return LocalResource::Blocked,
        ImportPath::Missing => return LocalResource::Missing,
    };
    let Ok(bytes) = fs::read(&canonical) else {
        return LocalResource::Missing;
    };
    let mime = mime_for(&canonical);
    LocalResource::Embedded(
        format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        canonical,
    )
}

fn mime_for(path: &Path) -> &'static str {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "css" => "text/css",
        "js" => "text/javascript",
        _ => "application/octet-stream",
    }
}