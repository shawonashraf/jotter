//! Custom URI protocols for unmodified theme CSS/assets (`jotter-theme://`) and
//! window-scoped local document assets (`jotter-asset://`).
//!
//! Runtime CSS is never rewritten: bytes from disk are returned verbatim.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jotter_ipc::is_sensitive_path;
use tauri::http::{Request, Response, StatusCode, header};

use crate::state::{AppState, WindowSession, canonicalize_clean, path_starts_with};

/// Strict WebView CSP blocking remote `http://` / `https://` hosts.
///
/// Applied at startup when `Settings::allow_remote` is `false`.
pub const STRICT_CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline' http://jotter-theme.localhost jotter-theme:; img-src 'self' http://jotter-asset.localhost jotter-asset: http://jotter-theme.localhost jotter-theme: data: blob:; font-src 'self' http://jotter-theme.localhost jotter-theme: data:; frame-src 'self' data: blob: about:; connect-src 'self' ipc: http://ipc.localhost";

/// Default WebView CSP allowing remote `http://` / `https://` styles, images,
/// fonts, and connections while keeping `script-src` strictly local.
///
/// Mirrors `tauri.conf.json`'s `app.security.csp`; overridden at startup from
/// persisted `Settings::allow_remote` before `Builder::run`.
pub const DEFAULT_CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline' http://jotter-theme.localhost jotter-theme: https: http:; img-src 'self' http://jotter-asset.localhost jotter-asset: http://jotter-theme.localhost jotter-theme: data: blob: https: http:; font-src 'self' http://jotter-theme.localhost jotter-theme: data: https: http:; frame-src 'self' data: blob: about:; connect-src 'self' ipc: http://ipc.localhost https: http:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    InvalidUri,
    NotFound,
    Forbidden,
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::InvalidUri => write!(f, "invalid protocol URI"),
            ProtocolError::NotFound => write!(f, "resource not found"),
            ProtocolError::Forbidden => write!(f, "access to resource is forbidden"),
        }
    }
}

impl std::error::Error for ProtocolError {}

/// Return the WebView2 CSP string matching `allow_remote`.
pub fn build_csp(allow_remote: bool) -> String {
    if allow_remote {
        DEFAULT_CSP.to_string()
    } else {
        STRICT_CSP.to_string()
    }
}

/// Resolve a `jotter-theme://` request strictly inside `themes_dir`.
///
/// The returned path is verified after canonicalization so symlinks cannot
/// escape `themes_dir`, and sensitive path segments are always rejected.
pub fn resolve_theme_request(themes_dir: &Path, uri_path: &str) -> Result<PathBuf, ProtocolError> {
    let rel = parse_safe_relative_path(uri_path)?;
    let canonical_root = canonicalize_clean(themes_dir).map_err(map_io_error)?;
    resolve_within_root(&canonical_root, &rel)
}

/// Resolve a `jotter-asset://` request strictly inside `window_label`'s open
/// document directory or workspace root. Window A can never read Window B's
/// directory, and traversal or sensitive segments are always rejected.
pub fn resolve_asset_request(
    sessions: &HashMap<String, WindowSession>,
    window_label: &str,
    uri_path: &str,
) -> Result<PathBuf, ProtocolError> {
    let rel = parse_safe_relative_path(uri_path)?;
    let session = sessions.get(window_label).ok_or(ProtocolError::Forbidden)?;

    let mut roots = Vec::new();
    if let Some(parent) = session.path.as_deref().and_then(Path::parent) {
        roots.push(parent);
    }
    if let Some(workspace) = session.workspace_root.as_deref()
        && !roots.contains(&workspace)
    {
        roots.push(workspace);
    }
    if roots.is_empty() {
        return Err(ProtocolError::Forbidden);
    }

    let mut last_err = ProtocolError::NotFound;
    for root in roots {
        let canonical_root = match canonicalize_clean(root) {
            Ok(path) => path,
            Err(err) => {
                last_err = map_io_error(err);
                continue;
            }
        };
        match resolve_within_root(&canonical_root, &rel) {
            Ok(resolved) => return Ok(resolved),
            Err(ProtocolError::Forbidden) => return Err(ProtocolError::Forbidden),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

/// Map a file extension to its HTTP `Content-Type`.
pub fn mime_type_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase());
    match ext.as_deref() {
        Some("css") => "text/css; charset=utf-8",
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("bmp") => "image/bmp",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("ttc") => "font/collection",
        Some("eot") => "application/vnd.ms-fontobject",
        Some("wasm") => "application/wasm",
        Some("txt" | "md" | "markdown") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Serve a `jotter-theme://` custom protocol request with original file bytes.
pub fn theme_protocol_response(state: &AppState, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let Ok(themes_dir) = state.themes_dir.lock().map(|dir| dir.clone()) else {
        return status_response(StatusCode::INTERNAL_SERVER_ERROR, b"state lock poisoned");
    };
    let path = match resolve_theme_request(&themes_dir, request.uri().path()) {
        Ok(path) => path,
        Err(err) => return protocol_error_response(err),
    };
    serve_raw_file(&path, false)
}

/// Serve a `jotter-asset://` custom protocol request scoped by `<window-label>`.
///
/// The URI's `<window-label>` segment must match the Tauri-verified
/// `caller_label` (`UriSchemeContext::webview_label()`) so one window can never
/// impersonate another window's label.
pub fn asset_protocol_response(
    state: &AppState,
    caller_label: &str,
    request: &Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    if caller_label.is_empty() || !is_safe_window_label(caller_label) {
        return protocol_error_response(ProtocolError::Forbidden);
    }
    let trimmed = strip_query_and_fragment(request.uri().path());
    if trimmed.starts_with("//") || trimmed.starts_with(r"\\") {
        return protocol_error_response(ProtocolError::Forbidden);
    }
    let trimmed = trimmed.strip_prefix('/').unwrap_or(trimmed);
    let Some((raw_label, raw_rel)) = trimmed.split_once('/') else {
        return protocol_error_response(ProtocolError::InvalidUri);
    };
    let window_label = match percent_decode_strict(raw_label) {
        Ok(label) if !label.is_empty() && is_safe_window_label(&label) => label,
        Ok(_) => return protocol_error_response(ProtocolError::Forbidden),
        Err(err) => return protocol_error_response(err),
    };
    if window_label != caller_label {
        return protocol_error_response(ProtocolError::Forbidden);
    }
    let Ok(sessions) = state.sessions.lock() else {
        return status_response(StatusCode::INTERNAL_SERVER_ERROR, b"state lock poisoned");
    };
    let path = match resolve_asset_request(&sessions, caller_label, raw_rel) {
        Ok(path) => path,
        Err(err) => return protocol_error_response(err),
    };
    drop(sessions);
    serve_raw_file(&path, true)
}

fn serve_raw_file(path: &Path, sandbox_asset: bool) -> Response<Vec<u8>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) => return protocol_error_response(map_io_error(err)),
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime_type_for_path(path))
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store");
    if sandbox_asset {
        builder = builder.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    } else {
        // `@font-face` fetches from `http://tauri.localhost` / `tauri://localhost`
        // to `http://jotter-theme.localhost` / `jotter-theme://localhost` are
        // cross-origin CORS requests per the CSS Fonts spec and fail silently
        // without `Access-Control-Allow-Origin`.
        builder = builder.header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*");
    }
    builder
        .body(bytes)
        .unwrap_or_else(|_| status_response(StatusCode::INTERNAL_SERVER_ERROR, b"response error"))
}

