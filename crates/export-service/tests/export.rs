use std::fs;
use std::path::PathBuf;

use jotter_document_core::Document;
use jotter_export_service::{
    ExportOptions, ExportService, ResourceMode,
};
use jotter_theme_service::{ThemeBundle, ThemeService};

fn fixture(name: &str) -> Document {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    Document::from_bytes(&fs::read(path).unwrap()).unwrap()
}

fn theme(dir: &std::path::Path, css: &str) -> ThemeBundle {
    fs::write(dir.join("GitHub.css"), css).unwrap();
    ThemeService::new(dir).load("GitHub").unwrap()
}

#[test]
fn themed_html_contains_theme_css_and_clean_rendered_content() {
    let temp = tempfile::tempdir().unwrap();
    let theme = theme(temp.path(), "#write { color: rgb(1, 2, 3); }\n");
    let document = fixture("basic.md");

    let output = ExportService::export_html(
        &document,
        Some(&theme),
        &ExportOptions::default(),
    )
    .unwrap();

    assert!(output.html.contains("#write { color: rgb(1, 2, 3); }"));
    assert!(output.html.contains("<h1>jotter synthetic fixture</h1>"));
    assert!(output.html.contains("<strong>bold</strong>"));
    assert!(!output.html.contains("**bold**"));
    for forbidden in [
        "contenteditable",
        "ProseMirror",
        "jotter-editor",
        "data-jotter",
        "<textarea",
        "spellcheck=",
    ] {
        assert!(
            !output.html.contains(forbidden),
            "clean export must not contain {forbidden}"
        );
    }
}

#[test]
fn html_without_styles_ignores_theme_css() {
    let temp = tempfile::tempdir().unwrap();
    let theme = theme(temp.path(), "#write { color: red; }\n");
    let document = fixture("basic.md");
    let options = ExportOptions {
        styled: false,
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, Some(&theme), &options).unwrap();

    assert!(!output.html.contains("#write { color: red; }"));
    assert!(!output.html.contains("<style"));
    assert!(output.html.contains("<h1>jotter synthetic fixture</h1>"));
}

#[test]
fn export_does_not_mutate_the_markdown_source() {
    let document = fixture("structures.md");
    let before = document.to_bytes();

    ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert_eq!(document.to_bytes(), before);
}

#[test]
fn front_matter_is_not_rendered_as_document_content() {
    let document = Document::from_utf8("---\ntitle: Hidden metadata\n---\n\n# Visible\n");

    let output = ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert!(output.html.contains("<h1>Visible</h1>"));
    assert!(!output.html.contains("Hidden metadata"));
}

#[test]
fn standalone_export_embeds_local_images_and_fonts() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    fs::write(base.join("pixel.png"), [0x89, b'P', b'N', b'G']).unwrap();
    fs::create_dir_all(base.join("fonts")).unwrap();
    fs::write(base.join("fonts/local.woff2"), b"font-bytes").unwrap();
    let theme = theme(
        base,
        "@font-face { src: url('./fonts/local.woff2'); }\n",
    );
    let document = Document::from_utf8("# Image\n\n![pixel](pixel.png)\n");
    let options = ExportOptions {
        resource_mode: ResourceMode::Standalone,
        base_dir: Some(base.to_path_buf()),
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, Some(&theme), &options).unwrap();

    assert!(output.html.contains("data:image/png;base64,"));
    assert!(output.html.contains("data:font/woff2;base64,"));
    assert!(output
        .report
        .transformations
        .iter()
        .any(|entry| entry.contains("pixel.png")));
    assert!(output
        .report
        .transformations
        .iter()
        .any(|entry| entry.contains("local.woff2")));
}

#[test]
fn standalone_export_inlines_local_css_imports_without_rewriting_theme_files() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    fs::create_dir(base.join("night")).unwrap();
    fs::write(
        base.join("night/colors.css"),
        "#write { color: rgb(4, 5, 6); }\n",
    )
    .unwrap();
    let theme = theme(base, "@import \"night/colors.css\";\n#write { background: white; }\n");
    let original = fs::read_to_string(base.join("GitHub.css")).unwrap();
    let document = Document::from_utf8("# Themed\n");
    let options = ExportOptions {
        resource_mode: ResourceMode::Standalone,
        base_dir: Some(base.to_path_buf()),
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, Some(&theme), &options).unwrap();

    assert!(output.html.contains("rgb(4, 5, 6)"));
    assert!(
        !output.html.contains("@import"),
        "inlined stylesheet must not leave a dangling @import prefix: {}",
        output.html
    );
    assert!(output
        .report
        .transformations
        .iter()
        .any(|entry| entry.contains("colors.css")));
    assert_eq!(
        fs::read_to_string(base.join("GitHub.css")).unwrap(),
        original,
        "the theme file itself must never be rewritten"
    );
}

