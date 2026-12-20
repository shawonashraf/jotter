use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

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
        let after_keyword = index + found + "@import".len();
        out.push_str(&css[index..after_keyword]);
        let mut cursor = after_keyword;
        while cursor < css.len() && css.as_bytes()[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        out.push_str(&css[after_keyword..cursor]);

        if cursor < css.len() && matches!(css.as_bytes()[cursor], b'\'' | b'"') {
            let delimiter = css.as_bytes()[cursor];
            let url_start = cursor + 1;
            if let Some(relative_end) = css[url_start..].find(delimiter as char) {
                let url_end = url_start + relative_end;
                let url = &css[url_start..url_end];
                if is_remote(url) {
                    out.push(delimiter as char);
                    report.blocked_resources.push(url.to_string());
                    if options.allow_remote {
                        out.push_str(url);
                    }
                    out.push(delimiter as char);
                } else if options.resource_mode == ResourceMode::Standalone && depth < 8 {
                    let path_part = url.split(['?', '#']).next().unwrap_or(url);
                    let path = base_dir.join(path_part);
                    let canonical = fs::canonicalize(&path).unwrap_or(path.clone());
                    if imports.contains(&canonical) {
                        report
                            .transformations
                            .push(format!("skipped recursive CSS import {url}"));
                        out.push(delimiter as char);
                        out.push_str(url);
                        out.push(delimiter as char);
                    } else if let Ok(imported) = fs::read_to_string(&path) {
                        imports.insert(canonical.clone());
                        let imported_base = path.parent().unwrap_or(base_dir);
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
                        out.push(delimiter as char);
                        out.push_str(url);
                        out.push(delimiter as char);
                    }
                } else {
                    out.push(delimiter as char);
                    out.push_str(url);
                    out.push(delimiter as char);
                }
                index = url_end + 1;
                continue;
            }
        }
        index = cursor;
    }
    out.push_str(&css[index..]);
    out
}

fn process_url(
    url: &str,
    base_dir: &Path,
    options: &ExportOptions,
    report: &mut ExportReport,
) -> String {
    if url.is_empty() || url.starts_with('#') || url.starts_with("data:") {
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
            Some((data_uri, path)) => {
                report
                    .transformations
                    .push(format!("embedded {} as a data URI", path.display()));
                return data_uri;
            }
            None => {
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
    let Some(base_dir) = options.base_dir.clone() else {
        return html.to_string();
    };

    map_tags(html, |tag| process_image_tag(tag, &base_dir, options, report))
}

fn process_image_tag(
    tag: &mut Tag,
    base_dir: &Path,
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
        if url.is_empty() || url.starts_with("data:") {
            return;
        }

        if is_remote(&url) {
            report.blocked_resources.push(url.clone());
            if !options.allow_remote {
                remove_src = true;
            }
        } else if options.resource_mode == ResourceMode::Standalone {
            match local_data_uri(&url, base_dir) {
                Some((data_uri, path)) => {
                    report
                        .transformations
                        .push(format!("embedded {} as a data URI", path.display()));
                    attr.value = Some(data_uri);
                    attr.quote = Some('"');
                }
                None => {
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
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("//")
        || lower.starts_with("file://")
}

fn local_data_uri(url: &str, base_dir: &Path) -> Option<(String, PathBuf)> {
    let path_part = url.split(['?', '#']).next().unwrap_or(url);
    if path_part.is_empty() {
        return None;
    }
    let candidate = Path::new(path_part);
    let path = if candidate.is_absolute() {
        candidate.to_path_buf()
    } else {
        base_dir.join(candidate)
    };
    let bytes = fs::read(&path).ok()?;
    let mime = mime_for(&path);
    Some((
        format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
        path,
    ))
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