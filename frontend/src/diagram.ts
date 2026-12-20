// Diagram renderer for fenced code blocks (`mermaid` and `flow` / `flowchart`).
// Libraries load lazily on first use and follow active CSS theme variables.
//
// Adapted from Marpora (`web/src/diagram.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { dropUnsafeLinks } from "./math";

export type DiagramKind = "mermaid" | "flow";

/** Map a fenced code block language tag to a supported diagram renderer kind. */
export function diagramKind(lang: string): DiagramKind | null {
  const normalized = lang.trim().toLowerCase();
  if (normalized === "mermaid") return "mermaid";
  if (normalized === "flow" || normalized === "flowchart") return "flow";
  return null;
}

interface Drawable {
  drawSVG(container: HTMLElement, options: Record<string, unknown>): void;
}

interface MermaidApi {
  initialize(config: Record<string, unknown>): void;
  render(id: string, text: string, container?: Element): Promise<{ svg: string }>;
}

interface RaphaelStatic {
  getRGB(colour: string): { hex: string; error?: boolean };
}

interface FlowChartApi {
  parse(text: string): Drawable;
}

let mermaidLoad: Promise<MermaidApi> | null = null;
let raphaelLoad: Promise<RaphaelStatic> | null = null;
let flowLoad: Promise<FlowChartApi> | null = null;
let mermaidConfigured = false;
let renderChain: Promise<unknown> = Promise.resolve();
let chartId = 0;

function loadMermaid(): Promise<MermaidApi> {
  mermaidLoad ??= import("mermaid").then((mod) => {
    const candidate = mod as unknown as { default?: MermaidApi };
    return (candidate.default ?? (mod as unknown as MermaidApi));
  });
  return mermaidLoad;
}

function loadRaphael(): Promise<RaphaelStatic> {
  raphaelLoad ??= import("raphael").then((mod) => {
    const candidate = mod as unknown as { default?: RaphaelStatic };
    return candidate.default ?? (mod as unknown as RaphaelStatic);
  });
  return raphaelLoad;
}

function loadFlowchart(): Promise<FlowChartApi> {
  flowLoad ??= import("flowchart.js").then((mod) => {
    const candidate = mod as unknown as { default?: FlowChartApi };
    return candidate.default ?? (mod as unknown as FlowChartApi);
  });
  return flowLoad;
}

