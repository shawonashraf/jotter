use std::collections::HashMap;
use std::fmt::Write as _;

use comrak::html::{ChildRendering, Context, format_document_with_formatter, format_node_default};
use comrak::nodes::{AlertType, AstNode, NodeValue};
use comrak::options::Plugins;
use comrak::{Arena, Options, parse_document};
use jotter_md::{Flavor, options as md_options};

use crate::diagram;
use crate::error::ExportError;
use crate::html::{Attribute, Tag, map_tags};
use crate::mathml;
use crate::options::ExportReport;
use crate::svg::{self, ExportAssets, StaticSvgRenderer};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeadingInfo {
    pub(crate) level: u8,
    pub(crate) text: String,
    pub(crate) slug: String,
}

pub(crate) fn comrak_options() -> Options<'static> {
    let mut options = md_options(&Flavor::all());
    options.extension.alerts = true;
    options.extension.math_code = true;
    options.parse.leave_footnote_definitions = false;
    options.render.tasklist_classes = true;
    options.render.r#unsafe = true;
    options
}

pub(crate) fn collect_renderables(source: &str) -> ExportAssets {
    let arena = Arena::new();
    let root = parse_document(&arena, source, &comrak_options());
    let mut assets = ExportAssets::default();

    for node in root.descendants() {
        match &node.data().value {
            NodeValue::Math(math) => {
                assets
                    .math
                    .push((math.literal.trim().to_string(), math.display_math));
            }
            NodeValue::CodeBlock(code) => {
                let lang = svg::code_block_lang(&code.info);
                if lang == "math" {
                    assets.math.push((code.literal.trim().to_string(), true));
                } else if svg::is_diagram_lang(&lang) {
                    assets.diagrams.push((
                        lang,
                        svg::normalize_diagram_source(&code.literal).to_string(),
                    ));
                }
            }
            _ => {}
        }
    }

    assets
}

pub(crate) fn collect_headings<'a>(root: &'a AstNode<'a>) -> Vec<HeadingInfo> {
    let mut headings = Vec::new();
    for node in root.descendants() {
        if let NodeValue::Heading(heading) = &node.data().value {
            headings.push(HeadingInfo {
                level: heading.level,
                text: plain_node_text(node),
                slug: String::new(),
            });
        }
    }

    let mut seen: HashMap<String, usize> = HashMap::new();
    for heading in &mut headings {
        let base = slugify(&heading.text);
        let count = seen.entry(base.clone()).or_insert(0);
        *count += 1;
        heading.slug = if *count == 1 {
            base
        } else {
            format!("{base}-{count}")
        };
    }

    headings
}

pub(crate) fn first_heading_text<'a>(root: &'a AstNode<'a>) -> Option<String> {
    root.descendants().find_map(|node| match &node.data().value {
        NodeValue::Heading(heading) if heading.level == 1 => {
            let text = plain_node_text(node);
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    })
}

struct RenderState<'a> {
    headings: &'a [HeadingInfo],
    heading_index: usize,
    compatibility_dom: bool,
    emit_heading_ids: bool,
    renderer: &'a dyn StaticSvgRenderer,
    report: &'a mut ExportReport,
    error: Option<ExportError>,
}

pub(crate) fn render_ast<'a>(
    root: &'a AstNode<'a>,
    options: &Options<'_>,
    headings: &[HeadingInfo],
    compatibility_dom: bool,
    renderer: &dyn StaticSvgRenderer,
    report: &mut ExportReport,
) -> Result<String, ExportError> {
    let mut output = String::new();
    let emit_heading_ids = compatibility_dom || has_toc(root);
    let state = RenderState {
        headings,
        heading_index: 0,
        compatibility_dom,
        emit_heading_ids,
        renderer,
        report,
        error: None,
    };
    let plugins = Plugins::default();
    let result = format_document_with_formatter(
        root,
        options,
        &mut output,
        &plugins,
        format_node,
        state,
    );
    match result {
        Ok(state) => {
            if let Some(error) = state.error {
                return Err(error);
            }
            Ok(output)
        }
        Err(_) => Err(ExportError::Message(
            "failed to format Markdown AST to HTML".to_string(),
        )),
    }
}

