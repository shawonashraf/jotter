//! Static SVG rendering hooks for clean export.
//!
//! Export never runs JavaScript to render math or diagrams. Instead, callers
//! extract renderable assets from the `comrak` AST with
//! [`crate::ExportService::collect_renderables`], render them offline if
//! desired, and inject the resulting SVG fragments through a
//! [`StaticSvgRenderer`]. Every returned fragment is sanitized before being
//! inserted into exported HTML.

use std::collections::HashMap;

use crate::error::ExportError;
use crate::options::ExportReport;
use crate::sanitize;

/// Renders math expressions and diagram fences to static SVG fragments.
///
/// Returning `Ok("")` requests the built-in deterministic fallback (static
/// MathML for math, or the built-in Mermaid subset / source fallback for
/// diagrams).
pub trait StaticSvgRenderer {
    fn render_math(&self, tex: &str, display: bool) -> Result<String, ExportError>;
    fn render_diagram(&self, kind: &str, source: &str) -> Result<String, ExportError>;
}

/// Default renderer that delegates every math and diagram node to the built-in
/// deterministic fallback.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopSvgRenderer;

impl StaticSvgRenderer for NoopSvgRenderer {
    fn render_math(&self, _tex: &str, _display: bool) -> Result<String, ExportError> {
        Ok(String::new())
    }

    fn render_diagram(&self, _kind: &str, _source: &str) -> Result<String, ExportError> {
        Ok(String::new())
    }
}

/// Pre-rendered SVG lookup table keyed by `(tex, display)` and
/// `(kind, source)`.
#[derive(Debug, Clone, Default)]
pub struct MapSvgRenderer {
    pub math: HashMap<(String, bool), String>,
    pub diagrams: HashMap<(String, String), String>,
}

impl StaticSvgRenderer for MapSvgRenderer {
    fn render_math(&self, tex: &str, display: bool) -> Result<String, ExportError> {
        Ok(self
            .math
            .get(&(tex.to_string(), display))
            .cloned()
            .unwrap_or_default())
    }

    fn render_diagram(&self, kind: &str, source: &str) -> Result<String, ExportError> {
        Ok(self
            .diagrams
            .get(&(kind.to_string(), source.to_string()))
            .cloned()
            .unwrap_or_default())
    }
}

/// Renderable math and diagram assets discovered in a document's Markdown AST.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportAssets {
    pub math: Vec<(String, bool)>,
    pub diagrams: Vec<(String, String)>,
}

pub(crate) fn code_block_lang(info: &str) -> String {
    info.split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub(crate) fn is_diagram_lang(lang: &str) -> bool {
    matches!(lang, "mermaid" | "flowchart" | "flow" | "sequence")
}

pub(crate) fn normalize_diagram_source(literal: &str) -> &str {
    literal.strip_suffix('\n').unwrap_or(literal)
}

pub(crate) fn sanitize_fragment(fragment: &str, report: &mut ExportReport) -> String {
    let (cleaned, mut transformations) = sanitize::sanitize(fragment);
    report.transformations.append(&mut transformations);
    cleaned
}
