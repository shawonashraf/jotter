// Adapted in part from Marpora (`crates/md/tests/roundtrip.rs`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

use jotter_md::pm::Node;
use jotter_md::{Flavor, Parsed, block_spans, options, parse as parse_md, serialize_block, serialize_doc};
use proptest::prelude::*;

fn parse(src: &str) -> Parsed {
    parse_md(src, &Flavor::all())
}

fn assert_spans(src: &str) {
    for flavor in [Flavor::all(), Flavor::default()] {
        let parsed = parse_md(src, &flavor);
        assert_eq!(parsed.doc.content.len(), parsed.blocks.len(), "{src:?}");
        assert_eq!(block_spans(src, &flavor), parsed.blocks, "{src:?}");

        let mut cursor = 0;
        for span in &parsed.blocks {
            assert!(
                span.start >= cursor && span.start <= span.end && span.end <= src.len(),
                "invalid or non-monotonic span {span:?} (cursor={cursor}, len={}) in {src:?}",
                src.len()
            );
            assert!(
                src[cursor..span.start].trim().is_empty(),
                "non-whitespace gap {:?} in {src:?}",
                &src[cursor..span.start]
            );
            cursor = span.end;
        }
        assert!(
            src[cursor..].trim().is_empty(),
            "non-whitespace tail {:?} in {src:?}",
            &src[cursor..]
        );
    }
}

/// Drop attrs that only steer serialization style (autolink vs `<url>` vs `[text](url)`).
fn normalize(mut node: Node) -> Node {
    for mark in &mut node.marks {
        mark.attrs.remove("kind");
        mark.attrs.remove("ref");
        mark.attrs.remove("markup");
    }
    node.content = node.content.into_iter().map(normalize).collect();
    node
}

/// Drop delimiter-run marks and merge adjacent text nodes for fuzzing, where
/// CommonMark flanking rules make some raw punctuation placements unrepresentable.
fn strip_delimiter_marks(mut node: Node) -> Node {
    const DELIMITER_MARKS: [&str; 6] = ["em", "strong", "strike", "highlight", "sup", "sub"];
    node.marks
        .retain(|m| !DELIMITER_MARKS.contains(&m.kind.as_str()));
    let mut content: Vec<Node> = Vec::new();
    for child in node.content.into_iter().map(strip_delimiter_marks) {
        if let Some(last) = content.last_mut()
            && last.kind == "text"
            && child.kind == "text"
            && last.marks == child.marks
        {
            last.text
                .get_or_insert_default()
                .push_str(child.text.as_deref().unwrap_or(""));
            continue;
        }
        content.push(child);
    }
    node.content = content;
    node
}

fn text_round_trip(src: &str, flavor: &Flavor) -> Result<(), String> {
    let first = parse_md(src, flavor).doc;
    let md = serialize_doc(&first);
    let second = parse_md(&md, flavor).doc;
    let (a, b) = (
        strip_delimiter_marks(normalize(first)),
        strip_delimiter_marks(normalize(second)),
    );
    if a == b {
        return Ok(());
    }
    Err(format!(
        "\n--- source ---\n{src:?}\n--- serialized ---\n{md:?}\n--- before ---\n{}\n--- after ---\n{}",
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap(),
    ))
}

fn round_trip(src: &str) -> Result<(), String> {
    let first = parse(src).doc;
    let md = serialize_doc(&first);
    let (first, second) = (normalize(first), normalize(parse(&md).doc));
    if first == second {
        return Ok(());
    }
    Err(format!(
        "\n--- source ---\n{src:?}\n--- serialized ---\n{md:?}\n--- before ---\n{}\n--- after ---\n{}",
        serde_json::to_string(&first).unwrap(),
        serde_json::to_string(&second).unwrap(),
    ))
}

fn assert_round_trip(src: &str) {
    if let Err(e) = round_trip(src) {
        panic!("{e}");
    }
}

fn inline_parts(src: &str) -> Vec<(String, String)> {
    let doc = parse(src).doc;
    doc.content[0]
        .content
        .iter()
        .map(|n| {
            let body = n
                .text
                .clone()
                .or_else(|| n.attrs.get("tex").and_then(|v| v.as_str()).map(str::to_owned))
                .unwrap_or_default();
            (n.kind.clone(), body)
        })
        .collect()
}

