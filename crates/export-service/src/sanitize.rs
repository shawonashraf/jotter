use crate::html::{Tag, map_tags};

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
    let mut removed_script_urls = 0;
    current = map_tags(&current, |tag| {
        strip_event_attributes(tag, &mut removed_handlers);
        strip_script_url_attributes(tag, &mut removed_script_urls);
    });
    if removed_handlers > 0 {
        transformations.push(format!(
            "removed {removed_handlers} inline event handler attribute(s)"
        ));
    }
    if removed_script_urls > 0 {
        transformations.push(format!(
            "neutralized {removed_script_urls} script URL(s) in exported HTML"
        ));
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

fn strip_script_url_attributes(tag: &mut Tag, removed: &mut usize) {
    tag.attrs.retain(|attr| {
        let is_uri_attr = is_uri_attribute(&attr.name);
        let dangerous =
            is_uri_attr && attr.value.as_deref().is_some_and(is_script_uri);
        if dangerous {
            *removed += 1;
        }
        !dangerous
    });
}

fn is_uri_attribute(name: &str) -> bool {
    name.eq_ignore_ascii_case("href")
        || name.eq_ignore_ascii_case("xlink:href")
        || name.eq_ignore_ascii_case("src")
        || name.eq_ignore_ascii_case("action")
        || name.eq_ignore_ascii_case("formaction")
        || name.eq_ignore_ascii_case("poster")
        || name.eq_ignore_ascii_case("data")
}

fn is_script_uri(value: &str) -> bool {
    let decoded = decode_html_entities(value);
    let normalized: String = decoded
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace() && !ch.is_ascii_control())
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    normalized.starts_with("javascript:") || normalized.starts_with("vbscript:")
}

pub(crate) fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] != b'&' {
            let ch = input[index..].chars().next().unwrap();
            out.push(ch);
            index += ch.len_utf8();
            continue;
        }

        if let Some((decoded, next_index)) = parse_entity(&input[index..]) {
            out.push(decoded);
            index += next_index;
        } else {
            out.push('&');
            index += 1;
        }
    }

    out
}

fn parse_entity(slice: &str) -> Option<(char, usize)> {
    let rest = slice.strip_prefix('&')?;
    if let Some(num) = rest.strip_prefix('#') {
        let (radix, digits_part, prefix_len) = if let Some(hex) =
            num.strip_prefix('x').or_else(|| num.strip_prefix('X'))
        {
            (16, hex, 3)
        } else {
            (10, num, 2)
        };
        let digit_len = digits_part
            .bytes()
            .take_while(|byte| match radix {
                16 => byte.is_ascii_hexdigit(),
                _ => byte.is_ascii_digit(),
            })
            .count();
        if digit_len == 0 {
            return None;
        }
        let code = u32::from_str_radix(&digits_part[..digit_len], radix).ok()?;
        let ch = char::from_u32(code)?;
        let semi_len = usize::from(digits_part.as_bytes().get(digit_len) == Some(&b';'));
        return Some((ch, prefix_len + digit_len + semi_len));
    }

    let semi = rest.find(';')?;
    let name = &rest[..semi];
    let ch = if name.eq_ignore_ascii_case("colon") {
        ':'
    } else if name.eq_ignore_ascii_case("tab") {
        '\t'
    } else if name.eq_ignore_ascii_case("newline") {
        '\n'
    } else if name.eq_ignore_ascii_case("amp") {
        '&'
    } else if name.eq_ignore_ascii_case("lt") {
        '<'
    } else if name.eq_ignore_ascii_case("gt") {
        '>'
    } else if name.eq_ignore_ascii_case("quot") {
        '"'
    } else if name.eq_ignore_ascii_case("apos") {
        '\''
    } else {
        return None;
    };
    Some((ch, 1 + semi + 1))
}

fn remove_tag_blocks(html: &str, tag: &str) -> (String, usize) {
    let lower = html.to_ascii_lowercase();
    let open_pattern = format!("<{tag}");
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
            if let Some(close_end) = find_close_tag_end(&lower, tag_end + 1, tag) {
                index = close_end;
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

fn find_close_tag_end(lower: &str, from: usize, tag: &str) -> Option<usize> {
    let close_prefix = format!("</{tag}");
    let bytes = lower.as_bytes();
    let mut cursor = from;
    while let Some(relative) = lower[cursor..].find(&close_prefix) {
        let start = cursor + relative;
        let mut pos = start + close_prefix.len();
        while matches!(bytes.get(pos), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            pos += 1;
        }
        if bytes.get(pos) == Some(&b'>') {
            return Some(pos + 1);
        }
        cursor = start + close_prefix.len();
    }
    None
}
