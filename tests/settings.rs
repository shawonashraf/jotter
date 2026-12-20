use jotter::settings::{Appearance, Settings, SettingsFile, ThemeSelection};

#[test]
fn defaults_block_remote_and_yaml_export_settings() {
    let settings = Settings::default();

    assert!(!settings.allow_remote);
    assert!(!settings.allow_yaml_export_settings);
    assert_eq!(settings.appearance, Appearance::Auto);
    assert_eq!(settings.theme.light, "github");
    assert_eq!(settings.theme.dark, "night");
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
        allow_remote: true,
        allow_yaml_export_settings: true,
        workspace_root: Some(temp.path().join("notes").display().to_string()),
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