use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceMode {
    /// Keep local URLs as references; block remote URLs unless allowed.
    Linked,
    /// Embed local images/fonts as data URIs; block remote URLs unless allowed.
    Standalone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportOptions {
    pub styled: bool,
    pub resource_mode: ResourceMode,
    pub allow_remote: bool,
    pub allow_yaml_export_settings: bool,
    pub base_dir: Option<PathBuf>,
    pub title: Option<String>,
    /// Add Typora 1 compatibility classes and stable heading anchors.
    pub compatibility_dom: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            styled: true,
            resource_mode: ResourceMode::Linked,
            allow_remote: false,
            allow_yaml_export_settings: false,
            base_dir: None,
            title: None,
            compatibility_dom: false,
        }
    }
}

/// Report of every export-time transformation and blocked resource.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportReport {
    pub transformations: Vec<String>,
    pub blocked_resources: Vec<String>,
    pub ignored_yaml_settings: Vec<String>,
}