#[test]
fn standalone_export_rejects_css_import_path_traversal() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let themes_dir = root.join("themes/sub");
    fs::create_dir_all(&themes_dir).unwrap();
    fs::write(
        root.join("outside.css"),
        "#write { color: rgb(255, 0, 123); }\n",
    )
    .unwrap();
    let theme = theme(&themes_dir, "@import \"../../outside.css\";\n#write { color: black; }\n");
    let document = Document::from_utf8("# Traversal\n");
    let options = ExportOptions {
        resource_mode: ResourceMode::Standalone,
        base_dir: Some(themes_dir.clone()),
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, Some(&theme), &options).unwrap();

    assert!(
        !output.html.contains("rgb(255, 0, 123)"),
        "CSS outside base_dir must not be inlined: {}",
        output.html
    );
    assert!(
        !output.html.contains("../../outside.css"),
        "blocked traversal import must not leak into HTML: {}",
        output.html
    );
    assert!(
        output
            .report
            .blocked_resources
            .iter()
            .any(|entry| entry.contains("outside.css")),
        "expected blocked traversal resource in report: {:?}",
        output.report.blocked_resources
    );
}

#[test]
fn remote_image_is_blocked_without_base_dir() {
    let document = Document::from_utf8("![remote](https://example.com/tracker.png)\n");
    let options = ExportOptions::default();
    assert!(options.base_dir.is_none());

    let output = ExportService::export_html(&document, None, &options).unwrap();

    assert!(
        !output.html.contains("https://example.com/tracker.png"),
        "remote image must be blocked even when base_dir is None: {}",
        output.html
    );
    assert!(
        output
            .report
            .blocked_resources
            .iter()
            .any(|url| url.contains("example.com/tracker.png")),
        "expected blocked remote image in report: {:?}",
        output.report.blocked_resources
    );
}

#[test]
fn literal_javascript_scheme_is_preserved_in_prose_and_code() {
    let document = Document::from_utf8(
        "Reject URIs starting with javascript:alert(1) in links.\n\n```rust\nlet u = \"javascript:alert(1)\";\n```\n",
    );

    let output = ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert!(
        output.html.contains("starting with javascript:alert(1) in links"),
        "literal prose text must not be mutated: {}",
        output.html
    );
    assert!(
        output.html.contains("javascript:alert(1)"),
        "literal code block text must not be mutated: {}",
        output.html
    );
    assert!(!output.html.contains("blocked:"));
}

#[test]
fn remote_resources_are_blocked_by_default_in_standalone_export() {
    let temp = tempfile::tempdir().unwrap();
    let theme = theme(
        temp.path(),
        "@import url(https://fonts.googleapis.com/css?family=X);\n",
    );
    let document = Document::from_utf8("![remote](https://example.com/x.png)\n");
    let options = ExportOptions {
        resource_mode: ResourceMode::Standalone,
        base_dir: Some(temp.path().to_path_buf()),
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, Some(&theme), &options).unwrap();

    assert!(!output.html.contains("https://example.com/x.png"));
    assert!(!output.html.contains("fonts.googleapis.com"));
    assert!(output
        .report
        .blocked_resources
        .iter()
        .any(|url| url.contains("example.com/x.png")));
    assert!(output
        .report
        .blocked_resources
        .iter()
        .any(|url| url.contains("fonts.googleapis.com")));
}

#[test]
fn active_content_is_removed_and_recorded() {
    let document = Document::from_utf8(
        "<script>alert('x')</script>\n\n<div onclick=\"steal()\">safe</div>\n\n[click](javascript:alert(1))\n",
    );

    let output = ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert!(!output.html.to_ascii_lowercase().contains("<script"));
    assert!(!output.html.contains("onclick"));
    assert!(!output.html.contains("javascript:alert"));
    assert!(output.html.contains("<div>safe</div>"));
    assert!(output
        .report
        .transformations
        .iter()
        .any(|entry| entry.contains("script")));
}

#[test]
fn yaml_export_settings_are_ignored_by_default() {
    let document = Document::from_utf8(
        "---\ntitle: Test\nheader: Evil header\nfooter: Evil footer\ntypora-copy-images-to: ./assets\n---\n\n# Body\n",
    );

    let output = ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert!(!output.html.contains("Evil header"));
    assert!(!output.html.contains("Evil footer"));
    for key in ["header", "footer", "typora-copy-images-to"] {
        assert!(output
            .report
            .ignored_yaml_settings
            .iter()
            .any(|entry| entry == key));
    }
}

#[test]
fn yaml_export_settings_can_be_explicitly_enabled() {
    let document = Document::from_utf8(
        "---\nheader: Trusted header\nfooter: Trusted footer\n---\n\n# Body\n",
    );
    let options = ExportOptions {
        allow_yaml_export_settings: true,
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, None, &options).unwrap();

    assert!(output.html.contains("Trusted header"));
    assert!(output.html.contains("Trusted footer"));
    assert!(output.report.ignored_yaml_settings.is_empty());
}

