/// A single source line. `content_end` excludes the line terminator;
/// `end` includes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Line {
    pub(crate) start: usize,
    pub(crate) content_end: usize,
    pub(crate) end: usize,
}

impl Line {
    pub(crate) fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start..self.content_end]
    }

    pub(crate) fn terminator<'a>(&self, source: &'a str) -> &'a str {
        &source[self.content_end..self.end]
    }
}

/// Split on LF, CRLF, and CR without changing any byte offsets.
pub(crate) fn split_lines(source: &str) -> Vec<Line> {
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                let content_end = index;
                if index + 1 < bytes.len() && bytes[index + 1] == b'\n' {
                    index += 2;
                } else {
                    index += 1;
                }
                lines.push(Line {
                    start,
                    content_end,
                    end: index,
                });
                start = index;
            }
            b'\n' => {
                index += 1;
                lines.push(Line {
                    start,
                    content_end: index - 1,
                    end: index,
                });
                start = index;
            }
            _ => index += 1,
        }
    }

    if start < bytes.len() {
        lines.push(Line {
            start,
            content_end: bytes.len(),
            end: bytes.len(),
        });
    }

    lines
}