//! Small, deterministic Mermaid-compatible static renderer.
//!
//! This intentionally supports the flowchart and sequence-diagram subset used
//! by the synthetic fixtures and common notes. Unsupported constructs return
//! `None`, allowing the caller to keep a safe source fallback instead of
//! executing script or silently dropping content.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};

static DIAGRAM_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Rectangle,
    Rounded,
    Decision,
    Circle,
    Stadium,
}

#[derive(Debug, Clone)]
struct Node {
    id: String,
    label: String,
    shape: Shape,
}

#[derive(Debug, Clone)]
struct Edge {
    from: String,
    to: String,
    label: Option<String>,
    dotted: bool,
    arrow: bool,
}

pub(crate) fn render_mermaid(source: &str) -> Option<String> {
    let first = source.lines().find(|line| !line.trim().is_empty())?.trim();
    if first.eq_ignore_ascii_case("sequenceDiagram") {
        return render_sequence(source);
    }
    render_flowchart(source)
}

fn render_flowchart(source: &str) -> Option<String> {
    let mut lines = source.lines().filter(|line| !line.trim().is_empty());
    let header = lines.next()?.trim();
    let mut header_parts = header.split_whitespace();
    let keyword = header_parts.next()?;
    if keyword != "graph" && keyword != "flowchart" {
        return None;
    }
    let direction = header_parts.next().unwrap_or("TD").to_ascii_uppercase();
    if !matches!(direction.as_str(), "TD" | "TB" | "BT" | "LR" | "RL") {
        return None;
    }

    let mut nodes: Vec<Node> = Vec::new();
    let mut edges: Vec<Edge> = Vec::new();
    for raw in lines {
        let line = raw.trim();
        if line.starts_with("%%")
            || line == "end"
            || line.starts_with("subgraph ")
            || line.starts_with("style ")
            || line.starts_with("classDef ")
            || line.starts_with("class ")
            || line.starts_with("click ")
            || line.starts_with("direction ")
        {
            continue;
        }
        parse_flow_statement(line, &mut nodes, &mut edges)?;
    }
    if nodes.is_empty() {
        return None;
    }

    let ranks = rank_nodes(&nodes, &edges);
    let mut by_rank: BTreeMap<usize, Vec<&Node>> = BTreeMap::new();
    for node in &nodes {
        by_rank.entry(ranks[node.id.as_str()]).or_default().push(node);
    }

    let horizontal = matches!(direction.as_str(), "LR" | "RL");
    let max_per_rank = by_rank.values().map(Vec::len).max().unwrap_or(1);
    let rank_count = by_rank.len().max(1);
    let margin = 30usize;
    let cell_w = 190usize;
    let cell_h = 105usize;
    let width = if horizontal {
        margin * 2 + rank_count * cell_w
    } else {
        (margin * 2 + max_per_rank * cell_w).max(420)
    };
    let height = if horizontal {
        (margin * 2 + max_per_rank * cell_h).max(220)
    } else {
        margin * 2 + rank_count * cell_h
    };

    let mut positions: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (rank, group) in &by_rank {
        for (index, node) in group.iter().enumerate() {
            let primary = margin + rank * if horizontal { cell_w } else { cell_h };
            let secondary = margin + index * if horizontal { cell_h } else { cell_w };
            let (x, y) = if horizontal {
                (primary, secondary)
            } else {
                (secondary, primary)
            };
            positions.insert(&node.id, (x, y));
        }
    }

    let id = DIAGRAM_ID.fetch_add(1, Ordering::Relaxed);
    let marker = format!("jotter-arrow-{id}");
    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"md-diagram md-diagram-flowchart\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"Flowchart diagram\"><defs><marker id=\"{marker}\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"currentColor\"/></marker></defs>"
    );

    for edge in &edges {
        let (Some(&(x1, y1)), Some(&(x2, y2))) = (
            positions.get(edge.from.as_str()),
            positions.get(edge.to.as_str()),
        ) else {
            continue;
        };
        let (x1, y1) = (x1 + 60, y1 + 25);
        let (x2, y2) = (x2 + 60, y2 + 25);
        let class = if edge.dotted { "md-diagram-edge dotted" } else { "md-diagram-edge" };
        let marker_attr = if edge.arrow {
            format!(" marker-end=\"url(#{marker})\"")
        } else {
            String::new()
        };
        let _ = write!(
            svg,
            "<line class=\"{class}\" x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" stroke=\"currentColor\" stroke-width=\"1.5\"{marker_attr}/>"
        );
        if let Some(label) = &edge.label {
            let x = (x1 + x2) / 2;
            let y = (y1 + y2) / 2;
            let _ = write!(
                svg,
                "<text class=\"md-diagram-edge-label\" x=\"{x}\" y=\"{y}\" text-anchor=\"middle\" dominant-baseline=\"middle\">{}</text>",
                escape_xml(label)
            );
        }
    }

    for node in &nodes {
        let Some(&(x, y)) = positions.get(node.id.as_str()) else {
            continue;
        };
        let label = escape_xml(&node.label);
        let shape = match node.shape {
            Shape::Rectangle => format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"120\" height=\"50\" rx=\"3\" fill=\"transparent\" stroke=\"currentColor\"/>"
            ),
            Shape::Rounded => format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"120\" height=\"50\" rx=\"14\" fill=\"transparent\" stroke=\"currentColor\"/>"
            ),
            Shape::Decision => format!(
                "<polygon points=\"{},{} {},{} {},{} {},{}\" fill=\"transparent\" stroke=\"currentColor\"/>",
                x + 60, y, x + 120, y + 25, x + 60, y + 50, x, y + 25
            ),
            Shape::Circle => format!(
                "<ellipse cx=\"{}\" cy=\"{}\" rx=\"45\" ry=\"25\" fill=\"transparent\" stroke=\"currentColor\"/>",
                x + 60, y + 25
            ),
            Shape::Stadium => format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"120\" height=\"50\" rx=\"25\" fill=\"transparent\" stroke=\"currentColor\"/>"
            ),
        };
        svg.push_str("<g class=\"md-diagram-node\">");
        svg.push_str(&shape);
        let _ = write!(
            svg,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" dominant-baseline=\"middle\">{label}</text>",
            x + 60,
            y + 25
        );
        svg.push_str("</g>");
    }

    svg.push_str("</svg>");
    Some(svg)
}

