use std::ops::Range;

use crate::block::{Block, BlockKind};
use crate::line::{split_lines, Line};

pub(crate) fn parse_blocks(source: &str) -> Vec<Block> {
    parse_with_options(source, true)
}

fn parse_with_options(source: &str, allow_front_matter: bool) -> Vec<Block> {
    let parser = Parser {
        source,
        lines: split_lines(source),
        allow_front_matter,
    };
    parser.parse_range(0, parser.lines.len())
}

struct Parser<'a> {
    source: &'a str,
    lines: Vec<Line>,
    allow_front_matter: bool,
}

#[derive(Debug, Clone, Copy)]
struct NestedLine {
    line_index: usize,
    strip: usize,
}

#[derive(Debug, Clone, Copy)]
struct MapLine {
    region_start: usize,
    region_content_end: usize,
    region_end: usize,
    orig_start: usize,
    orig_content_end: usize,
    orig_end: usize,
}

#[derive(Debug, Clone, Copy)]
struct ListMarker {
    indent: usize,
    ordered: bool,
    content_indent: usize,
}

#[derive(Debug, Clone, Copy)]
enum HtmlEnd {
    Blank,
    Token(&'static str),
}

#[derive(Debug, Clone, Copy)]
struct HtmlRule {
    end: HtmlEnd,
}

impl<'a> Parser<'a> {
    fn text(&self, index: usize) -> &'a str {
        self.lines[index].text(self.source)
    }

    fn is_blank(&self, index: usize) -> bool {
        self.text(index).trim().is_empty()
    }

    fn parse_range(&self, start: usize, end: usize) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut index = start;