#[test]
fn blocks_partition_all_non_whitespace_bytes() {
    let src = "\
---
title: Jotter Spec
---

# Heading

Paragraph with *em*, **strong**, ~~strike~~, ==highlight==, H~2~O, and x^2^.

[TOC]

> [!NOTE]
> Useful alert note.

- [x] Done task
- [ ] Pending task

| Left | Center | Right |
| :--- | :---: | ---: |
| a | b | c |

```rust
fn main() {}
```

$$
\\int_0^1 x^2\\,dx
$$

See footnote[^1] and [reference][r].

[^1]: Footnote body.

[r]: https://example.com \"Example\"
";
    assert_spans(src);
    assert_round_trip(src);

    let parsed = parse(src);
    assert_eq!(parsed.doc.content.len(), parsed.blocks.len());
    for i in 0..parsed.blocks.len().saturating_sub(1) {
        assert!(src[parsed.blocks[i].end..parsed.blocks[i + 1].start].trim().is_empty());
    }
}

#[test]
fn math_blocks_and_inline_math_roundtrip() {
    let block_single = r#"$$\int_0^1 x^2\,dx$$"#;
    let block_multi = "$$\n\\int_0^1 x^2\\,dx\n$$";
    let inline_src = "Energy is $E = mc^2$.";

    for flavor in [Flavor::all(), Flavor::default()] {
        let p_single = parse_md(block_single, &flavor);
        assert_eq!(p_single.doc.content[0].kind, "math_block");
        assert_eq!(
            p_single.doc.content[0].content[0].text.as_deref(),
            Some(r#"\int_0^1 x^2\,dx"#)
        );
        assert_eq!(serialize_block(&p_single.doc.content[0]), block_multi);

        let p_multi = parse_md(block_multi, &flavor);
        assert_eq!(p_multi.doc.content[0].kind, "math_block");
        assert_eq!(serialize_block(&p_multi.doc.content[0]), block_multi);
    }

    let p_inline_on = parse_md(inline_src, &Flavor::all());
    assert_eq!(p_inline_on.doc.content[0].kind, "paragraph");
    assert_eq!(
        p_inline_on.doc.content[0].content[1].kind,
        "math_inline"
    );
    assert_eq!(
        p_inline_on.doc.content[0].content[1]
            .attrs
            .get("tex")
            .and_then(|v| v.as_str()),
        Some("E = mc^2")
    );
    assert_eq!(serialize_block(&p_inline_on.doc.content[0]), inline_src);

    let off = Flavor {
        inline_math: false,
        ..Flavor::all()
    };
    let p_inline_off = parse_md(inline_src, &off);
    assert_eq!(p_inline_off.doc.content[0].content.len(), 1);
    assert_eq!(
        p_inline_off.doc.content[0].content[0].kind,
        "text"
    );
    assert_eq!(
        p_inline_off.doc.content[0].content[0].text.as_deref(),
        Some(inline_src)
    );
    assert!(p_inline_off.doc.content[0].content[0].marks.is_empty());

    // Confirm options() reflects flavor toggles cleanly.
    let opts = options(&Flavor::default());
    assert!(!opts.extension.highlight);
    assert!(!opts.extension.subscript);
    assert!(!opts.extension.superscript);
    assert!(opts.extension.math_dollars);
}

#[test]
fn gfm_table_tasklist_frontmatter_footnote_roundtrip() {
    let table = "| Left | Center | Right |\n| :--- | :---: | ---: |\n| 1 | 2 | 3 |";
    let t_doc = parse(table).doc;
    assert_eq!(t_doc.content[0].kind, "table");
    let head = &t_doc.content[0].content[0];
    assert_eq!(head.kind, "table_head");
    let header_cells = &head.content[0].content;
    assert_eq!(header_cells[0].attrs.get("align").and_then(|v| v.as_str()), Some("left"));
    assert_eq!(header_cells[1].attrs.get("align").and_then(|v| v.as_str()), Some("center"));
    assert_eq!(header_cells[2].attrs.get("align").and_then(|v| v.as_str()), Some("right"));
    assert_round_trip(table);

    let tasks = "- [x] done\n- [ ] todo";
    let tl_doc = parse(tasks).doc;
    assert_eq!(tl_doc.content[0].kind, "bullet_list");
    assert_eq!(tl_doc.content[0].content[0].attrs.get("checked").and_then(|v| v.as_bool()), Some(true));
    assert_eq!(tl_doc.content[0].content[1].attrs.get("checked").and_then(|v| v.as_bool()), Some(false));
    assert_eq!(serialize_block(&tl_doc.content[0]), tasks);

    let fm = "---\ntitle: Test\ntags: [a, b]\n---";
    let fm_doc = parse(fm).doc;
    assert_eq!(fm_doc.content[0].kind, "front_matter");
    assert_eq!(serialize_block(&fm_doc.content[0]), fm);

    let fn_src = "See note[^1].\n\n[^1]: Footnote text.";
    let fn_doc = parse(fn_src).doc;
    assert_eq!(fn_doc.content[0].content[1].kind, "footnote_ref");
    assert_eq!(fn_doc.content[1].kind, "footnote_def");
    assert_eq!(fn_doc.content[1].attrs.get("label").and_then(|v| v.as_str()), Some("1"));
    assert_round_trip(fn_src);

    let alert = "> [!NOTE]\n> Useful\n";
    let alert_doc = parse(alert).doc;
    assert_eq!(alert_doc.content[0].kind, "blockquote");
    assert_eq!(serialize_doc(&alert_doc), alert);
    assert_eq!(
        serialize_doc(&parse("> \\[!NOTE] text\n").doc),
        "> \\[!NOTE] text\n"
    );

    let toc = "[TOC]";
    let toc_doc = parse(toc).doc;
    assert_eq!(toc_doc.content[0].kind, "toc");
    assert_eq!(serialize_block(&toc_doc.content[0]), toc);
}

#[test]
fn malformed_and_edge_markdown_preserves_bytes() {
    let unclosed_fence = "```rust\nfn main()";
    assert_spans(unclosed_fence);
    let fence_doc = parse(unclosed_fence).doc;
    assert_eq!(fence_doc.content[0].kind, "code_block");
    assert_eq!(
        fence_doc.content[0].content[0].text.as_deref(),
        Some("fn main()")
    );

    let deep_quote = "> > > > deep";
    assert_spans(deep_quote);
    let q_doc = parse(deep_quote).doc;
    assert_eq!(q_doc.content[0].kind, "blockquote");
    assert_round_trip(deep_quote);

    let ref_def_only = "[ref]: https://example.com \"title\"";
    assert_spans(ref_def_only);
    let r_doc = parse(ref_def_only).doc;
    assert_eq!(r_doc.content[0].kind, "raw_block");
    assert_eq!(
        r_doc.content[0].content[0].text.as_deref(),
        Some(ref_def_only)
    );
    assert_eq!(serialize_block(&r_doc.content[0]), ref_def_only);

    let ref_with_link = "[click][ref]\n\n[ref]: https://example.com \"title\"";
    assert_spans(ref_with_link);
    let rl_doc = parse(ref_with_link).doc;
    assert_eq!(rl_doc.content.len(), 2);
    assert_eq!(rl_doc.content[1].kind, "raw_block");
    assert_eq!(
        rl_doc.content[1].content[0].text.as_deref(),
        Some("[ref]: https://example.com \"title\"")
    );
    assert_round_trip(ref_with_link);

    let trailing_ws = "# Heading   \n\nParagraph with trailing   \n   \n\t\n";
    assert_spans(trailing_ws);
    assert_round_trip(trailing_ws);
}

#[test]
fn every_block_reserializes_to_itself_when_canonical() {
    let src = "# Title\n\nSome *text* and **more**.\n\n- a\n- b\n\n```js\nx\n```\n";
    let parsed = parse(src);
    for (node, span) in parsed.doc.content.iter().zip(&parsed.blocks) {
        assert_eq!(serialize_block(node), &src[span.clone()]);
    }
}

#[test]
fn empty_and_blank_documents_have_one_paragraph() {
    for src in ["", "\n", "   \n\n"] {
        let parsed = parse(src);
        assert_eq!(parsed.doc.content.len(), 1);
        assert_eq!(parsed.doc.content[0].kind, "paragraph");
        assert_spans(src);
    }
}

#[test]
fn crlf_spans_exclude_carriage_returns() {
    let src = "# A\r\n\r\npara\r\n";
    let parsed = parse(src);
    assert_eq!(&src[parsed.blocks[0].clone()], "# A");
    assert_eq!(&src[parsed.blocks[1].clone()], "para");
}

#[test]
fn bare_cr_separates_multi_block_spans() {
    let src = "First\r\rSecond\r";
    assert_spans(src);
    let parsed = parse(src);
    assert_eq!(parsed.blocks.len(), 2, "{:?}", parsed.blocks);
    assert_eq!(&src[parsed.blocks[0].clone()], "First");
    assert_eq!(&src[parsed.blocks[1].clone()], "Second");
}

#[test]
fn edge_cases_round_trip() {
    for src in [
        "**foo**bar",
        "__foo__bar",
        "a *b* c",
        "* not a list item when escaped",
        "1986\\. A great year",
        "\\# not a heading",
        "x <span>html</span> y",
        "price: $5 or $10",
        "a\\\nb",
        "[a](<url with space>)",
        "![alt](a(b).png)",
        "- [ ] \n- [x] done",
        "text ~~gone~~ and H~2~O",
        "`` a`b ``",
        "> quote\nlazy",
        "Term\n===",
        "| a | b |\n|---|---|\n| 1 | 2 |",
        "<https://a.b> and https://c.d",
        "a  \nb",
        "[x][y]\n\n[y]: /url",
        "trailing #",
        "&amp; and &copy and AT&T",
        "see http://a.co, and *https://b.co* or **<https://c.co>**.",
        "mail me@example.com or <me@example.com>",
        "[http://a.co](http://a.co)",
    ] {
        assert_spans(src);
        assert_round_trip(src);
    }
}

#[test]
fn inline_math_ends_outside_tex_groups() {
    let parts = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        list.iter()
            .map(|(k, t)| (k.to_string(), t.to_string()))
            .collect()
    };
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "$\\text{if $x>0$}$ end",
            &[("math_inline", "\\text{if $x>0$}"), ("text", " end")],
        ),
        ("$a{b$c}d$", &[("math_inline", "a{b$c}d")]),
        ("$\\text{a$b$c}$", &[("math_inline", "\\text{a$b$c}")]),
        ("cost $5 and $6", &[("text", "cost $5 and $6")]),
        (
            "$a}$ and $b$",
            &[
                ("math_inline", "a}"),
                ("text", " and "),
                ("math_inline", "b"),
            ],
        ),
    ];
    for (src, want) in cases {
        assert_eq!(inline_parts(src), parts(want), "{src}");
        assert_round_trip(src);
    }
    assert_eq!(inline_parts("\\$\\text{a $b$}$")[0].0, "text");
    let doc = parse_md("$a{b$c}d$", &Flavor::default()).doc;
    assert_eq!(doc.content[0].content[0].text.as_deref(), Some("$a{b$c}d$"));
}