fn format_node<'a>(
    context: &mut Context<RenderState<'_>>,
    node: &'a AstNode<'a>,
    entering: bool,
) -> Result<ChildRendering, std::fmt::Error> {
    if context.user.error.is_some() {
        return Ok(ChildRendering::Skip);
    }

    match &node.data().value {
        NodeValue::FrontMatter(_) => Ok(ChildRendering::Skip),
        NodeValue::Text(text) => {
            if entering {
                write_text_with_shortcodes(context, text)?;
            }
            Ok(ChildRendering::Skip)
        }
        NodeValue::Paragraph => {
            if is_toc_paragraph(node) {
                if entering {
                    context.cr()?;
                    context.write_str(&render_toc(context.user.headings))?;
                    context
                        .user
                        .report
                        .transformations
                        .push("rendered [toc] as a static table of contents".to_string());
                }
                return Ok(ChildRendering::Skip);
            }
            if let Some(tex) = sole_display_math(node) {
                if entering {
                    context.cr()?;
                    render_math_node(context, &tex, true, true)?;
                }
                return Ok(ChildRendering::Skip);
            }
            format_node_default(context, node, entering)
        }
        NodeValue::Math(math) => {
            if entering {
                render_math_node(context, math.literal.trim(), math.display_math, false)?;
            }
            Ok(ChildRendering::Skip)
        }
        NodeValue::CodeBlock(code) => {
            let lang = svg::code_block_lang(&code.info);
            if lang == "math" {
                if entering {
                    context.cr()?;
                    render_math_node(context, code.literal.trim(), true, true)?;
                }
                return Ok(ChildRendering::Skip);
            }
            if svg::is_diagram_lang(&lang) {
                if entering {
                    context.cr()?;
                    render_diagram_node(
                        context,
                        &lang,
                        svg::normalize_diagram_source(&code.literal),
                    )?;
                }
                return Ok(ChildRendering::Skip);
            }
            format_node_default(context, node, entering)
        }
        NodeValue::Alert(alert) => {
            let (kind, default_title) = alert_kind_and_title(alert.alert_type);
            if entering {
                let title = alert.title.as_deref().unwrap_or(default_title);
                context.cr()?;
                writeln!(
                    context,
                    "<div class=\"md-alert md-alert-{kind}\" data-alert=\"{kind}\"><p class=\"md-alert-title\">{}</p>",
                    escape_html(title)
                )?;
                context
                    .user
                    .report
                    .transformations
                    .push(format!("rendered {kind} alert as a compatibility block"));
            } else {
                context.cr()?;
                context.write_str("</div>\n")?;
            }
            Ok(ChildRendering::HTML)
        }
        NodeValue::Heading(heading) if context.user.emit_heading_ids => {
            if entering {
                context.cr()?;
                let level = heading.level;
                let slug = context
                    .user
                    .headings
                    .get(context.user.heading_index)
                    .map(|info| info.slug.as_str());
                write!(context, "<h{level}")?;
                if let Some(slug) = slug {
                    write!(context, " id=\"{}\"", escape_html(slug))?;
                }
                if context.user.compatibility_dom {
                    write!(context, " class=\"md-heading md-heading-{level}\"")?;
                }
                context.write_str(">")?;
                context.user.heading_index += 1;
            } else {
                writeln!(context, "</h{}>", heading.level)?;
            }
            Ok(ChildRendering::HTML)
        }
        _ => format_node_default(context, node, entering),
    }
}

fn render_math_node(
    context: &mut Context<RenderState<'_>>,
    tex: &str,
    display: bool,
    block_wrapper: bool,
) -> Result<(), std::fmt::Error> {
    let rendered = match context.user.renderer.render_math(tex, display) {
        Ok(value) => value,
        Err(error) => {
            context.user.error = Some(error);
            return Ok(());
        }
    };

    if !rendered.trim().is_empty() {
        let cleaned = svg::sanitize_fragment(&rendered, context.user.report);
        if display {
            let tag = if block_wrapper { "div" } else { "span" };
            let trailing = if block_wrapper { "\n" } else { "" };
            write!(
                context,
                "<{tag} class=\"math-display md-math-block\" data-math-style=\"display\">{cleaned}</{tag}>{trailing}"
            )?;
            context
                .user
                .report
                .transformations
                .push("rendered display math as static SVG".to_string());
        } else {
            write!(
                context,
                "<span class=\"math-inline md-inline-math\" data-math-style=\"inline\">{cleaned}</span>"
            )?;
            context
                .user
                .report
                .transformations
                .push("rendered inline math as static SVG".to_string());
        }
        return Ok(());
    }

    let fallback = mathml::render(tex, display);
    if display && block_wrapper {
        writeln!(
            context,
            "<div class=\"md-math-block-wrapper\">{fallback}</div>"
        )?;
        context
            .user
            .report
            .transformations
            .push("rendered display math as MathML".to_string());
    } else if display {
        context.write_str(&fallback)?;
        context
            .user
            .report
            .transformations
            .push("rendered display math as MathML".to_string());
    } else {
        context.write_str(&fallback)?;
        context
            .user
            .report
            .transformations
            .push("rendered inline math as MathML".to_string());
    }
    Ok(())
}

