use std::fs;
use std::path::PathBuf;

use jotter_theme_service::{
    Appearance, CssRole, ResourceStatus, ThemeError, ThemeSelection, ThemeService,
};

fn write(path: &PathBuf, contents: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, contents).unwrap();
}

#[test]
fn discovers_themes_sorted_and_ignores_user_css() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    write(&dir.join("Night.css"), "night");
    write(&dir.join("GitHub.css"), "github");
    write(&dir.join("base.user.css"), "base user");
    write(&dir.join("GitHub.user.css"), "github user");
    write(&dir.join("notes.txt"), "ignore");

    let service = ThemeService::new(dir);
    let themes = service.discover().unwrap();
    let names: Vec<_> = themes.iter().map(|theme| theme.name.as_str()).collect();

    assert_eq!(names, ["GitHub", "Night"]);
    assert!(themes[0].has_user_css);
    assert!(!themes[1].has_user_css);
}

#[test]
fn loads_cascade_in_typora_order_with_original_bytes() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let theme_css = "#write { color: red; }\n";
    let base_user = "#write { font-size: 18px; }\n";
    let theme_user = "#write::selection { background: yellow; }\n";
    write(&dir.join("GitHub.css"), theme_css);
    write(&dir.join("base.user.css"), base_user);
    write(&dir.join("GitHub.user.css"), theme_user);

    let bundle = ThemeService::new(dir).load("GitHub").unwrap();
    let roles: Vec<_> = bundle.entries.iter().map(|entry| entry.role).collect();

    assert_eq!(
        roles,
        [
            CssRole::Basic,
            CssRole::Theme,
            CssRole::BaseUser,
            CssRole::ThemeUser
        ]
    );
    assert_eq!(bundle.entries[1].css, theme_css);
    assert_eq!(bundle.entries[2].css, base_user);
    assert_eq!(bundle.entries[3].css, theme_user);
    assert_eq!(bundle.entries[1].path, Some(dir.join("GitHub.css")));
    assert!(bundle.entries[0].css.contains("jotter basic styles"));
}

#[test]
fn missing_user_css_is_skipped() {
    let temp = tempfile::tempdir().unwrap();
    write(&temp.path().join("Night.css"), "night");

    let bundle = ThemeService::new(temp.path()).load("Night").unwrap();
    let roles: Vec<_> = bundle.entries.iter().map(|entry| entry.role).collect();

    assert_eq!(roles, [CssRole::Basic, CssRole::Theme]);
}

#[test]
fn relative_resources_are_resolved_without_rewriting_css() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let css = "@font-face { src: url('./fonts/local.woff2'); }\n\
               #write { background: url('../img/missing.png'); }\n\
               a { background: url('https://example.com/remote.png'); }\n";
    write(&dir.join("GitHub.css"), css);
    write(&dir.join("fonts/local.woff2"), "font");

    let bundle = ThemeService::new(dir).load("GitHub").unwrap();

    assert_eq!(bundle.entries[1].css, css, "CSS bytes must not be rewritten");
    assert!(bundle.resources.iter().any(|resource| {
        resource.url == "./fonts/local.woff2"
            && resource.status == ResourceStatus::Ok
            && resource.resolved == Some(dir.join("fonts/local.woff2"))
    }));
    assert!(bundle.resources.iter().any(|resource| {
        resource.url == "../img/missing.png" && resource.status == ResourceStatus::Missing
    }));
    assert!(bundle.resources.iter().any(|resource| {
        resource.url == "https://example.com/remote.png"
            && resource.status == ResourceStatus::RemoteBlocked
    }));
}

#[test]
fn remote_resources_are_blocked_by_default_and_logged() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    write(
        &dir.join("Barfi.css"),
        "@import url(https://fonts.googleapis.com/css?family=X);\n",
    );

    let bundle = ThemeService::new(dir).load("Barfi").unwrap();

    assert!(bundle.blocked.iter().any(|resource| {
        resource.url.contains("fonts.googleapis.com") && resource.status == ResourceStatus::RemoteBlocked
    }));
    assert_eq!(bundle.entries[1].css, "@import url(https://fonts.googleapis.com/css?family=X);\n");
}

#[test]
fn theme_name_traversal_is_rejected() {
    let temp = tempfile::tempdir().unwrap();
    write(&temp.path().join("GitHub.css"), "github");
    let service = ThemeService::new(temp.path());

    assert!(matches!(
        service.load("../GitHub"),
        Err(ThemeError::InvalidThemeName { .. })
    ));
    assert!(matches!(
        service.load("sub/GitHub"),
        Err(ThemeError::InvalidThemeName { .. })
    ));
}

#[test]
fn missing_theme_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    let error = ThemeService::new(temp.path()).load("Absent").unwrap_err();
    assert!(matches!(error, ThemeError::ThemeNotFound { .. }));
}

#[test]
fn light_dark_and_auto_selection_resolve_the_theme_name() {
    let selection = ThemeSelection {
        light: "GitHub".into(),
        dark: "Night".into(),
        appearance: Appearance::Light,
    };
    assert_eq!(selection.resolve(false), "GitHub");
    assert_eq!(selection.resolve(true), "GitHub");

    let selection = ThemeSelection {
        appearance: Appearance::Dark,
        ..selection
    };
    assert_eq!(selection.resolve(false), "Night");
    assert_eq!(selection.resolve(true), "Night");

    let selection = ThemeSelection {
        appearance: Appearance::Auto,
        ..selection
    };
    assert_eq!(selection.resolve(false), "GitHub");
    assert_eq!(selection.resolve(true), "Night");
}

#[test]
fn load_for_appearance_uses_the_resolved_theme() {
    let temp = tempfile::tempdir().unwrap();
    write(&temp.path().join("GitHub.css"), "light");
    write(&temp.path().join("Night.css"), "dark");
    let service = ThemeService::new(temp.path());
    let selection = ThemeSelection {
        light: "GitHub".into(),
        dark: "Night".into(),
        appearance: Appearance::Auto,
    };

    let bundle = service.load_for_appearance(&selection, true).unwrap();
    assert_eq!(bundle.name, "Night");
    assert_eq!(bundle.entries[1].css, "dark");
}