fn parse_flow_statement(line: &str, nodes: &mut Vec<Node>, edges: &mut Vec<Edge>) -> Option<()> {
    let operators = ["-.->", "-->", "==>", "---"];
    let (left_text, mut operator, mut rest) = take_operator(line, &operators)?;
    let mut left = parse_node(left_text.trim())?;
    upsert_node(nodes, &left);

    loop {
        rest = rest.trim_start();
        let mut label = None;
        if let Some(stripped) = rest.strip_prefix('|') {
            let end = stripped.find('|')?;
            label = Some(stripped[..end].trim().to_string());
            rest = stripped[end + 1..].trim_start();
        }

        let (right_text, next) = match take_operator(rest, &operators) {
            Some((right, next_operator, next_rest)) => {
                (right, Some((next_operator, next_rest)))
            }
            None => (rest, None),
        };
        let right = parse_node(right_text.trim())?;
        upsert_node(nodes, &right);
        edges.push(Edge {
            from: left.id,
            to: right.id.clone(),
            label,
            dotted: operator == "-.->",
            arrow: operator != "---",
        });
        let Some((next_operator, next_rest)) = next else {
            break;
        };
        left = right;
        operator = next_operator;
        rest = next_rest;
    }
    Some(())
}

fn take_operator<'a>(
    text: &'a str,
    operators: &[&'static str],
) -> Option<(&'a str, &'static str, &'a str)> {
    let mut found: Option<(usize, &'static str)> = None;
    for operator in operators {
        if let Some(index) = text.find(operator)
            && found.is_none_or(|(best, _)| index < best)
        {
            found = Some((index, operator));
        }
    }
    let (index, operator) = found?;
    Some((
        &text[..index],
        operator,
        &text[index + operator.len()..],
    ))
}

fn parse_node(text: &str) -> Option<Node> {
    let text = text.trim().trim_end_matches(';').trim();
    if text.is_empty() {
        return None;
    }
    let id_len = text
        .chars()
        .take_while(|character| character.is_ascii_alphanumeric() || *character == '_' || *character == '-')
        .map(char::len_utf8)
        .sum::<usize>();
    if id_len == 0 {
        return None;
    }
    let id = text[..id_len].to_string();
    let rest = text[id_len..].trim();
    let (label, shape) = if let Some(inner) = rest.strip_prefix("((").and_then(|r| r.strip_suffix("))")) {
        (inner, Shape::Circle)
    } else if let Some(inner) = rest.strip_prefix("([").and_then(|r| r.strip_suffix("])")) {
        (inner, Shape::Stadium)
    } else if let Some(inner) = rest.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        (inner, Shape::Rectangle)
    } else if let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        (inner, Shape::Rounded)
    } else if let Some(inner) = rest.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        (inner, Shape::Decision)
    } else {
        (id.as_str(), Shape::Rectangle)
    };
    let label = label
        .trim()
        .trim_matches(|character| character == '"' || character == '\'')
        .to_string();
    Some(Node { id, label, shape })
}