        while index < end {
            if self.is_blank(index) {
                let blank_start = index;
                while index < end && self.is_blank(index) {
                    index += 1;
                }
                let span = self.lines[blank_start].start..self.lines[index - 1].end;
                blocks.push(Block {
                    kind: BlockKind::Blank,
                    span: span.clone(),
                    content_span: span,
                    children: Vec::new(),
                });
                continue;
            }

            if self.allow_front_matter && index == 0 {
                if let Some((block, next)) = self.try_front_matter(index, end) {
                    blocks.push(block);
                    index = next;
                    continue;
                }
            }

            if let Some((block, next)) = self.try_fence(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_atx_heading(index) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_html(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_math(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_toc(index) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_footnote(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_quote(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }
            if self.is_thematic_break(self.text(index)) {
                let span = self.lines[index].start..self.lines[index].end;
                blocks.push(Block {
                    kind: BlockKind::ThematicBreak,
                    span: span.clone(),
                    content_span: span,
                    children: Vec::new(),
                });
                index += 1;
                continue;
            }
            if let Some((block, next)) = self.try_list(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }
            if let Some((block, next)) = self.try_table(index, end) {
                blocks.push(block);
                index = next;
                continue;
            }

            let (block, next) = self.parse_paragraph(index, end);
            blocks.push(block);
            index = next;
        }

        blocks
    }

    fn try_front_matter(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        if self.text(index).trim_end() != "---" {
            return None;
        }
        let mut closing = None;
        for line in (index + 1)..end {
            let trimmed = self.text(line).trim_end();
            if trimmed == "---" || trimmed == "..." {
                closing = Some(line);
                break;
            }
        }
        let closing = closing?;
        let span = self.lines[index].start..self.lines[closing].end;
        let content_span = self.lines[index].end..self.lines[closing].start;
        Some((
            Block {
                kind: BlockKind::FrontMatter,
                span,
                content_span,
                children: Vec::new(),
            },
            closing + 1,
        ))
    }

    fn try_fence(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        let (marker, count, info) = fence_open(self.text(index))?;
        let mut closing = None;
        for line in (index + 1)..end {
            if is_fence_close(self.text(line), marker, count) {
                closing = Some(line);
                break;
            }
        }

        let (last, content_end, next) = match closing {
            Some(line) => (line, self.lines[line].start, line + 1),
            None => (end - 1, self.lines[end - 1].end, end),
        };

        let span = self.lines[index].start..self.lines[last].end;
        let content_span = self.lines[index].end..content_end;
        Some((
            Block {
                kind: BlockKind::CodeBlock {
                    fenced: true,
                    info,
                },
                span,
                content_span,
                children: Vec::new(),
            },
            next,
        ))
    }

    fn try_atx_heading(&self, index: usize) -> Option<(Block, usize)> {
        let text = self.text(index);
        let (level, content_start) = atx_heading(text)?;
        let span = self.lines[index].start..self.lines[index].end;
        let content_span = (self.lines[index].start + content_start)..self.lines[index].content_end;
        Some((
            Block {
                kind: BlockKind::Heading {
                    level,
                    setext: false,
                },
                span,
                content_span,
                children: Vec::new(),
            },
            index + 1,
        ))
    }

    fn try_toc(&self, index: usize) -> Option<(Block, usize)> {
        if !self.text(index).trim().eq_ignore_ascii_case("[toc]") {
            return None;
        }
        let span = self.lines[index].start..self.lines[index].end;
        Some((
            Block {
                kind: BlockKind::Toc,
                span: span.clone(),
                content_span: span,
                children: Vec::new(),
            },
            index + 1,
        ))
    }

    fn try_math(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        let text = self.text(index);
        let trimmed = text.trim_start();
        let (open, close) = if trimmed.starts_with("$$") {
            ("$$", "$$")
        } else if trimmed.starts_with("\\[") {
            ("\\[", "\\]")
        } else {
            return None;
        };

        let after_open = &trimmed[open.len()..];
        if after_open.contains(close) {
            let span = self.lines[index].start..self.lines[index].end;
            return Some((
                Block {
                    kind: BlockKind::Math,
                    span,
                    content_span: self.lines[index].start..self.lines[index].content_end,
                    children: Vec::new(),
                },
                index + 1,
            ));
        }

        for line in (index + 1)..end {
            if self.text(line).contains(close) {
                let span = self.lines[index].start..self.lines[line].end;
                let content_span = self.lines[index].end..self.lines[line].start;
                return Some((
                    Block {
                        kind: BlockKind::Math,
                        span,
                        content_span,
                        children: Vec::new(),
                    },
                    line + 1,
                ));
            }
        }
        None
    }

    fn try_html(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        let rule = html_rule(self.text(index))?;
        let last;
        let next;

        match rule.end {
            HtmlEnd::Blank => {
                let mut line = index + 1;
                while line < end && !self.is_blank(line) {
                    line += 1;
                }
                last = line - 1;
                next = line;
            }
            HtmlEnd::Token(token) => {
                let mut line = index;
                let mut found = false;
                while line < end {
                    if self.text(line).to_ascii_lowercase().contains(token) {
                        found = true;
                        break;
                    }
                    line += 1;
                }
                if found {
                    last = line;
                    next = line + 1;
                } else {
                    last = end - 1;
                    next = end;
                }
            }
        }

        let span = self.lines[index].start..self.lines[last].end;
        Some((
            Block {
                kind: BlockKind::Html,
                span: span.clone(),
                content_span: span,
                children: Vec::new(),
            },
            next,
        ))
    }

    fn try_footnote(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        let label = footnote_label(self.text(index))?;
        let mut line = index + 1;
        let mut last_content = index + 1;

        while line < end {
            if self.is_blank(line) {
                line += 1;
                continue;
            }
            if indent_width(self.text(line)) >= 2 {
                line += 1;
                last_content = line;
                continue;
            }
            break;
        }

        let last = last_content - 1;
        let span = self.lines[index].start..self.lines[last].end;
        Some((
            Block {
                kind: BlockKind::Footnote { label },
                span: span.clone(),
                content_span: span,
                children: Vec::new(),
            },
            last_content,
        ))
    }

    fn try_quote(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        quote_prefix_len(self.text(index))?;
        let mut entries = Vec::new();
        let mut line = index;

        while line < end {
            let text = self.text(line);
            if let Some(strip) = quote_prefix_len(text) {
                entries.push(NestedLine {
                    line_index: line,
                    strip,
                });
                line += 1;
            } else if text.trim().is_empty() {
                break;
            } else if line > index && !self.is_block_start(line) {
                entries.push(NestedLine {
                    line_index: line,
                    strip: 0,
                });
                line += 1;
            } else {
                break;
            }
        }

        let last = line - 1;
        let span = self.lines[index].start..self.lines[last].end;
        let children = self.parse_nested(&entries);
        Some((
            Block {
                kind: BlockKind::BlockQuote,
                span: span.clone(),
                content_span: span,
                children,
            },
            line,
        ))
    }

    fn try_list(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        let first = list_marker(self.text(index))?;
        let base_indent = first.indent;
        let content_indent = first.content_indent;
        let ordered = first.ordered;
        let mut line = index + 1;
        let mut last_content = index + 1;
        let mut saw_blank = false;

        while line < end {
            let text = self.text(line);
            if text.trim().is_empty() {
                saw_blank = true;
                line += 1;
                continue;
            }

            let indent = indent_width(text);
            if let Some(marker) = list_marker(text) {
                if marker.indent <= base_indent {
                    saw_blank = false;
                    line += 1;
                    last_content = line;
                    continue;
                }
                if indent >= content_indent || marker.indent > base_indent {
                    saw_blank = false;
                    line += 1;
                    last_content = line;
                    continue;
                }
                break;
            }

            if indent >= content_indent || indent > base_indent {
                saw_blank = false;
                line += 1;
                last_content = line;
                continue;
            }

            if !saw_blank && !self.is_block_start(line) {
                line += 1;
                last_content = line;
                continue;
            }
            break;
        }

        let last = last_content - 1;
        let span = self.lines[index].start..self.lines[last].end;
        let task_items = (index..last_content)
            .filter(|line| is_task_item(self.text(*line)))
            .count();
        let children = self.parse_list_children(index, last_content, base_indent, content_indent);

        Some((
            Block {
                kind: BlockKind::List {
                    ordered,
                    task_items,
                },
                span: span.clone(),
                content_span: span,
                children,
            },
            last_content,
        ))
    }

    fn parse_list_children(
        &self,
        start: usize,
        end: usize,
        base_indent: usize,
        content_indent: usize,
    ) -> Vec<Block> {
        let mut item_starts = Vec::new();
        for line in start..end {
            if let Some(marker) = list_marker(self.text(line)) {
                if marker.indent <= base_indent {
                    item_starts.push(line);
                }
            }
        }
        if item_starts.is_empty() {
            return Vec::new();
        }
        item_starts.push(end);

        let mut children = Vec::new();
        for pair in item_starts.windows(2) {
            let item_start = pair[0];
            let item_end = pair[1];
            let mut entries = Vec::new();
            for line in item_start..item_end {
                let text = self.text(line);
                let strip = if line == item_start {
                    list_marker(text)
                        .map(|marker| bytes_for_columns_any(text, marker.content_indent))
                        .unwrap_or(0)
                } else if text.trim().is_empty() {
                    0
                } else {
                    leading_bytes_for_columns(text, content_indent)
                };
                entries.push(NestedLine {
                    line_index: line,
                    strip,
                });
            }
            children.extend(self.parse_nested(&entries));
        }
        children
    }

    fn try_table(&self, index: usize, end: usize) -> Option<(Block, usize)> {
        if index + 1 >= end || !self.text(index).contains('|') {
            return None;
        }
        if !is_table_delimiter(self.text(index + 1)) {
            return None;
        }
        let header_cells = table_cells(self.text(index)).len();
        let delimiter_cells = table_cells(self.text(index + 1)).len();
        if header_cells == 0 || header_cells != delimiter_cells {
            return None;
        }

        let mut line = index + 2;
        while line < end && !self.is_blank(line) && self.text(line).contains('|') {
            line += 1;
        }
        let last = line - 1;
        let span = self.lines[index].start..self.lines[last].end;
        Some((
            Block {
                kind: BlockKind::Table,
                span: span.clone(),
                content_span: span,
                children: Vec::new(),
            },
            line,
        ))
    }

    fn parse_paragraph(&self, index: usize, end: usize) -> (Block, usize) {
        let start = index;
        let mut line = index;

        while line < end {
            let text = self.text(line);
            if text.trim().is_empty() {
                break;
            }
            if line > start {
                if is_setext_underline(text) {
                    let level = if text.trim_start().starts_with('=') { 1 } else { 2 };
                    let last = line;
                    let span = self.lines[start].start..self.lines[last].end;
                    let content_span = self.lines[start].start..self.lines[last - 1].content_end;
                    return (
                        Block {
                            kind: BlockKind::Heading { level, setext: true },
                            span,
                            content_span,
                            children: Vec::new(),
                        },
                        last + 1,
                    );
                }
                if self.is_block_start(line) {
                    break;
                }
            }
            line += 1;
        }

        let last = line - 1;
        let span = self.lines[start].start..self.lines[last].end;
        let content_span = self.lines[start].start..self.lines[last].content_end;
        (
            Block {
                kind: BlockKind::Paragraph,
                span,
                content_span,
                children: Vec::new(),
            },
            line,
        )
    }

    fn is_thematic_break(&self, text: &str) -> bool {
        is_thematic_break(text)
    }

    fn is_block_start(&self, index: usize) -> bool {
        if index >= self.lines.len() {
            return false;
        }
        let text = self.text(index);
        if text.trim().is_empty() {
            return true;
        }
        if self.allow_front_matter && index == 0 && text.trim_end() == "---" {
            return true;
        }
        fence_open(text).is_some()
            || atx_heading(text).is_some()
            || quote_prefix_len(text).is_some()
            || list_marker(text).is_some()
            || is_thematic_break(text)
            || html_rule(text).is_some()
            || text.trim_start().starts_with("$$")
            || text.trim_start().starts_with("\\[")
            || footnote_label(text).is_some()
            || text.trim().eq_ignore_ascii_case("[toc]")
            || (index + 1 < self.lines.len()
                && text.contains('|')
                && is_table_delimiter(self.text(index + 1)))
    }

    fn parse_nested(&self, entries: &[NestedLine]) -> Vec<Block> {
        if entries.is_empty() {
            return Vec::new();
        }

        let mut region = String::new();
        let mut map = Vec::new();

        for entry in entries {
            let line = self.lines[entry.line_index];
            let text = line.text(self.source);
            let mut strip = entry.strip.min(text.len());
            while strip > 0 && !text.is_char_boundary(strip) {
                strip -= 1;
            }

            let region_start = region.len();
            region.push_str(&text[strip..]);
            let region_content_end = region.len();
            region.push_str(line.terminator(self.source));
            let region_end = region.len();

            map.push(MapLine {
                region_start,
                region_content_end,
                region_end,
                orig_start: line.start + strip,
                orig_content_end: line.content_end,
                orig_end: line.end,
            });
        }

        let mut blocks = parse_with_options(&region, false);
        for block in &mut blocks {
            remap_block(block, &map, region.len());
        }
        blocks
    }
}

fn remap_block(block: &mut Block, map: &[MapLine], region_len: usize) {
    block.span = remap_range(&block.span, map, region_len);
    block.content_span = remap_range(&block.content_span, map, region_len);
    for child in &mut block.children {
        remap_block(child, map, region_len);
    }
}

fn remap_range(range: &Range<usize>, map: &[MapLine], region_len: usize) -> Range<usize> {
    remap_offset(range.start, map, region_len)..remap_offset(range.end, map, region_len)
}

fn remap_offset(offset: usize, map: &[MapLine], region_len: usize) -> usize {
    if map.is_empty() {
        return 0;
    }
    if offset >= region_len {
        return map.last().unwrap().orig_end;
    }

    let index = match map.binary_search_by_key(&offset, |line| line.region_start) {
        Ok(index) => index,
        Err(0) => 0,
        Err(index) => index - 1,
    };
    let line = &map[index];

    if offset <= line.region_content_end {
        line.orig_start + (offset - line.region_start)
    } else if offset <= line.region_end {
        line.orig_content_end + (offset - line.region_content_end)
    } else {
        line.orig_end
    }
}

fn leading_spaces(text: &str) -> usize {
    text.bytes().take_while(|byte| *byte == b' ').count()
}

fn indent_width(text: &str) -> usize {
    let mut width = 0;
    for byte in text.bytes() {
        match byte {
            b' ' => width += 1,
            b'\t' => width += 4 - (width % 4),
            _ => break,
        }
    }
    width
}

fn leading_bytes_for_columns(text: &str, columns: usize) -> usize {
    let mut width = 0;
    let mut bytes = 0;
    for byte in text.bytes() {
        if width >= columns {
            break;
        }
        match byte {
            b' ' => {
                width += 1;
                bytes += 1;
            }
            b'\t' => {
                width += 4 - (width % 4);
                bytes += 1;
            }
            _ => break,
        }
    }
    bytes
}

/// Bytes needed to consume `columns` of visual width, counting marker
/// characters as one column each. Used to strip a list marker from the first
/// line of an item without recursing on the same source.
fn bytes_for_columns_any(text: &str, columns: usize) -> usize {
    let mut width = 0;
    let mut bytes = 0;
    for byte in text.bytes() {
        if width >= columns {
            break;
        }
        match byte {
            b' ' => width += 1,
            b'\t' => width += 4 - (width % 4),
            _ => width += 1,
        }
        bytes += 1;
    }
    bytes
}

fn atx_heading(text: &str) -> Option<(u8, usize)> {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut index = spaces;
    let mut level = 0;
    while index < bytes.len() && bytes[index] == b'#' && level < 7 {
        level += 1;
        index += 1;
    }
    if level == 0 || level > 6 {
        return None;
    }
    if index < bytes.len() && bytes[index] != b' ' && bytes[index] != b'\t' {
        return None;
    }
    while index < bytes.len() && (bytes[index] == b' ' || bytes[index] == b'\t') {
        index += 1;
    }
    Some((level as u8, index))
}

fn fence_open(text: &str) -> Option<(u8, usize, String)> {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return None;
    }
    let bytes = text.as_bytes();
    let marker = *bytes.get(spaces)?;
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let mut index = spaces;
    while index < bytes.len() && bytes[index] == marker {
        index += 1;
    }
    let count = index - spaces;
    if count < 3 {
        return None;
    }
    let info = text[index..].trim().to_string();
    if marker == b'`' && info.contains('`') {
        return None;
    }
    Some((marker, count, info))
}

fn is_fence_close(text: &str, marker: u8, count: usize) -> bool {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return false;
    }
    let bytes = text.as_bytes();
    let mut index = spaces;
    while index < bytes.len() && bytes[index] == marker {
        index += 1;
    }
    index - spaces >= count && text[index..].trim().is_empty()
}

fn is_setext_underline(text: &str) -> bool {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return false;
    }
    let trimmed = text.trim();
    let mut chars = trimmed.chars();
    let Some(marker) = chars.next() else {
        return false;
    };
    if marker != '=' && marker != '-' {
        return false;
    }
    chars.all(|character| character == marker)
}