function cssVar(name: string, style = getComputedStyle(document.body)): string {
  return style.getPropertyValue(name).replace(/(^[\s'"]+)|([\s'"]+$)/g, "").toLowerCase();
}

function brightness(hex: string): number {
  const channel = (offset: number) => parseInt(hex.slice(offset, offset + 2), 16);
  return (299 * channel(1) + 587 * channel(3) + 114 * channel(5)) / 1000;
}

/** Build Mermaid configuration derived from the active theme's CSS custom properties. */
export function mermaidOptions(): Record<string, unknown> {
  const style = getComputedStyle(document.body);
  const raw = (name: string) => style.getPropertyValue(name).trim();
  let theme = cssVar("--mermaid-theme", style) || "default";
  const numbers = cssVar("--mermaid-sequence-numbers", style) === "on";
  let curve: string | undefined = cssVar("--mermaid-flowchart-curve", style);
  if (!["linear", "basis", "step", "natural"].includes(curve)) curve = undefined;
  let leftPadding = parseFloat(cssVar("--mermaid--gantt-left-padding", style));
  if (Number.isNaN(leftPadding)) leftPadding = 75;
  const fontFamily = raw("--mermaid-font-family") || '"trebuchet ms", verdana, arial, sans-serif';
  let themeVariables: Record<string, unknown> = {};
  let dark = theme === "night" || theme === "dark";
  if (theme === "night") {
    themeVariables = { darkMode: false, fontFamily };
    theme = "dark";
  } else if (!["base", "default", "dark", "forest", "neutral"].includes(theme)) {
    const fill = raw("--node-fill");
    dark = /^#[0-9a-f]{6}$/i.test(fill) ? brightness(fill) < 40 : false;
    themeVariables = {
      darkMode: dark,
      fontFamily,
      noteTextColor: raw("--text-color"),
      primaryColor: fill,
      background: raw("--mermaid-background") || raw("--bg-color"),
      noteBkgColor: raw("--cluster-fill"),
      textColor: raw("--node-text-color") || raw("--text-color"),
    };
    if (fill.toUpperCase() === "#ECECFF" && !dark) {
      themeVariables.secondaryColor = "#f4f4f4";
    }
    theme = "base";
  }
  return {
    securityLevel: "strict",
    theme,
    themeVariables,
    darkMode: dark,
    altFontFamily: "sans-serif",
    fontFamily: "sans-serif",
    startOnLoad: false,
    flowchart: { htmlLabels: true, useMaxWidth: true, curve },
    sequence: {
      showSequenceNumbers: numbers,
      useMaxWidth: false,
      diagramMarginX: 8,
      diagramMarginY: 8,
      boxMargin: 8,
    },
    gantt: { leftPadding, rightPadding: 20 },
  };
}

/** Force Mermaid to re-read CSS theme variables on the next render. */
export function resetMermaidTheme(): void {
  mermaidConfigured = false;
}

/**
 * Restore CSS color references (`currentColor`, `var(--bg-color)`) after Raphaël
 * resolves them to static hex strings, so rendered flowcharts track theme changes.
 */
function liveColours(raphael: RaphaelStatic, root: Element): void {
  const swaps = new Map<string, string>();
  for (const expr of ["currentColor", "var(--bg-color)"]) {
    try {
      const rgb = raphael.getRGB(expr);
      if (!rgb.error && rgb.hex) {
        swaps.set(rgb.hex.toLowerCase(), expr);
      }
    } catch {
      // Ignore unparseable CSS color tokens.
    }
  }
  for (const el of root.querySelectorAll("svg *")) {
    for (const attr of ["stroke", "fill"]) {
      const swap = swaps.get(el.getAttribute(attr)?.toLowerCase() ?? "");
      if (swap) el.setAttribute(attr, swap);
    }
  }
}

function fail(label: string, err: unknown): never {
  const message =
    err instanceof Error ? err.message : String((err as { message?: string } | null)?.message ?? err);
  throw new Error(`ERROR: [${label}] ${message}`);
}

export interface DiagramResult {
  /** Mermaid's `aria-roledescription`, useful for diagram-type styling. */
  mermaidType?: string;
}

/** Render a Mermaid or flowchart.js diagram directly into `preview`. */
export function drawDiagram(
  kind: DiagramKind,
  text: string,
  preview: HTMLElement,
): Promise<DiagramResult> {
  const run = async (): Promise<DiagramResult> => {
    if (kind === "mermaid") {
      const api = await loadMermaid();
      if (!mermaidConfigured) {
        const opts = mermaidOptions();
        try {
          api.initialize(opts);
        } catch {
          api.initialize({ ...opts, theme: "default", themeVariables: {} });
        }
        mermaidConfigured = true;
      }
      if (!text.trim()) {
        preview.innerHTML = "<text>Empty Diagram</text>";
        return {};
      }
      const id = `mermaidChart${chartId++}`;
      let svg: string;
      try {
        ({ svg } = await api.render(id, text, preview));
      } catch (err) {
        // Clean up any temporary error container Mermaid may leave attached.
        document.getElementById(`d${id}`)?.remove();
        return fail("Mermaid", err);
      }
      preview.innerHTML = svg;
      dropUnsafeLinks(preview);
      const el = preview.querySelector("svg");
      el?.classList.add("mermaid-svg");
      return { mermaidType: el?.getAttribute("aria-roledescription") ?? undefined };
    }

    const flow = await loadFlowchart();
    try {
      const normalized = text.replace(/\r/g, "") || "st=>start: Empty Diagram\ne=>end\nst->e";
      const chart = flow.parse(normalized);
      preview.innerHTML = "";
      chart.drawSVG(preview, {
        y: 0,
        "font-color": "currentColor",
        "line-color": "currentColor",
        "element-color": "currentColor",
        fill: "var(--bg-color)",
      });
      liveColours(await loadRaphael(), preview);
      dropUnsafeLinks(preview);
    } catch (err) {
      return fail("Flowchart", err);
    }
    return {};
  };

  const result = renderChain.then(run, run);
  renderChain = result.catch(() => {});
  return result;
}

/**
 * Render `source` as a standalone SVG string using an isolated offscreen host
 * element (required because Mermaid and Raphaël measure layout with `getBBox()`).
 */
export async function renderDiagramToSvg(kind: DiagramKind, source: string): Promise<string> {
  const host = document.createElement("div");
  host.setAttribute("data-jotter-diagram-scratch", "true");
  host.style.position = "fixed";
  host.style.left = "-10000px";
  host.style.top = "-10000px";
  host.style.width = "960px";
  host.style.visibility = "hidden";
  host.style.pointerEvents = "none";
  document.body.append(host);
  try {
    await drawDiagram(kind, source, host);
    return host.querySelector("svg")?.outerHTML ?? "";
  } finally {
    host.remove();
  }
}