#[test]
fn typora_defaults_leave_optional_syntax_as_text() {
    let src = "a $x$ b ==hi== H~2~O x^2^";
    let doc = parse_md(src, &Flavor::default()).doc;
    let para = &doc.content[0];
    assert_eq!(para.content.len(), 1, "{para:?}");
    assert_eq!(para.content[0].text.as_deref(), Some(src));
    assert!(para.content[0].marks.is_empty());
}

#[test]
fn flavor_json_defaults_missing_fields() {
    let f: Flavor = serde_json::from_str(r#"{"inlineMath":true}"#).unwrap();
    assert_eq!(
        f,
        Flavor {
            inline_math: true,
            ..Flavor::default()
        }
    );
}

#[test]
fn whitespace_stays_inside_links() {
    let doc = parse("&[ ](u) and [ x ](u) or *x* ").doc;
    assert_eq!(serialize_doc(&doc), "&[ ](u) and [ x ](u) or *x*\n");
}

#[test]
fn closing_and_opening_runs_stay_apart() {
    let src = "\\**word*==**$**==";
    assert_round_trip(src);
    let md = serialize_doc(&parse(src).doc);
    assert!(!md.contains("***"), "{md}");
}

#[test]
fn alert_markers_are_not_escaped() {
    for src in [
        "> [!NOTE]\n> Useful\n",
        "> [!warning]  \n> Careful\n",
        "> [!TIP]\n",
    ] {
        assert_eq!(serialize_doc(&parse(src).doc), src);
    }
    assert_eq!(
        serialize_doc(&parse("> \\[!NOTE] text\n").doc),
        "> \\[!NOTE] text\n"
    );
}

fn md_soup() -> impl Strategy<Value = String> {
    let token = prop_oneof![
        Just("*"),
        Just("**"),
        Just("_"),
        Just("__"),
        Just("`"),
        Just("~"),
        Just("~~"),
        Just("^"),
        Just("=="),
        Just("$"),
        Just("["),
        Just("]"),
        Just("("),
        Just(")"),
        Just("!"),
        Just("<"),
        Just(">"),
        Just("#"),
        Just("-"),
        Just("+"),
        Just("1."),
        Just("\\"),
        Just("&"),
        Just("|"),
        Just(" "),
        Just("\n"),
        Just("\n\n"),
        Just("word"),
        Just("x"),
        Just("42"),
        Just(":"),
        Just("."),
        Just("é"),
        Just("日本語"),
    ];
    proptest::collection::vec(token, 0..24).prop_map(|t| t.concat())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    #[test]
    fn proptest_arbitrary_markdown_never_panics_or_drops_bytes(src in md_soup()) {
        assert_spans(&src);
    }

    #[test]
    fn soup_round_trips(src in md_soup()) {
        text_round_trip(&src, &Flavor::all()).map_err(TestCaseError::fail)?;
    }

    #[test]
    fn soup_round_trips_with_typora_defaults(src in md_soup()) {
        text_round_trip(&src, &Flavor::default()).map_err(TestCaseError::fail)?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    #[test]
    fn proptest_arbitrary_utf8_never_panics_or_drops_bytes(src in ".*") {
        assert_spans(&src);
    }
}