fn is_thematic_break(text: &str) -> bool {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return false;
    }
    let trimmed: String = text.trim().chars().filter(|c| !c.is_whitespace()).collect();
    let mut chars = trimmed.chars();
    let Some(marker) = chars.next() else {
        return false;
    };
    if marker != '*' && marker != '-' && marker != '_' {
        return false;
    }
    trimmed.chars().count() >= 3 && chars.all(|character| character == marker)
}

fn quote_prefix_len(text: &str) -> Option<usize> {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return None;
    }
    let bytes = text.as_bytes();
    if bytes.get(spaces) != Some(&b'>') {
        return None;
    }
    let mut end = spaces + 1;
    if matches!(bytes.get(end), Some(b' ') | Some(b'\t')) {
        end += 1;
    }
    Some(end)
}

fn list_marker(text: &str) -> Option<ListMarker> {
    let indent = leading_spaces(text);
    if indent > 3 {
        return None;
    }
    let rest = &text[indent..];
    let rest_bytes = rest.as_bytes();

    let (ordered, marker_len) = match rest_bytes.first()? {
        b'-' | b'+' | b'*' => (false, 1),
        b'0'..=b'9' => {
            let mut index = 0;
            while index < rest_bytes.len() && rest_bytes[index].is_ascii_digit() {
                index += 1;
            }
            if index == 0 || index > 9 {
                return None;
            }
            if !matches!(rest_bytes.get(index), Some(b'.') | Some(b')')) {
                return None;
            }
            (true, index + 1)
        }
        _ => return None,
    };

    let after = &rest[marker_len..];
    let spaces = after
        .bytes()
        .take_while(|byte| *byte == b' ' || *byte == b'\t')
        .count();
    if spaces == 0 && !after.is_empty() {
        return None;
    }
    let effective_spaces = if spaces == 0 || spaces > 4 { 1 } else { spaces };

    Some(ListMarker {
        indent,
        ordered,
        content_indent: indent + marker_len + effective_spaces,
    })
}

