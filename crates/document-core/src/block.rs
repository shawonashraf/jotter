use std::ops::Range;

/// The structural kind of a Markdown block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    FrontMatter,
    Heading { level: u8, setext: bool },
    Paragraph,
    BlockQuote,
    List { ordered: bool, task_items: usize },
    CodeBlock { fenced: bool, info: String },
    Html,
    Math,
    Table,
    Footnote { label: String },
    ThematicBreak,
    Toc,
    Blank,
}

/// A parsed block with exact byte spans into the canonical source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub(crate) kind: BlockKind,
    pub(crate) span: Range<usize>,
    pub(crate) content_span: Range<usize>,
    pub(crate) children: Vec<Block>,
}

impl Block {
    pub fn kind(&self) -> &BlockKind {
        &self.kind
    }

    /// Full source span, including the block's line terminator when present.
    pub fn span(&self) -> Range<usize> {
        self.span.clone()
    }

    /// Span of the block's meaningful content, excluding structural markers
    /// and (where applicable) the trailing line terminator.
    pub fn content_span(&self) -> Range<usize> {
        self.content_span.clone()
    }

    /// Nested blocks (for example a list inside a block quote).
    pub fn children(&self) -> &[Block] {
        &self.children
    }
}