fn protocol_error_response(err: ProtocolError) -> Response<Vec<u8>> {
    let (status, body): (StatusCode, &[u8]) = match err {
        ProtocolError::InvalidUri => (StatusCode::BAD_REQUEST, b"invalid URI"),
        ProtocolError::NotFound => (StatusCode::NOT_FOUND, b"not found"),
        ProtocolError::Forbidden => (StatusCode::FORBIDDEN, b"forbidden"),
    };
    status_response(status, body)
}

fn status_response(status: StatusCode, body: &[u8]) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(body.to_vec())
        .expect("static HTTP error response is valid")
}

fn resolve_within_root(canonical_root: &Path, rel: &Path) -> Result<PathBuf, ProtocolError> {
    if is_sensitive_path(rel) {
        return Err(ProtocolError::Forbidden);
    }
    let candidate = canonical_root.join(rel);
    let resolved = canonicalize_clean(&candidate).map_err(map_io_error)?;
    if !path_starts_with(&resolved, canonical_root) || is_sensitive_path(&resolved) {
        return Err(ProtocolError::Forbidden);
    }
    if !resolved.is_file() {
        return Err(ProtocolError::NotFound);
    }
    Ok(resolved)
}

fn map_io_error(error: io::Error) -> ProtocolError {
    match error.kind() {
        io::ErrorKind::NotFound => ProtocolError::NotFound,
        io::ErrorKind::PermissionDenied => ProtocolError::Forbidden,
        _ => ProtocolError::NotFound,
    }
}

fn strip_query_and_fragment(raw: &str) -> &str {
    let end = raw.find(['?', '#']).unwrap_or(raw.len());
    &raw[..end]
}

fn is_safe_window_label(label: &str) -> bool {
    label
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn parse_safe_relative_path(uri_path: &str) -> Result<PathBuf, ProtocolError> {
    let raw = strip_query_and_fragment(uri_path);
    if raw.is_empty() {
        return Err(ProtocolError::InvalidUri);
    }
    if raw.starts_with("//") || raw.starts_with(r"\\") {
        return Err(ProtocolError::Forbidden);
    }
    let decoded = percent_decode_strict(raw)?;
    if decoded.is_empty() {
        return Err(ProtocolError::InvalidUri);
    }
    if decoded.contains('\0') {
        return Err(ProtocolError::Forbidden);
    }
    if decoded.starts_with("//") || decoded.starts_with(r"\\") {
        return Err(ProtocolError::Forbidden);
    }
    let trimmed = decoded
        .strip_prefix('/')
        .or_else(|| decoded.strip_prefix('\\'))
        .unwrap_or(&decoded);
    if trimmed.is_empty() {
        return Err(ProtocolError::InvalidUri);
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') || starts_with_drive_prefix(trimmed) {
        return Err(ProtocolError::Forbidden);
    }

    let mut rel = PathBuf::new();
    for segment in trimmed.split(['/', '\\']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains(':') {
            return Err(ProtocolError::Forbidden);
        }
        rel.push(segment);
    }
    if rel.as_os_str().is_empty() {
        return Err(ProtocolError::InvalidUri);
    }
    if is_sensitive_path(&rel) {
        return Err(ProtocolError::Forbidden);
    }
    Ok(rel)
}

fn starts_with_drive_prefix(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn percent_decode_strict(input: &str) -> Result<String, ProtocolError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(ProtocolError::InvalidUri);
            }
            let hi = hex_value(bytes[i + 1]).ok_or(ProtocolError::InvalidUri)?;
            let lo = hex_value(bytes[i + 2]).ok_or(ProtocolError::InvalidUri)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| ProtocolError::InvalidUri)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