fn is_task_item(text: &str) -> bool {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return false;
    }
    let Some(marker) = list_marker(text) else {
        return false;
    };
    let rest = &text[marker.content_indent.min(text.len())..];
    let Some(rest) = rest
        .strip_prefix("[ ]")
        .or_else(|| rest.strip_prefix("[x]"))
        .or_else(|| rest.strip_prefix("[X]"))
    else {
        return false;
    };
    rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t')
}

fn footnote_label(text: &str) -> Option<String> {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return None;
    }
    let rest = text[spaces..].strip_prefix("[^")?;
    let close = rest.find("]:")?;
    let label = &rest[..close];
    if label.is_empty() {
        return None;
    }
    Some(label.to_string())
}

fn html_rule(text: &str) -> Option<HtmlRule> {
    let spaces = leading_spaces(text);
    if spaces > 3 {
        return None;
    }
    let trimmed = text[spaces..].trim_end();
    let lower = trimmed.to_ascii_lowercase();

    for tag in ["script", "pre", "style", "textarea"] {
        if lower.starts_with(&format!("<{tag}"))
            && matches!(lower.as_bytes().get(tag.len() + 1), None | Some(b' ') | Some(b'\t') | Some(b'>'))
        {
            return Some(HtmlRule {
                end: HtmlEnd::Token(match tag {
                    "script" => "</script",
                    "pre" => "</pre",
                    "style" => "</style",
                    _ => "</textarea",
                }),
            });
        }
    }

    if trimmed.starts_with("<!--") {
        return Some(HtmlRule { end: HtmlEnd::Token("-->") });
    }
    if trimmed.starts_with("<?") {
        return Some(HtmlRule { end: HtmlEnd::Token("?>") });
    }
    if trimmed.starts_with("<![CDATA[") {
        return Some(HtmlRule { end: HtmlEnd::Token("]]>") });
    }
    if trimmed.starts_with("<!")
        && trimmed
            .as_bytes()
            .get(2)
            .is_some_and(|byte| byte.is_ascii_uppercase())
    {
        return Some(HtmlRule { end: HtmlEnd::Token(">") });
    }

    if let Some(tag) = html_block_tag(trimmed) {
        if is_block_level_tag(tag) {
            return Some(HtmlRule { end: HtmlEnd::Blank });
        }
    }

    if is_complete_tag_line(trimmed) {
        return Some(HtmlRule { end: HtmlEnd::Blank });
    }

    None
}

