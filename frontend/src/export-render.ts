// Isolated offscreen SVG rendering entry point loaded by `export-render.html`.
// Receives ONLY raw TeX and diagram source strings from `src/export_bridge.rs`,
// renders them via `math.ts` and `diagram.ts`, sanitizes every SVG with
// DOMPurify, and reports results through `export_render_complete`. Never reads
// or mutates the live editor `#write` DOM.

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import DOMPurify from "dompurify";
import { diagramKind, renderDiagramToSvg } from "./diagram";
import { inTauri, type RenderedItem, type RenderPayload } from "./ipc";
import { dropUnsafeLinks, renderTexToSvg, setMathOptions } from "./math";

export interface MathJob {
  source: string;
  display: boolean;
}

export interface DiagramJob {
  kind: string;
  source: string;
}

/** Matches `RenderRequest` in `src/export_bridge.rs` (`#[serde(rename_all = "camelCase")]`). */
export interface ExportRenderRequest {
  id: string;
  math: MathJob[];
  diagrams: DiagramJob[];
}

declare global {
  interface Window {
    __JOTTER_EXPORT_REQUEST__?: ExportRenderRequest;
  }
}

const handledIds = new Set<string>();

/**
 * Sanitize an SVG markup string with DOMPurify and anchor-scheme filtering,
 * returning a standalone `<svg>...</svg>` string (or `""` if none remains).
 */
export function sanitizeSvg(raw: string): string {
  if (!raw.trim()) return "";
  const cleaned = DOMPurify.sanitize(raw, {
    USE_PROFILES: { svg: true, svgFilters: true, html: true },
    FORBID_TAGS: [
      "script",
      "iframe",
      "object",
      "embed",
      "form",
      "input",
      "textarea",
      "select",
      "button",
    ],
    RETURN_DOM: true,
  });
  if (!(cleaned instanceof Element)) return "";
  dropUnsafeLinks(cleaned);
  const svg = cleaned.tagName.toLowerCase() === "svg" ? cleaned : cleaned.querySelector("svg");
  return svg ? svg.outerHTML : "";
}

/** Render a batch of raw math and diagram jobs into sanitized SVG items. */
export async function renderExportBatch(request: ExportRenderRequest): Promise<RenderPayload> {
  // Export assets are keyed by `(source, display)` without block equation-counter
  // context, so disable automatic numbering in this isolated window to avoid
  // stamping every equation with `(1)`. Explicit `\tag{...}` labels still render.
  setMathOptions({ autoNumber: false });

  const math: RenderedItem[] = [];
  for (const job of request.math ?? []) {
    let svg = "";
    try {
      const rendered = await renderTexToSvg(job.source, job.display);
      const rawSvg = rendered.querySelector("svg")?.outerHTML ?? "";
      svg = sanitizeSvg(rawSvg);
    } catch {
      // Leave empty so Rust falls back to deterministic static MathML.
      svg = "";
    }
    math.push({
      source: job.source,
      display: job.display,
      kind: "",
      svg,
    });
  }

  const diagrams: RenderedItem[] = [];
  for (const job of request.diagrams ?? []) {
    let svg = "";
    const kind = diagramKind(job.kind);
    if (kind) {
      try {
        const rawSvg = await renderDiagramToSvg(kind, job.source);
        svg = sanitizeSvg(rawSvg);
      } catch {
        // Leave empty so Rust falls back to its built-in renderer or source block.
        svg = "";
      }
    }
    diagrams.push({
      source: job.source,
      display: false,
      kind: job.kind,
      svg,
    });
  }

  return { math, diagrams };
}

async function handleRequest(request: ExportRenderRequest | undefined): Promise<void> {
  if (!request) return;
  const urlId = new URLSearchParams(window.location.search).get("requestId") ?? "";
  const requestId = request.id || urlId;
  if (!requestId || handledIds.has(requestId)) return;
  handledIds.add(requestId);

  let payload: RenderPayload = { math: [], diagrams: [] };
  try {
    payload = await renderExportBatch(request);
  } finally {
    if (inTauri) {
      await invoke<void>("export_render_complete", { requestId, payload }).catch(() => {
        // Best-effort completion signal; Rust guards timeout/window teardown.
      });
    }
  }
}

function bootstrap(): void {
  if (inTauri) {
    void getCurrentWebviewWindow()
      .listen<ExportRenderRequest>("export:render-request", (event) => {
        void handleRequest(event.payload);
      })
      .catch(() => {});
  }
  if (window.__JOTTER_EXPORT_REQUEST__) {
    void handleRequest(window.__JOTTER_EXPORT_REQUEST__);
  }
}

if (
  typeof window !== "undefined" &&
  typeof document !== "undefined" &&
  document.getElementById("export-render-root") !== null
) {
  bootstrap();
}
