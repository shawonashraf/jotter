use jotter::settings::{Appearance, Settings, SettingsFile, ThemeSelection};
use jotter_md::Flavor;

#[test]
fn defaults_allow_remote_and_block_yaml_export_settings() {
    let settings = Settings::default();

    assert!(settings.allow_remote);
    assert!(!settings.allow_yaml_export_settings);
    assert_eq!(settings.appearance, Appearance::Auto);
    assert_eq!(settings.theme.light, "jotter-light");
    assert_eq!(settings.theme.dark, "jotter-dark");
    assert_eq!(
        settings.flavor,
        Flavor {
            inline_math: true,
            ..Flavor::default()
        }
    );
    assert!(settings.auto_number_math);
    assert!(settings.show_status_bar);
    assert_eq!(settings.themes_dir, None);
    assert_eq!(settings.workspace_root, None);
}

#[test]
fn settings_round_trip_through_an_atomic_json_file() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("settings.json");
    let settings = Settings {
        appearance: Appearance::Dark,
        theme: ThemeSelection {
            light: "GitHub".to_string(),
            dark: "Night".to_string(),
            appearance: Appearance::Dark,
        },
        allow_remote: false,
        allow_yaml_export_settings: true,
        workspace_root: Some(temp.path().join("notes").display().to_string()),
        flavor: Flavor::all(),
        auto_number_math: false,
        show_status_bar: false,
        themes_dir: Some(temp.path().join("themes").display().to_string()),
    };

    SettingsFile::save(&path, &settings).unwrap();
    let loaded = SettingsFile::load(&path).unwrap();

    assert_eq!(loaded, settings);
    let leftovers: Vec<_> = std::fs::read_dir(temp.path())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().contains("tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn missing_settings_use_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("missing.json");

    assert_eq!(SettingsFile::load(&path).unwrap(), Settings::default());
}

#[test]
fn partial_legacy_settings_json_fills_new_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.json");
    std::fs::write(
        &path,
        r#"{"appearance":"Light","allowRemote":false,"allowYamlExportSettings":false}"#,
    )
    .unwrap();

    let loaded = SettingsFile::load(&path).unwrap();
    assert_eq!(loaded.appearance, Appearance::Light);
    assert!(!loaded.allow_remote);
    assert!(!loaded.allow_yaml_export_settings);
    assert_eq!(loaded.theme.light, "jotter-light");
    assert_eq!(loaded.theme.dark, "jotter-dark");
    assert!(loaded.auto_number_math);
    assert!(loaded.show_status_bar);
    assert_eq!(
        loaded.flavor,
        Flavor {
            inline_math: true,
            ..Flavor::default()
        }
    );
    assert_eq!(loaded.themes_dir, None);
}