fn html_block_tag(trimmed: &str) -> Option<&str> {
    let rest = trimmed.strip_prefix('<')?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let end = rest
        .find(|character: char| !(character.is_ascii_alphanumeric()))
        .unwrap_or(rest.len());
    let tag = &rest[..end];
    if tag.is_empty() {
        return None;
    }
    let after = &rest[end..];
    if !after.is_empty()
        && !after.starts_with('>')
        && !after.starts_with("/>")
        && !after.starts_with(' ')
        && !after.starts_with('\t')
    {
        return None;
    }
    Some(tag)
}

fn is_block_level_tag(tag: &str) -> bool {
    const TAGS: &[&str] = &[
        "address", "article", "aside", "base", "basefont", "blockquote", "body", "caption",
        "center", "col", "colgroup", "dd", "details", "dialog", "dir", "div", "dl", "dt",
        "fieldset", "figcaption", "figure", "footer", "form", "frame", "frameset", "h1", "h2",
        "h3", "h4", "h5", "h6", "head", "header", "hr", "html", "iframe", "legend", "li",
        "link", "main", "menu", "menuitem", "nav", "noframes", "ol", "optgroup", "option",
        "p", "param", "search", "section", "summary", "table", "tbody", "td", "tfoot", "th",
        "thead", "title", "tr", "track", "ul",
    ];
    TAGS.iter().any(|candidate| tag.eq_ignore_ascii_case(candidate))
}

