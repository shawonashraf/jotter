//! Optional Pandoc-backed later formats. This module is compiled always so
//! callers can report availability, but actual conversion requires the
//! `pandoc` Cargo feature and an external executable.

#[cfg(feature = "pandoc")]
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
#[cfg(feature = "pandoc")]
use std::process::Stdio;

use jotter_document_core::Document;
use serde::{Deserialize, Serialize};

use crate::error::ExportError;
use crate::options::ExportReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PandocFormat {
    Docx,
    Rtf,
    Latex,
}

impl PandocFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Rtf => "rtf",
            Self::Latex => "tex",
        }
    }

    #[cfg(feature = "pandoc")]
    fn target(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Rtf => "rtf",
            Self::Latex => "latex",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PandocOptions {
    pub executable: Option<PathBuf>,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PandocOutput {
    pub bytes: Vec<u8>,
    pub report: ExportReport,
    pub executable: PathBuf,
}

pub fn pandoc_executable() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("JOTTER_PANDOC_PATH") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let locator = if cfg!(windows) { "where" } else { "which" };
    let output = Command::new(locator).arg("pandoc").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    stdout
        .lines()
        .next()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_file())
}

pub fn pandoc_version() -> Option<String> {
    let executable = pandoc_executable()?;
    let output = Command::new(executable)
        .arg("--version")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()?
        .lines()
        .next()
        .map(str::to_string)
}

pub fn export_pandoc(
    document: &Document,
    format: PandocFormat,
    options: &PandocOptions,
) -> Result<PandocOutput, ExportError> {
    if !cfg!(feature = "pandoc") {
        return Err(ExportError::Message(
            "Pandoc formats are disabled; rebuild with the `pandoc` feature".to_string(),
        ));
    }
    export_pandoc_enabled(document, format, options)
}

#[cfg(feature = "pandoc")]
fn export_pandoc_enabled(
    document: &Document,
    format: PandocFormat,
    options: &PandocOptions,
) -> Result<PandocOutput, ExportError> {
    let executable = options
        .executable
        .clone()
        .or_else(pandoc_executable)
        .ok_or_else(|| {
            ExportError::Message(
                "pandoc executable not found; set JOTTER_PANDOC_PATH".to_string(),
            )
        })?;
    let temp = tempfile::Builder::new()
        .prefix("jotter-pandoc-")
        .tempdir()
        .map_err(|error| ExportError::Message(format!("create pandoc temp dir: {error}")))?;
    let destination = temp.path().join(format!("export.{}", format.extension()));

    let mut command = Command::new(&executable);
    command
        .arg("--from=markdown")
        .arg(format!("--to={}", format.target()))
        .arg(format!("--output={}", destination.display()))
        .args(&options.extra_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| ExportError::Message(format!("launch pandoc: {error}")))?;
    child
        .stdin
        .take()
        .ok_or_else(|| ExportError::Message("pandoc stdin was not available".to_string()))?
        .write_all(document.as_str().as_bytes())
        .map_err(|error| ExportError::Message(format!("write pandoc input: {error}")))?;
    let output = child
        .wait_with_output()
        .map_err(|error| ExportError::Message(format!("wait for pandoc: {error}")))?;
    if !output.status.success() {
        return Err(ExportError::Message(format!(
            "pandoc failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let bytes = std::fs::read(&destination)
        .map_err(|error| ExportError::Message(format!("read pandoc output: {error}")))?;
    if bytes.is_empty() {
        return Err(ExportError::Message(
            "pandoc produced an empty output file".to_string(),
        ));
    }
    let mut report = ExportReport::default();
    report
        .transformations
        .push(format!("pandoc rendered {}", format.extension()));
    Ok(PandocOutput {
        bytes,
        report,
        executable,
    })
}

#[cfg(not(feature = "pandoc"))]
fn export_pandoc_enabled(
    _document: &Document,
    _format: PandocFormat,
    _options: &PandocOptions,
) -> Result<PandocOutput, ExportError> {
    Err(ExportError::Message(
        "Pandoc formats are disabled; rebuild with the `pandoc` feature".to_string(),
    ))
}