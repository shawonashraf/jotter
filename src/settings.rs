//! Rust-owned application settings with atomic JSON persistence.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use jotter_md::Flavor;
use serde::{Deserialize, Serialize};

pub use jotter_theme_service::{Appearance, ThemeSelection};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub appearance: Appearance,
    pub theme: ThemeSelection,
    pub allow_remote: bool,
    pub allow_yaml_export_settings: bool,
    pub workspace_root: Option<String>,
    pub flavor: Flavor,
    pub auto_number_math: bool,
    pub show_status_bar: bool,
    pub themes_dir: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::Auto,
            theme: ThemeSelection {
                light: "jotter-light".to_string(),
                dark: "jotter-dark".to_string(),
                appearance: Appearance::Auto,
            },
            allow_remote: true,
            allow_yaml_export_settings: false,
            workspace_root: None,
            flavor: Flavor {
                inline_math: true,
                ..Flavor::default()
            },
            auto_number_math: true,
            show_status_bar: true,
            themes_dir: None,
        }
    }
}

pub struct SettingsFile;

impl SettingsFile {
    pub fn load(path: &Path) -> Result<Settings, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Settings::default());
            }
            Err(error) => return Err(error.to_string()),
        };
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())
    }

    pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let bytes = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
        let file_name = path
            .file_name()
            .ok_or_else(|| "settings path has no file name".to_string())?
            .to_string_lossy();
        let temp: PathBuf = path.with_file_name(format!(
            ".{file_name}.jotter-tmp-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| -> Result<(), String> {
            fs::write(&temp, &bytes).map_err(|error| error.to_string())?;
            fs::OpenOptions::new()
                .write(true)
                .open(&temp)
                .and_then(|file| file.sync_all())
                .map_err(|error| error.to_string())?;
            fs::rename(&temp, path).map_err(|error| error.to_string())?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}
