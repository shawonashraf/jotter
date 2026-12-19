use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::css;
use crate::error::ThemeError;

/// Original, non-proprietary basic styles. This is jotter's own minimal layer,
/// not Typora's basic CSS.
pub(crate) const BASIC_CSS: &str = "/* jotter basic styles */\n\
html, body { margin: 0; padding: 0; }\n\
#write { max-width: 860px; margin: 0 auto; padding: 30px; }\n\
img { max-width: 100%; }\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance {
    Light,
    Dark,
    Auto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeSelection {
    pub light: String,
    pub dark: String,
    pub appearance: Appearance,
}

impl ThemeSelection {
    pub fn resolve(&self, system_dark: bool) -> &str {
        match self.appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
            Appearance::Auto => {
                if system_dark {
                    &self.dark
                } else {
                    &self.light
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CssRole {
    Basic,
    Theme,
    BaseUser,
    ThemeUser,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CssEntry {
    pub role: CssRole,
    pub path: Option<PathBuf>,
    pub css: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResourceStatus {
    Ok,
    Missing,
    RemoteBlocked,
    Data,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceReport {
    pub url: String,
    pub resolved: Option<PathBuf>,
    pub status: ResourceStatus,
}

pub type BlockedResource = ResourceReport;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeBundle {
    pub name: String,
    pub entries: Vec<CssEntry>,
    pub resources: Vec<ResourceReport>,
    pub blocked: Vec<BlockedResource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeInfo {
    pub name: String,
    pub path: PathBuf,
    pub has_user_css: bool,
}

/// Discovers and loads user-installed Typora 1 CSS themes.
#[derive(Debug, Clone)]
pub struct ThemeService {
    themes_dir: PathBuf,
}

impl ThemeService {
    pub fn new(themes_dir: impl Into<PathBuf>) -> Self {
        Self {
            themes_dir: themes_dir.into(),
        }
    }

    pub fn themes_dir(&self) -> &Path {
        &self.themes_dir
    }

    pub fn discover(&self) -> Result<Vec<ThemeInfo>, ThemeError> {
        let entries = fs::read_dir(&self.themes_dir).map_err(|source| {
            if source.kind() == io::ErrorKind::NotFound {
                ThemeError::ThemesDirNotFound {
                    path: self.themes_dir.clone(),
                }
            } else {
                ThemeError::Io {
                    path: self.themes_dir.clone(),
                    source,
                }
            }
        })?;

        let mut themes = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| ThemeError::Io {
                path: self.themes_dir.clone(),
                source,
            })?;
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.to_ascii_lowercase().ends_with(".css") {
                continue;
            }
            if file_name.eq_ignore_ascii_case("base.user.css")
                || file_name.to_ascii_lowercase().ends_with(".user.css")
            {
                continue;
            }
            let name = file_name[..file_name.len() - 4].to_string();
            if name.is_empty() {
                continue;
            }
            let has_user_css = self
                .themes_dir
                .join(format!("{name}.user.css"))
                .is_file();
            themes.push(ThemeInfo {
                name,
                path,
                has_user_css,
            });
        }

        themes.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.name.cmp(&right.name))
        });
        Ok(themes)
    }

    pub fn load(&self, name: &str) -> Result<ThemeBundle, ThemeError> {
        validate_name(name)?;
        let theme_path = self.themes_dir.join(format!("{name}.css"));
        if !theme_path.is_file() {
            return Err(ThemeError::ThemeNotFound {
                name: name.to_string(),
            });
        }

        let mut entries = vec![
            CssEntry {
                role: CssRole::Basic,
                path: None,
                css: BASIC_CSS.to_string(),
            },
            CssEntry {
                role: CssRole::Theme,
                path: Some(theme_path.clone()),
                css: read_css(&theme_path)?,
            },
        ];

        let base_user = self.themes_dir.join("base.user.css");
        if base_user.is_file() {
            entries.push(CssEntry {
                role: CssRole::BaseUser,
                path: Some(base_user.clone()),
                css: read_css(&base_user)?,
            });
        }

        let theme_user = self.themes_dir.join(format!("{name}.user.css"));
        if theme_user.is_file() {
            entries.push(CssEntry {
                role: CssRole::ThemeUser,
                path: Some(theme_user.clone()),
                css: read_css(&theme_user)?,
            });
        }

        let mut resources = Vec::new();
        for entry in &entries {
            let Some(path) = &entry.path else {
                continue;
            };
            let base_dir = path.parent().unwrap_or(&self.themes_dir);
            for url in css::extract_urls(&entry.css) {
                resources.push(css::classify(&url, base_dir));
            }
        }
        let blocked = resources
            .iter()
            .filter(|resource| resource.status == ResourceStatus::RemoteBlocked)
            .cloned()
            .collect();

        Ok(ThemeBundle {
            name: name.to_string(),
            entries,
            resources,
            blocked,
        })
    }

    pub fn load_for_appearance(
        &self,
        selection: &ThemeSelection,
        system_dark: bool,
    ) -> Result<ThemeBundle, ThemeError> {
        self.load(selection.resolve(system_dark))
    }
}

fn validate_name(name: &str) -> Result<(), ThemeError> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.to_ascii_lowercase().ends_with(".user")
    {
        return Err(ThemeError::InvalidThemeName {
            name: name.to_string(),
        });
    }
    Ok(())
}

fn read_css(path: &Path) -> Result<String, ThemeError> {
    let bytes = fs::read(path).map_err(|source| ThemeError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    String::from_utf8(bytes).map_err(|_| ThemeError::InvalidCssUtf8 {
        path: path.to_path_buf(),
    })
}