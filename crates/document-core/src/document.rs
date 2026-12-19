use crate::block::Block;
use crate::error::DocumentError;
use crate::parser::parse_blocks;

/// Byte-order mark preserved by the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bom {
    Utf8,
}

impl Bom {
    fn bytes(self) -> &'static [u8] {
        match self {
            Bom::Utf8 => &[0xEF, 0xBB, 0xBF],
        }
    }
}

/// Detected line-ending style of the canonical source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
    Mixed,
    None,
}

/// A Markdown document whose canonical representation is its original source.
#[derive(Debug, Clone)]
pub struct Document {
    source: String,
    bom: Option<Bom>,
    line_ending: LineEnding,
    blocks: Vec<crate::block::Block>,
}

impl Document {
    /// Decode bytes using the documented malformed-UTF-8 policy: reject.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DocumentError> {
        let (bom, rest) = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            (Some(Bom::Utf8), &bytes[3..])
        } else {
            (None, bytes)
        };

        let source = std::str::from_utf8(rest).map_err(|error| DocumentError::MalformedUtf8 {
            valid_up_to: error.valid_up_to(),
            error_len: error.error_len(),
        })?;

        Ok(Self::from_parts(source.to_string(), bom))
    }

    /// Create a document from valid UTF-8 without a BOM.
    pub fn from_utf8(source: impl Into<String>) -> Self {
        Self::from_parts(source.into(), None)
    }

    fn from_parts(source: String, bom: Option<Bom>) -> Self {
        let line_ending = detect_line_ending(&source);
        let blocks = parse_blocks(&source);
        Self {
            source,
            bom,
            line_ending,
            blocks,
        }
    }

    /// Serialize back to the original bytes when untouched.
    pub fn to_bytes(&self) -> Vec<u8> {
        let bom_len = self.bom.map_or(0, |bom| bom.bytes().len());
        let mut bytes = Vec::with_capacity(bom_len + self.source.len());
        if let Some(bom) = self.bom {
            bytes.extend_from_slice(bom.bytes());
        }
        bytes.extend_from_slice(self.source.as_bytes());
        bytes
    }

    /// Editable source, excluding the BOM.
    pub fn as_str(&self) -> &str {
        &self.source
    }

    pub fn bom(&self) -> Option<Bom> {
        self.bom
    }

    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    pub fn has_final_newline(&self) -> bool {
        self.source.ends_with('\n') || self.source.ends_with('\r')
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.get(index)
    }

    pub fn block_text(&self, index: usize) -> Option<&str> {
        self.blocks
            .get(index)
            .map(|block| &self.source[block.span.clone()])
    }

    pub fn source_len(&self) -> usize {
        self.source.len()
    }

    /// Replace one block's source span and reparse the document.
    ///
    /// Replacement line endings are normalized to the document's style. When
    /// the original block ended with a line terminator, the replacement is
    /// kept terminated so following blocks do not shift into it.
    pub fn replace_block(
        &mut self,
        index: usize,
        markdown: &str,
    ) -> Result<(), DocumentError> {
        let block = self
            .blocks
            .get(index)
            .ok_or(DocumentError::BlockIndexOutOfBounds {
                index,
                len: self.blocks.len(),
            })?;
        let span = block.span.clone();

        if markdown.chars().any(|character| {
            character == '\0'
                || (character.is_control()
                    && character != '\n'
                    && character != '\r'
                    && character != '\t')
        }) {
            return Err(DocumentError::InvalidReplacement(
                "control bytes other than tab/newline are not allowed",
            ));
        }

        let had_terminator = self.source[span.clone()].ends_with(['\n', '\r']);
        let mut replacement = normalize_newlines(markdown, self.preferred_newline());
        if had_terminator
            && !replacement.is_empty()
            && !replacement.ends_with(['\n', '\r'])
        {
            replacement.push_str(self.preferred_newline());
        }

        let mut source = String::with_capacity(
            self.source.len() - (span.end - span.start) + replacement.len(),
        );
        source.push_str(&self.source[..span.start]);
        source.push_str(&replacement);
        source.push_str(&self.source[span.end..]);

        self.line_ending = detect_line_ending(&source);
        self.blocks = parse_blocks(&source);
        self.source = source;
        Ok(())
    }

    fn preferred_newline(&self) -> &'static str {
        match self.line_ending {
            LineEnding::CrLf => "\r\n",
            LineEnding::Cr => "\r",
            LineEnding::Lf | LineEnding::None => "\n",
            LineEnding::Mixed => first_newline(&self.source).unwrap_or("\n"),
        }
    }
}

fn normalize_newlines(markdown: &str, newline: &str) -> String {
    let lf_normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
    if newline == "\n" {
        lf_normalized
    } else {
        lf_normalized.replace('\n', newline)
    }
}

fn first_newline(source: &str) -> Option<&'static str> {
    let bytes = source.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                if bytes.get(index + 1) == Some(&b'\n') {
                    return Some("\r\n");
                }
                return Some("\r");
            }
            b'\n' => return Some("\n"),
            _ => index += 1,
        }
    }
    None
}

fn detect_line_ending(source: &str) -> LineEnding {
    let bytes = source.as_bytes();
    let mut lf = 0;
    let mut crlf = 0;
    let mut cr = 0;
    let mut index = 0;

    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                if bytes.get(index + 1) == Some(&b'\n') {
                    crlf += 1;
                    index += 2;
                } else {
                    cr += 1;
                    index += 1;
                }
            }
            b'\n' => {
                lf += 1;
                index += 1;
            }
            _ => index += 1,
        }
    }

    match (lf, crlf, cr) {
        (0, 0, 0) => LineEnding::None,
        (_, 0, 0) => LineEnding::Lf,
        (0, _, 0) => LineEnding::CrLf,
        (0, 0, _) => LineEnding::Cr,
        _ => LineEnding::Mixed,
    }
}