fn render_diagram_node(
    context: &mut Context<RenderState<'_>>,
    kind: &str,
    source: &str,
) -> Result<(), std::fmt::Error> {
    let rendered = match context.user.renderer.render_diagram(kind, source) {
        Ok(value) => value,
        Err(error) => {
            context.user.error = Some(error);
            return Ok(());
        }
    };

    if !rendered.trim().is_empty() {
        let cleaned = svg::sanitize_fragment(&rendered, context.user.report);
        writeln!(
            context,
            "<div class=\"md-diagram-panel\" data-diagram=\"{}\">{cleaned}</div>",
            escape_html(kind)
        )?;
        context
            .user
            .report
            .transformations
            .push(format!("rendered {kind} diagram as static SVG"));
        return Ok(());
    }

    if matches!(kind, "mermaid" | "flowchart") {
        if let Some(fallback_svg) = diagram::render_mermaid(source) {
            let cleaned = svg::sanitize_fragment(&fallback_svg, context.user.report);
            writeln!(context, "<div class=\"md-diagram-panel\">{cleaned}</div>")?;
            context
                .user
                .report
                .transformations
                .push("rendered Mermaid diagram as static SVG".to_string());
            return Ok(());
        }
        writeln!(
            context,
            "<pre><code class=\"language-{}\">{}</code></pre>",
            escape_html(kind),
            escape_html(source)
        )?;
        context
            .user
            .report
            .transformations
            .push("unsupported Mermaid diagram kept as source".to_string());
        return Ok(());
    }

    writeln!(
        context,
        "<pre><code class=\"language-{}\">{}</code></pre>",
        escape_html(kind),
        escape_html(source)
    )?;
    context
        .user
        .report
        .transformations
        .push(format!("unsupported {kind} diagram kept as source"));
    Ok(())
}

/// Replaces `:shortcode:` tokens inside `NodeValue::Text` nodes using the
/// cached `emojis` crate. Code blocks, inline code, math, HTML, and front
/// matter are separate AST variants and never pass through this function.
fn write_text_with_shortcodes(
    context: &mut Context<RenderState<'_>>,
    text: &str,
) -> std::fmt::Result {
    let bytes = text.as_bytes();
    let mut cursor = 0;
    let mut literal_start = 0;

    while cursor < bytes.len() {
        if bytes[cursor] != b':' {
            cursor += 1;
            continue;
        }
        let name_start = cursor + 1;
        let mut name_end = name_start;
        while name_end < bytes.len()
            && (bytes[name_end].is_ascii_alphanumeric()
                || matches!(bytes[name_end], b'_' | b'+' | b'-'))
        {
            name_end += 1;
        }
        if name_end > name_start
            && bytes.get(name_end) == Some(&b':')
            && let Some(emoji) = emojis::get_by_shortcode(&text[name_start..name_end])
        {
            if cursor > literal_start {
                context.escape(&text[literal_start..cursor])?;
            }
            context.write_str(emoji.as_str())?;
            cursor = name_end + 1;
            literal_start = cursor;
            continue;
        }
        cursor += 1;
    }

    if literal_start < text.len() {
        context.escape(&text[literal_start..])?;
    }
    Ok(())
}

fn has_toc<'a>(root: &'a AstNode<'a>) -> bool {
    root.descendants()
        .any(|node| matches!(node.data().value, NodeValue::Paragraph) && is_toc_paragraph(node))
}