fn is_complete_tag_line(trimmed: &str) -> bool {
    if !trimmed.starts_with('<') || !trimmed.ends_with('>') {
        return false;
    }
    let bytes = trimmed.as_bytes();
    let mut index = 1;
    if bytes.get(index) == Some(&b'/') {
        index += 1;
    }
    let name_start = index;
    if !bytes.get(index).is_some_and(|byte| byte.is_ascii_alphabetic()) {
        return false;
    }
    index += 1;
    while bytes
        .get(index)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
    {
        index += 1;
    }
    if index == name_start {
        return false;
    }

    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(delimiter) = quote {
            if byte == delimiter {
                quote = None;
            }
        } else if byte == b'\'' || byte == b'"' {
            quote = Some(byte);
        } else if byte == b'<' {
            return false;
        } else if byte == b'>' {
            return index == bytes.len() - 1;
        }
        index += 1;
    }
    false
}

fn is_table_delimiter(text: &str) -> bool {
    let cells = table_cells(text);
    !cells.is_empty()
        && cells.iter().all(|cell| {
            let bytes = cell.as_bytes();
            let mut index = 0;
            if bytes.get(index) == Some(&b':') {
                index += 1;
            }
            let dashes = bytes[index..].iter().take_while(|byte| **byte == b'-').count();
            if dashes == 0 {
                return false;
            }
            index += dashes;
            if bytes.get(index) == Some(&b':') {
                index += 1;
            }
            index == bytes.len()
        })
}

fn table_cells(text: &str) -> Vec<&str> {
    let trimmed = text.trim();
    let trimmed = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix('|').unwrap_or(trimmed);
    trimmed.split('|').map(str::trim).collect()
}