fn upsert_node(nodes: &mut Vec<Node>, candidate: &Node) {
    if let Some(existing) = nodes.iter_mut().find(|node| node.id == candidate.id) {
        if candidate.label != candidate.id {
            existing.label = candidate.label.clone();
            existing.shape = candidate.shape;
        }
    } else {
        nodes.push(candidate.clone());
    }
}

fn rank_nodes(nodes: &[Node], edges: &[Edge]) -> BTreeMap<String, usize> {
    let mut ranks: BTreeMap<String, usize> =
        nodes.iter().map(|node| (node.id.clone(), 0)).collect();
    for _ in 0..nodes.len() {
        let mut changed = false;
        for edge in edges {
            let from = ranks.get(&edge.from).copied().unwrap_or(0);
            let to = ranks.get(&edge.to).copied().unwrap_or(0);
            if to < from + 1 {
                ranks.insert(edge.to.clone(), from + 1);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    ranks
}

fn render_sequence(source: &str) -> Option<String> {
    let mut participants: Vec<(String, String)> = Vec::new();
    let mut messages: Vec<(String, String, String, bool)> = Vec::new();

    for raw in source.lines().skip(1) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("participant ") {
            let mut parts = rest.splitn(2, " as ");
            let id = parts.next()?.trim().to_string();
            let label = parts.next().unwrap_or(&id).trim().to_string();
            if !participants.iter().any(|(existing, _)| existing == &id) {
                participants.push((id, label));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("actor ") {
            let mut parts = rest.splitn(2, " as ");
            let id = parts.next()?.trim().to_string();
            let label = parts.next().unwrap_or(&id).trim().to_string();
            if !participants.iter().any(|(existing, _)| existing == &id) {
                participants.push((id, label));
            }
            continue;
        }
        let (operator, dashed) = if line.contains("-->>") {
            ("-->>", true)
        } else if line.contains("->>") {
            ("->>", false)
        } else if line.contains("-->") {
            ("-->", true)
        } else if line.contains("->") {
            ("->", false)
        } else {
            continue;
        };
        let (left, right) = line.split_once(operator)?;
        let (target, text) = right.split_once(':')?;
        let from = left.trim().to_string();
        let target = target.trim().to_string();
        for id in [&from, &target] {
            if !participants.iter().any(|(existing, _)| existing == id) {
                participants.push((id.clone(), id.clone()));
            }
        }
        messages.push((from, target, text.trim().to_string(), dashed));
    }
    if participants.is_empty() {
        return None;
    }

    let width = (participants.len() * 180 + 60).max(480);
    let height = 110 + messages.len() * 55 + 30;
    let id = DIAGRAM_ID.fetch_add(1, Ordering::Relaxed);
    let marker = format!("jotter-seq-arrow-{id}");
    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"md-diagram md-diagram-sequence\" viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"Sequence diagram\"><defs><marker id=\"{marker}\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\"><path d=\"M 0 0 L 10 5 L 0 10 z\" fill=\"currentColor\"/></marker></defs>"
    );
    let x_for = |id: &str| {
        participants
            .iter()
            .position(|(participant, _)| participant == id)
            .map(|index| 90 + index * 180)
            .unwrap_or(90)
    };

    for (index, (_, label)) in participants.iter().enumerate() {
        let x = 90 + index * 180;
        let _ = write!(
            svg,
            "<g class=\"md-diagram-participant\"><rect x=\"{}\" y=\"20\" width=\"120\" height=\"40\" rx=\"4\" fill=\"transparent\" stroke=\"currentColor\"/><text x=\"{}\" y=\"40\" text-anchor=\"middle\" dominant-baseline=\"middle\">{}</text><line x1=\"{}\" y1=\"60\" x2=\"{}\" y2=\"{}\" stroke=\"currentColor\" stroke-dasharray=\"4 4\"/></g>",
            x - 60,
            x,
            escape_xml(label),
            x,
            x,
            height - 20
        );
    }

    for (index, (from, to, text, dashed)) in messages.iter().enumerate() {
        let x1 = x_for(from);
        let x2 = x_for(to);
        let y = 90 + index * 55;
        let dash = if *dashed { " stroke-dasharray=\"5 4\"" } else { "" };
        let _ = write!(
            svg,
            "<line x1=\"{x1}\" y1=\"{y}\" x2=\"{x2}\" y2=\"{y}\" stroke=\"currentColor\"{dash} marker-end=\"url(#{marker})\"/><text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
            (x1 + x2) / 2,
            y - 8,
            escape_xml(text)
        );
    }
    svg.push_str("</svg>");
    Some(svg)
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}