fn is_toc_paragraph<'a>(paragraph: &'a AstNode<'a>) -> bool {
    let mut children = paragraph.children();
    let Some(first) = children.next() else {
        return false;
    };
    if children.next().is_some() {
        return false;
    }
    matches!(
        &first.data().value,
        NodeValue::Text(text) if text.trim().eq_ignore_ascii_case("[toc]")
    )
}

fn sole_display_math<'a>(paragraph: &'a AstNode<'a>) -> Option<String> {
    let mut children = paragraph.children();
    let first = children.next()?;
    if children.next().is_some() {
        return None;
    }
    match &first.data().value {
        NodeValue::Math(math) if math.display_math => Some(math.literal.trim().to_string()),
        _ => None,
    }
}

fn alert_kind_and_title(alert_type: AlertType) -> (&'static str, &'static str) {
    match alert_type {
        AlertType::Note => ("note", "Note"),
        AlertType::Tip => ("tip", "Tip"),
        AlertType::Important => ("important", "Important"),
        AlertType::Warning => ("warning", "Warning"),
        AlertType::Caution => ("caution", "Caution"),
    }
}

fn render_toc(headings: &[HeadingInfo]) -> String {
    let mut html = String::from(
        "<nav class=\"md-toc\" aria-label=\"Table of contents\"><ul class=\"md-toc-content\">\n",
    );
    for heading in headings {
        let _ = writeln!(
            html,
            "<li class=\"md-toc-item md-toc-h{level}\"><a href=\"#{slug}\">{text}</a></li>",
            level = heading.level,
            slug = heading.slug,
            text = escape_html(&heading.text)
        );
    }
    html.push_str("</ul></nav>\n");
    html
}

fn plain_node_text<'a>(node: &'a AstNode<'a>) -> String {
    let mut out = String::new();
    for descendant in node.descendants().skip(1) {
        match &descendant.data().value {
            NodeValue::Text(text) => out.push_str(text),
            NodeValue::Code(code) => out.push_str(&code.literal),
            NodeValue::Math(math) => out.push_str(math.literal.trim()),
            NodeValue::SoftBreak | NodeValue::LineBreak => out.push(' '),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn slugify(text: &str) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for character in text.chars() {
        if character.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(character.to_ascii_lowercase());
        } else if !slug.is_empty() {
            pending_dash = true;
        }
    }
    if slug.is_empty() {
        "section".to_string()
    } else {
        slug
    }
}

pub(crate) fn apply_compatibility(html: &str) -> String {
    map_tags(html, |tag| {
        if tag.closing {
            return;
        }
        let name = tag.name.to_ascii_lowercase();
        match name.as_str() {
            "p" => add_class(tag, "md-paragraph"),
            "a" => add_class(tag, "md-link"),
            "img" => add_class(tag, "md-image"),
            "pre" => add_class(tag, "md-fences"),
            "table" => add_class(tag, "md-table"),
            "blockquote" => add_class(tag, "md-quote"),
            "ul" | "ol" => {
                let task_list = tag.attrs.iter().any(|attr| {
                    attr.name == "class"
                        && attr
                            .value
                            .as_deref()
                            .is_some_and(|value| value.contains("contains-task-list"))
                });
                if task_list {
                    add_class(tag, "md-task-list");
                } else {
                    add_class(tag, "md-list");
                }
            }
            "li" => {
                let task_item = tag.attrs.iter().any(|attr| {
                    attr.name == "class"
                        && attr
                            .value
                            .as_deref()
                            .is_some_and(|value| value.contains("task-list-item"))
                });
                if task_item {
                    add_class(tag, "md-task-list-item");
                }
            }
            "section" => add_class(tag, "md-footnotes"),
            _ => {}
        }
    })
}

fn add_class(tag: &mut Tag, class: &str) {
    if let Some(attr) = tag.attrs.iter_mut().find(|attr| attr.name == "class") {
        let value = attr.value.get_or_insert_with(String::new);
        if !value.split_whitespace().any(|existing| existing == class) {
            if !value.is_empty() {
                value.push(' ');
            }
            value.push_str(class);
        }
        attr.quote = Some('"');
    } else {
        tag.attrs.push(Attribute {
            name: "class".to_string(),
            value: Some(class.to_string()),
            quote: Some('"'),
        });
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
