//! A Markdown document as a list of top-level blocks with the exact bytes between them.
//!
//! The editor reports edits as [`Patch`]es that replace a range of blocks with newly
//! serialized Markdown. Blocks it did not touch keep their original bytes, and so do the
//! separators around them, so saving rewrites only what the user changed.
//!
//! Adapted from Marpora (`crates/core/src/document.rs`, commit
//! `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
//! licensed under the Apache License, Version 2.0.

use std::ops::Range;

use jotter_md::pm::Node;
use jotter_md::{BLOCK_SEP, Flavor, block_spans, parse};
use serde::{Deserialize, Serialize};

use crate::error::DocumentError;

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

/// One top-level block and the exact separator bytes that follow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Source of the block, without trailing blank lines.
    pub text: String,
    /// Whitespace after the block, up to the next block (or end of file).
    pub sep: String,
}

/// An edit from the editor: replace `delete` blocks starting at `start` with `insert`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    pub base_version: u64,
    pub start: usize,
    pub delete: usize,
    pub insert: Vec<String>,
}

/// An edit made outside the editor (external file change), for the editor to apply.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemotePatch {
    pub version: u64,
    pub start: usize,
    pub delete: usize,
    /// ProseMirror JSON for the inserted blocks.
    pub insert: Vec<Node>,
}

/// A Markdown document whose untouched blocks and file metadata stay byte-identical.
#[derive(Debug, Clone)]
pub struct Document {
    /// Cached canonical UTF-8 source without BOM, kept in sync with `lead` and `blocks`.
    source: String,
    lead: String,
    blocks: Vec<Block>,
    bom: Option<Bom>,
    line_ending: LineEnding,
    version: u64,
    saved_version: u64,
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

        Ok(Self::from_parts(source.to_owned(), bom))
    }

    /// Create a document from valid UTF-8 without a BOM.
    pub fn from_utf8(source: impl Into<String>) -> Self {
        Self::from_parts(source.into(), None)
    }

    fn from_parts(source: String, bom: Option<Bom>) -> Self {
        let spans = block_spans(&source, &Flavor::default());
        let (lead, blocks) = split_spans(&source, &spans);
        let line_ending = detect_line_ending(&source);
        Self {
            source,
            lead,
            blocks,
            bom,
            line_ending,
            version: 0,
            saved_version: 0,
        }
    }

    /// Serialize back to the exact original bytes when untouched.
    pub fn to_bytes(&self) -> Vec<u8> {
        let bom_len = self.bom.map_or(0, |bom| bom.bytes().len());
        let mut bytes = Vec::with_capacity(bom_len + self.source.len());
        if let Some(bom) = self.bom {
            bytes.extend_from_slice(bom.bytes());
        }
        bytes.extend_from_slice(self.source.as_bytes());
        bytes
    }

    /// Cached canonical UTF-8 source, excluding the BOM.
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
        self.source.ends_with(['\n', '\r'])
    }

    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    pub fn mark_saved(&mut self, version: u64) {
        self.saved_version = version;
    }

    /// Apply an edit from the editor, preserving untouched blocks and normalizing
    /// inserted newlines to the document's line-ending style. Returns the new version.
    pub fn apply(&mut self, patch: &Patch) -> Result<u64, DocumentError> {
        if patch.base_version != self.version {
            return Err(DocumentError::StaleVersion {
                base: patch.base_version,
                current: self.version,
            });
        }
        let end = match patch.start.checked_add(patch.delete) {
            Some(end) if end <= self.blocks.len() => end,
            _ => {
                return Err(DocumentError::OutOfRange {
                    start: patch.start,
                    delete: patch.delete,
                    len: self.blocks.len(),
                });
            }
        };
        for md in &patch.insert {
            validate_markdown(md)?;
        }

        let old_len = self.blocks.len();
        let newline = self.preferred_newline();
        let block_sep = normalize_newlines(BLOCK_SEP, newline);
        let at_end = end == old_len;
        // Whatever followed the replaced range (a separator or the file tail) carries over
        // to whatever now ends the range.
        let carried = match (patch.delete, at_end) {
            (0, false) => None,
            (0, true) if old_len > 0 => Some(std::mem::replace(
                &mut self.blocks[old_len - 1].sep,
                block_sep.clone(),
            )),
            (0, true) => None,
            (_, _) => Some(self.blocks[end - 1].sep.clone()),
        };
        let inserted: Vec<Block> = patch
            .insert
            .iter()
            .map(|md| Block {
                text: normalize_newlines(md, newline),
                sep: block_sep.clone(),
            })
            .collect();
        let count = inserted.len();
        self.blocks.splice(patch.start..end, inserted);

        let range_end = patch.start + count;
        if let Some(sep) = carried
            && range_end > 0
        {
            self.blocks[range_end - 1].sep = sep;
        }
        if !self.blocks.is_empty() {
            self.keep_apart(
                patch.start.saturating_sub(1),
                range_end.min(self.blocks.len() - 1),
                newline,
            );
        } else {
            self.lead.clear();
        }
        self.sync_source();
        self.version += 1;
        Ok(self.version)
    }

    /// Replace the whole source (an external change) and return the minimal
    /// block-range [`RemotePatch`] for the editor to apply.
    pub fn replace_all(
        &mut self,
        new_source: &str,
        flavor: &Flavor,
    ) -> Result<RemotePatch, DocumentError> {
        validate_markdown(new_source)?;

        let parsed = parse(new_source, flavor);
        let (lead, blocks) = split_spans(new_source, &parsed.blocks);
        let old: Vec<&str> = self.blocks.iter().map(|b| b.text.as_str()).collect();
        let new: Vec<&str> = blocks.iter().map(|b| b.text.as_str()).collect();
        let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let max_suffix = old.len().min(new.len()) - prefix;
        let suffix = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(max_suffix)
            .take_while(|(a, b)| a == b)
            .count();

        let insert = parsed.doc.content[prefix..new.len() - suffix].to_vec();
        let next_version = self.version + 1;
        let patch = RemotePatch {
            version: next_version,
            start: prefix,
            delete: old.len() - prefix - suffix,
            insert,
        };
        self.lead = lead;
        self.blocks = blocks;
        self.source = new_source.to_owned();
        self.line_ending = detect_line_ending(&self.source);
        self.version = next_version;
        Ok(patch)
    }

    fn preferred_newline(&self) -> &'static str {
        match self.line_ending {
            LineEnding::CrLf => "\r\n",
            LineEnding::Cr => "\r",
            LineEnding::Lf | LineEnding::None => "\n",
            LineEnding::Mixed => first_newline(&self.source).unwrap_or("\n"),
        }
    }

    fn sync_source(&mut self) {
        let len = self.lead.len()
            + self
                .blocks
                .iter()
                .map(|b| b.text.len() + b.sep.len())
                .sum::<usize>();
        let mut out = String::with_capacity(len);
        out.push_str(&self.lead);
        for block in &self.blocks {
            out.push_str(&block.text);
            out.push_str(&block.sep);
        }
        self.line_ending = detect_line_ending(&out);
        self.source = out;
    }

    /// Make sure adjacent blocks in `first..=last` cannot merge when the separator
    /// between them has no blank line (e.g. `# H\ntext` in the original).
    fn keep_apart(&mut self, first: usize, last: usize, newline: &str) {
        let blank = normalize_newlines(BLOCK_SEP, newline);
        for i in first..last {
            let (a, b) = (&self.blocks[i], &self.blocks[i + 1]);
            let has_blank = count_line_breaks(&a.sep) >= 2;
            if !has_blank && !(self_contained(&a.text) || self_contained(&b.text)) {
                self.blocks[i].sep = blank.clone();
            }
        }
    }
}

