/// Minimal HTML tag parser used for export-time security transformations.
/// It preserves text and non-tag content exactly.

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attribute {
    pub(crate) name: String,
    pub(crate) value: Option<String>,
    pub(crate) quote: Option<char>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) name: String,
    pub(crate) attrs: Vec<Attribute>,
    pub(crate) self_closing: bool,
    pub(crate) closing: bool,
}

pub(crate) fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = start + 1;
    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
        } else if byte == b'\'' || byte == b'"' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

pub(crate) fn parse_tag(raw: &str) -> Option<Tag> {
    if !raw.starts_with('<') || !raw.ends_with('>') {
        return None;
    }
    if raw.starts_with("<!--") || raw.starts_with("<!") || raw.starts_with("<?") {
        return None;
    }

    let bytes = raw.as_bytes();
    let closing = raw.starts_with("</");
    let mut index = if closing { 2 } else { 1 };

    let name_start = index;
    while index < bytes.len()
        && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'-' || bytes[index] == b':')
    {
        index += 1;
    }
    if index == name_start {
        return None;
    }
    let name = raw[name_start..index].to_string();

    if closing {
        return Some(Tag {
            name,
            attrs: Vec::new(),
            self_closing: false,
            closing: true,
        });
    }

    let mut attrs = Vec::new();
    let mut self_closing = false;

    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if bytes[index] == b'>' {
            break;
        }
        if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'>') {
            self_closing = true;
            break;
        }

        let attr_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'>'
            && bytes[index] != b'/'
        {
            index += 1;
        }
        if attr_start == index {
            index += 1;
            continue;
        }
        let attr_name = raw[attr_start..index].to_string();

        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }

        let mut value = None;
        let mut quote = None;
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'\'' || bytes[index] == b'"') {
                let delimiter = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != delimiter {
                    index += 1;
                }
                value = Some(raw[value_start..index].to_string());
                quote = Some(delimiter as char);
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'>'
                {
                    index += 1;
                }
                let mut raw_value = &raw[value_start..index];
                if raw_value.ends_with('/') && bytes.get(index) == Some(&b'>') {
                    raw_value = &raw_value[..raw_value.len() - 1];
                    self_closing = true;
                }
                value = Some(raw_value.to_string());
            }
        }

        attrs.push(Attribute {
            name: attr_name,
            value,
            quote,
        });
    }

    Some(Tag {
        name,
        attrs,
        self_closing,
        closing: false,
    })
}

pub(crate) fn render_tag(tag: &Tag) -> String {
    if tag.closing {
        return format!("</{}>", tag.name);
    }

    let mut out = format!("<{}", tag.name);
    for attr in &tag.attrs {
        out.push(' ');
        out.push_str(&attr.name);
        if let Some(value) = &attr.value {
            out.push('=');
            match attr.quote {
                Some(quote) => {
                    out.push(quote);
                    out.push_str(value);
                    out.push(quote);
                }
                None => out.push_str(value),
            }
        }
    }
    if tag.self_closing {
        out.push_str(" />");
    } else {
        out.push('>');
    }
    out
}

pub(crate) fn map_tags(html: &str, mut transform: impl FnMut(&mut Tag)) -> String {
    let mut out = String::with_capacity(html.len());
    let mut index = 0;

    while index < html.len() {
        if html.as_bytes()[index] == b'<'
            && let Some(end) = find_tag_end(html, index)
        {
            let raw = &html[index..=end];
            if let Some(mut tag) = parse_tag(raw) {
                let original = tag.clone();
                transform(&mut tag);
                if tag == original {
                    out.push_str(raw);
                } else {
                    out.push_str(&render_tag(&tag));
                }
            } else {
                out.push_str(raw);
            }
            index = end + 1;
            continue;
        }
        let character = html[index..].chars().next().unwrap();
        out.push(character);
        index += character.len_utf8();
    }
    out
}