#[test]
fn structures_render_through_the_dedicated_export_document() {
    let basic = fixture("basic.md");
    let structures = fixture("structures.md");
    let extended = Document::from_utf8(
        "Text with a footnote[^1].\n\n[^1]: Footnote body.\n\n$$\na^2 + b^2 = c^2\n$$\n",
    );

    let basic_output =
        ExportService::export_html(&basic, None, &ExportOptions::default()).unwrap();
    let structures_output =
        ExportService::export_html(&structures, None, &ExportOptions::default()).unwrap();
    let extended_output =
        ExportService::export_html(&extended, None, &ExportOptions::default()).unwrap();

    assert!(basic_output.html.contains("<table>"));
    assert!(structures_output.html.contains("type=\"checkbox\""));
    assert!(extended_output.html.contains("footnote"));
    assert!(extended_output.html.contains("math"));
}

#[test]
fn yaml_export_settings_disabled_by_default_and_honored_when_opted_in() {
    let document = Document::from_utf8(
        "---\ntitle: Spec\nexport:\n  header: Nested header\n  footer: Nested footer\n---\n\n# Body\n",
    );

    let default_output =
        ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();
    assert!(!default_output.html.contains("Nested header"));
    assert!(!default_output.html.contains("Nested footer"));
    assert!(
        default_output
            .report
            .ignored_yaml_settings
            .iter()
            .any(|key| key.starts_with("export"))
    );

    let opted_in = ExportOptions {
        allow_yaml_export_settings: true,
        ..ExportOptions::default()
    };
    let opted_in_output = ExportService::export_html(&document, None, &opted_in).unwrap();
    assert!(opted_in_output.html.contains("<header>Nested header</header>"));
    assert!(opted_in_output.html.contains("<footer>Nested footer</footer>"));
    assert!(opted_in_output.report.ignored_yaml_settings.is_empty());
}

#[test]
fn standalone_export_blocks_local_exfiltration_and_obfuscated_remote_urls() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let docs = root.join("nested/docs");
    fs::create_dir_all(docs.join(".ssh")).unwrap();

    let outside_secret = root.join("secret.png");
    let secret_bytes = b"TOP-SECRET-PNG-BYTES";
    fs::write(&outside_secret, secret_bytes).unwrap();
    let ssh_key = docs.join(".ssh/id_rsa");
    fs::write(&ssh_key, b"PRIVATE-SSH-KEY-BYTES").unwrap();

    let abs_secret = outside_secret.display().to_string();
    let win_literal = r"C:\Users\victim\secret.png";
    let markdown = format!(
        "![rel](../../secret.png)\n\n\
         ![abs]({abs_secret})\n\n\
         ![win]({win_literal})\n\n\
         <img src=\"{abs_secret}\" alt=\"raw-abs\">\n\n\
         ![ssh](.ssh/id_rsa)\n\n\
         <img src=\" &#104;ttps://example.com/a.png\" alt=\"obfuscated\">\n"
    );
    let document = Document::from_utf8(&markdown);
    let options = ExportOptions {
        resource_mode: ResourceMode::Standalone,
        base_dir: Some(docs),
        ..ExportOptions::default()
    };

    let output = ExportService::export_html(&document, None, &options).unwrap();

    assert!(
        !output.html.contains("data:image/png;base64,"),
        "blocked local images must never be embedded: {}",
        output.html
    );
    assert!(
        !output.html.contains("data:application/octet-stream;base64,"),
        "sensitive local files must never be embedded: {}",
        output.html
    );
    assert!(
        !output.html.contains("example.com/a.png"),
        "entity-obfuscated remote URL must be stripped: {}",
        output.html
    );
    assert!(!output.html.contains("../../secret.png"));
    assert!(!output.html.contains(".ssh/id_rsa"));
    assert!(!output.html.contains("secret.png"));

    for expected in [
        "../../secret.png",
        abs_secret.as_str(),
        "C:%5CUsers%5Cvictim%5Csecret.png",
        ".ssh/id_rsa",
        "example.com/a.png",
    ] {
        assert!(
            output
                .report
                .blocked_resources
                .iter()
                .any(|entry| entry.contains(expected)),
            "expected {expected:?} in blocked_resources: {:?}",
            output.report.blocked_resources
        );
    }
}

#[test]
fn sanitize_handles_closing_tags_with_ascii_whitespace() {
    let document = Document::from_utf8(
        "<script>alert(1)</script >\n\n<p>kept-after-script</p>\n\n\
         <iframe src=\"https://evil.example\"></iframe\t\n>\n\n<p>kept-after-iframe</p>\n",
    );

    let output = ExportService::export_html(&document, None, &ExportOptions::default()).unwrap();

    assert!(!output.html.to_ascii_lowercase().contains("<script"));
    assert!(!output.html.to_ascii_lowercase().contains("<iframe"));
    assert!(
        output.html.contains("<p>kept-after-script</p>"),
        "content after </script > must be preserved: {}",
        output.html
    );
    assert!(
        output.html.contains("<p>kept-after-iframe</p>"),
        "content after </iframe\\t\\n> must be preserved: {}",
        output.html
    );
}