use crate::html::{map_tags, Tag};

/// Remove active content from rendered export HTML. The transformation is
/// reported separately from visual CSS compatibility.
pub(crate) fn sanitize(html: &str) -> (String, Vec<String>) {
    let mut transformations = Vec::new();
    let mut current = html.to_string();

    for tag in ["script", "iframe"] {
        let (cleaned, count) = remove_tag_blocks(&current, tag);
        if count > 0 {
            transformations.push(format!("removed {count} <{tag}> block(s)"));
            current = cleaned;
        }
    }

    let mut removed_handlers = 0;
    current = map_tags(&current, |tag| strip_event_attributes(tag, &mut removed_handlers));
    if removed_handlers > 0 {
        transformations.push(format!(
            "removed {removed_handlers} inline event handler attribute(s)"
        ));
    }

    let (cleaned, js_count) = neutralize_script_urls(&current);
    if js_count > 0 {
        transformations.push(format!(
            "neutralized {js_count} script URL(s) in exported HTML"
        ));
        current = cleaned;
    }

    (current, transformations)
}

fn strip_event_attributes(tag: &mut Tag, removed: &mut usize) {
    tag.attrs.retain(|attr| {
        let is_event = attr
            .name
            .get(..2)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("on"));
        if is_event {
            *removed += 1;
        }
        !is_event
    });
}

fn remove_tag_blocks(html: &str, tag: &str) -> (String, usize) {
    let lower = html.to_ascii_lowercase();
    let open_pattern = format!("<{tag}");
    let close_pattern = format!("</{tag}>");
    let mut out = String::with_capacity(html.len());
    let mut index = 0;
    let mut count = 0;

    while let Some(found) = lower[index..].find(&open_pattern) {
        let start = index + found;
        let after_open = start + open_pattern.len();
        let boundary_ok = matches!(
            lower.as_bytes().get(after_open),
            None | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'>') | Some(b'/')
        );
        if !boundary_ok {
            out.push_str(&html[index..after_open]);
            index = after_open;
            continue;
        }

        out.push_str(&html[index..start]);
        if let Some(tag_end) = crate::html::find_tag_end(html, start) {
            let opening_inner = html[after_open..tag_end].trim_end();
            if opening_inner.ends_with('/') {
                index = tag_end + 1;
                count += 1;
                continue;
            }
            if let Some(close_relative) = lower[tag_end + 1..].find(&close_pattern) {
                index = tag_end + 1 + close_relative + close_pattern.len();
            } else {
                index = html.len();
            }
        } else {
            index = html.len();
        }
        count += 1;
    }
    out.push_str(&html[index..]);
    (out, count)
}

fn neutralize_script_urls(html: &str) -> (String, usize) {
    let mut out = String::with_capacity(html.len());
    let lower = html.to_ascii_lowercase();
    let mut index = 0;
    let mut count = 0;

    while index < html.len() {
        let next_js = lower[index..].find("javascript:");
        let next_vb = lower[index..].find("vbscript:");
        let next = match (next_js, next_vb) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(relative) = next else {
            out.push_str(&html[index..]);
            break;
        };
        let start = index + relative;
        out.push_str(&html[index..start]);
        let scheme_len = if lower[start..].starts_with("javascript:") {
            "javascript:".len()
        } else {
            "vbscript:".len()
        };
        out.push_str("blocked:");
        index = start + scheme_len;
        count += 1;
    }

    (out, count)
}