/// Blocks that neither absorb the next line nor get absorbed by the previous one
/// (they interrupt paragraphs), so a single newline next to them is safe.
/// `$$` math is not one of them: comrak parses it inside a paragraph.
fn self_contained(md: &str) -> bool {
    let t = md.trim_start();
    (t.starts_with('#') && !t.contains(['\n', '\r'])) || t.starts_with("```") || t.starts_with("~~~")
}

fn validate_markdown(markdown: &str) -> Result<(), DocumentError> {
    if markdown
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(DocumentError::InvalidReplacement(
            "control bytes other than tab/newline are not allowed",
        ));
    }
    Ok(())
}

fn split_spans(src: &str, spans: &[Range<usize>]) -> (String, Vec<Block>) {
    let lead = spans.first().map_or(src, |s| &src[..s.start]).to_owned();
    let blocks = spans
        .iter()
        .enumerate()
        .map(|(i, span)| {
            let next = spans.get(i + 1).map_or(src.len(), |s| s.start);
            Block {
                text: src[span.clone()].to_owned(),
                sep: src[span.end..next].to_owned(),
            }
        })
        .collect();
    (lead, blocks)
}

fn normalize_newlines(markdown: &str, newline: &str) -> String {
    let lf_normalized = markdown.replace("\r\n", "\n").replace('\r', "\n");
    if newline == "\n" {
        lf_normalized
    } else {
        lf_normalized.replace('\n', newline)
    }
}

fn count_line_breaks(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'\r' => {
                count += 1;
                index += if bytes.get(index + 1) == Some(&b'\n') {
                    2
                } else {
                    1
                };
            }
            b'\n' => {
                count += 1;
                index += 1;
            }
            _ => index += 1,
        }
    }
    count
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
