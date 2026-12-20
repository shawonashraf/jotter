//! Isolated offscreen SVG rendering bridge for clean export.
//!
//! Export never touches the live editing DOM. When a document contains math or
//! diagrams, [`TauriSvgRenderer`] opens a hidden helper WebView loading
//! `export-render.html`, passes only raw TeX / diagram strings, waits for
//! `export_render_complete` with a timeout, and closes the helper window on
//! completion or drop.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use jotter_export_service::{ExportAssets, ExportError, MapSvgRenderer, StaticSvgRenderer};
use serde::{Deserialize, Serialize};
use tauri::webview::WebviewWindowBuilder;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow};

use crate::state::{AppState, lock};

static RENDER_COUNTER: AtomicU64 = AtomicU64::new(1);

/// One rendered math expression or diagram returned by the helper WebView.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedItem {
    /// Raw TeX expression (for math) or diagram source text (for diagrams).
    pub source: String,
    /// `true` for display math (`$$...$$`), `false` for inline math (`$...$`).
    #[serde(default)]
    pub display: bool,
    /// Diagram fence language (`"mermaid"`, `"flowchart"`, `"sequence"`, ...).
    #[serde(default)]
    pub kind: String,
    /// Rendered SVG markup (sanitized again by `jotter-export-service`).
    pub svg: String,
}

/// Complete batch of rendered math and diagram SVGs returned for one export.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderPayload {
    #[serde(default)]
    pub math: Vec<RenderedItem>,
    #[serde(default)]
    pub diagrams: Vec<RenderedItem>,
}

/// Convert a [`RenderPayload`] into a [`MapSvgRenderer`] lookup table.
pub fn build_svg_map_from_payload(payload: RenderPayload) -> MapSvgRenderer {
    let mut map = MapSvgRenderer::default();
    for item in payload.math {
        map.math.insert((item.source, item.display), item.svg);
    }
    for item in payload.diagrams {
        map.diagrams.insert((item.kind, item.source), item.svg);
    }
    map
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MathJob<'a> {
    source: &'a str,
    display: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagramJob<'a> {
    kind: &'a str,
    source: &'a str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RenderRequest<'a> {
    id: &'a str,
    math: Vec<MathJob<'a>>,
    diagrams: Vec<DiagramJob<'a>>,
}

struct HelperWindowGuard {
    app: AppHandle,
    request_id: String,
    window: Option<WebviewWindow>,
}

impl Drop for HelperWindowGuard {
    fn drop(&mut self) {
        if let Some(state) = self.app.try_state::<AppState>()
            && let Ok(mut pending) = state.pending_export_renders.lock()
        {
            pending.remove(&self.request_id);
        }
        if let Some(window) = self.window.take() {
            let _ = window.close();
        }
    }
}

/// `StaticSvgRenderer` backed by an isolated hidden Tauri WebView.
pub struct TauriSvgRenderer {
    map: MapSvgRenderer,
}

impl TauriSvgRenderer {
    /// Pre-render all math and diagram assets in a hidden `export-render.html`
    /// helper window. Never reads or mutates any open document window DOM.
    pub fn render_assets(
        app: &AppHandle,
        assets: &ExportAssets,
        timeout: Duration,
    ) -> Result<Self, ExportError> {
        if assets.math.is_empty() && assets.diagrams.is_empty() {
            return Ok(Self {
                map: MapSvgRenderer::default(),
            });
        }

        let seq = RENDER_COUNTER.fetch_add(1, Ordering::Relaxed);
        let request_id = format!("export-render-{seq}");
        let (tx, rx) = mpsc::channel();

        let state = app
            .try_state::<AppState>()
            .ok_or_else(|| ExportError::Message("application state unavailable".to_string()))?;
        lock(&state.pending_export_renders)
            .map_err(ExportError::Message)?
            .insert(request_id.clone(), tx);

        let request = RenderRequest {
            id: &request_id,
            math: assets
                .math
                .iter()
                .map(|(source, display)| MathJob {
                    source,
                    display: *display,
                })
                .collect(),
            diagrams: assets
                .diagrams
                .iter()
                .map(|(kind, source)| DiagramJob { kind, source })
                .collect(),
        };
        let payload_json = serde_json::to_string(&request)
            .map_err(|error| ExportError::Message(format!("serialize export assets: {error}")))?
            .replace("</", r"<\/");
        let init_script = format!("window.__JOTTER_EXPORT_REQUEST__ = {payload_json};");

        let mut guard = HelperWindowGuard {
            app: app.clone(),
            request_id: request_id.clone(),
            window: None,
        };

        let url = format!("export-render.html?requestId={request_id}");
        let window = WebviewWindowBuilder::new(app, &request_id, WebviewUrl::App(url.into()))
            .title("Jotter export renderer")
            .visible(false)
            .inner_size(800.0, 600.0)
            .initialization_script(&init_script)
            .build()
            .map_err(|error| ExportError::Message(format!("create export WebView: {error}")))?;
        guard.window = Some(window);

        let _ = app.emit_to(&request_id, "export:render-request", &request);

        let payload = rx.recv_timeout(timeout).map_err(|error| {
            ExportError::Message(format!("export SVG render timed out: {error}"))
        })?;
        drop(guard);

        Ok(Self {
            map: build_svg_map_from_payload(payload),
        })
    }
}

impl StaticSvgRenderer for TauriSvgRenderer {
    fn render_math(&self, tex: &str, display: bool) -> Result<String, ExportError> {
        self.map.render_math(tex, display)
    }

    fn render_diagram(&self, kind: &str, source: &str) -> Result<String, ExportError> {
        self.map.render_diagram(kind, source)
    }
}
