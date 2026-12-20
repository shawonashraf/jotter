// MathJax 4 SVG rendering engine configured to match Typora's math behavior.
// Loads on demand from `/vendor/mathjax` and `/vendor/@mathjax` (served by
// `vendor-plugin.ts`), with `[tex]/textmacros` and `ui/safe` enabled.
//
// Adapted from Marpora (`web/src/math.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

interface Tags {
  counter: number;
  allLabels: Record<string, unknown>;
}

/** Font metrics returned by MathJax's `getMetricsFor`. */
type Metrics = Record<string, unknown>;

interface MathItem {
  typesetRoot: HTMLElement;
}

interface MathJaxErrorNode {
  message: string;
  id: string;
}

interface MathJaxTexJax {
  parseOptions: {
    nodeFactory: {
      create(kind: string, message: string, id: string, title: string): unknown;
    };
  };
}

interface MathJaxObject {
  tex2svgPromise(tex: string, options?: Metrics): Promise<HTMLElement>;
  texReset(start?: number): void;
  getMetricsFor(node: Element, display: boolean): Metrics;
  startup: {
    promise: Promise<void>;
    defaultReady(): void;
    document: {
      addStyleSheet(): void;
      removeRenderAction(id: string): void;
      addRenderAction(
        id: string,
        priority: number,
        doc: () => void,
        item: (math: MathItem) => void,
      ): void;
    };
    input: { parseOptions: { tags: Tags } }[];
  };
  _: {
    core?: {
      MmlTree?: {
        OperatorDictionary?: {
          RANGES?: Record<number, Record<number, string>>;
        };
      };
    };
  };
}

declare global {
  interface Window {
    // Configuration object before `tex-svg.js` loads; live MathJax instance after.
    MathJax?: MathJaxObject | Record<string, unknown>;
  }
}

export interface MathOptions {
  /** Automatically number display equations, matching Typora's default. */
  autoNumber: boolean;
}

export interface Rendered {
  /** `mjx-container` holding the rendered SVG; clone before inserting. */
  node: HTMLElement;
  /** Equation number the following display block starts at. */
  next: number;
}

let options: MathOptions = { autoNumber: true };
// Locked to the `tex.tags` mode MathJax actually initialized with so `texReset`
// never drifts out of sync with live equation numbering (Typora requires reload).
let loadedAutoNumber: boolean | null = null;

/** Set math options before the first formula renders (changing `tags` requires reload). */
export function setMathOptions(opts: Partial<MathOptions>): void {
  const prevAutoNumber = options.autoNumber;
  options = { ...options, ...opts };
  if (prevAutoNumber !== options.autoNumber && loadedAutoNumber === null) {
    clearMathCache();
  }
}

export function getMathOptions(): Readonly<MathOptions> {
  return options;
}

/** Auto-numbering mode actually active in the loaded MathJax instance. */
export function effectiveAutoNumber(): boolean {
  return loadedAutoNumber ?? options.autoNumber;
}

// Typora's iTeX / HTML-style macro aliases layered on top of MathJax's TeX macros.
const macros: Record<string, string | [string, number]> = {
  alef: "\\aleph", alefsym: "\\aleph", Alpha: "\\mathrm{A}", and: "\\land", ang: "\\angle",
  Beta: "\\mathrm{B}", bold: "\\mathbf", bull: "\\bullet", C: "\\mathbb{C}", Chi: "\\mathrm{X}",
  clubs: "\\clubsuit", cnums: "\\mathbb{C}", Complex: "\\mathbb{C}", coppa: "ϙ", Coppa: "Ϙ",
  Dagger: "\\ddagger", Digamma: "Ϝ", darr: "\\downarrow", dArr: "\\Downarrow", Darr: "\\Downarrow",
  diamonds: "\\diamondsuit", empty: "\\emptyset", Epsilon: "\\mathrm{E}", Eta: "\\mathrm{H}", euro: "€",
  exist: "\\exists", geneuro: "€", geneuronarrow: "€", geneurowide: "€", H: "\\mathbb{H}",
  hAar: "\\Leftrightarrow", harr: "\\leftrightarrow", Harr: "\\Leftrightarrow", hearts: "\\heartsuit",
  image: "\\Im", infin: "\\infty", Iota: "\\mathrm{I}", isin: "\\in", Kappa: "\\mathrm{K}", koppa: "ϟ",
  Koppa: "Ϟ", lang: "\\langle", larr: "\\leftarrow", Larr: "\\Leftarrow", lArr: "\\Leftarrow",
  lrarr: "\\leftrightarrow", Lrarr: "\\Leftrightarrow", lrArr: "\\Leftrightarrow", Mu: "\\mathrm{M}",
  N: "\\mathbb{N}", natnums: "\\mathbb{N}", Nu: "\\mathrm{N}", O: "\\emptyset", officialeuro: "€",
  Omicron: "\\mathrm{O}", or: "\\lor", P: "¶", pagecolor: ["", 1], part: "\\partial", plusmn: "\\pm",
  Q: "\\mathbb{Q}", R: "\\mathbb{R}", rang: "\\rangle", rarr: "\\rightarrow", Rarr: "\\Rightarrow",
  rArr: "\\Rightarrow", real: "\\Re", reals: "\\mathbb{R}", Reals: "\\mathbb{R}", Rho: "\\mathrm{P}",
  sdot: "\\cdot", sampi: "ϡ", Sampi: "Ϡ", sect: "\\S", spades: "\\spadesuit", stigma: "ϛ",
  Stigma: "Ϛ", sub: "\\subset", sube: "\\subseteq", supe: "\\supseteq", Tau: "\\mathrm{T}",
  textvisiblespace: "␣", thetasym: "\\vartheta", uarr: "\\uparrow", uArr: "\\Uparrow", Uarr: "\\Uparrow",
  varcoppa: "ϙ", varstigma: "ϛ", vline: "\\smash{\\large\\lvert}", weierp: "\\wp",
  Z: "\\mathbb{Z}", Zeta: "\\mathrm{Z}",
  dashint: "\\unicodeInt{x2A0D}", ddashint: "\\unicodeInt{x2A0E}", ointctrclockwise: "\\unicodeInt{x2233}",
  unicodeInt: [
    "\\mathop{\\vcenter{\\mathchoice{\\huge\\unicode{#1}\\,}{\\unicode{#1}}{\\unicode{#1}}{\\unicode{#1}}}\\,}\\nolimits",
    1,
  ],
  varointclockwise: "\\unicodeInt{x2232}",
};

let loading: Promise<MathJaxObject> | null = null;

function vendorBaseUrl(): string {
  const raw = import.meta.env.BASE_URL || "/";
  return `${raw.endsWith("/") ? raw : `${raw}/`}vendor`;
}

/** Start loading MathJax if needed; always settles regardless of outcome. */
export function mathJaxSettled(): Promise<unknown> {
  return load().catch(() => {});
}

/**
 * Return whether `markdown` likely contains TeX math: display `$$`, a `math`
 * code fence, or (when `inline` is enabled) inline `$...$`.
 */
export function hasMath(markdown: string, inline: boolean): boolean {
  return /\$\$|^\s*(`{3,}|~{3,})\s*math\b/m.test(markdown) || (inline && /\$[^\s$]/.test(markdown));
}

/** Build the MathJax 4 configuration object for `tex-svg.js`. */
export function buildMathJaxConfig(base: string, autoNumber: boolean): Record<string, unknown> {
  return {
    loader: {
      paths: { mathjax: `${base}/mathjax`, fonts: `${base}/@mathjax` },
      // `ui/safe` drops unsafe \href URLs, ids, classes, and styles from formulas.
      load: ["[tex]/textmacros", "ui/safe"],
    },
    // Assistive hidden MathML enabled; speech/braille workers are not bundled.
    // `SafeMathDocumentMixin` reads `options.safeOptions` (not top-level `safe`).
    options: {
      safeOptions: {
        safeProtocols: {
          http: true,
          https: true,
          mailto: true,
          file: true,
          javascript: false,
          data: false,
        },
      },
      menuOptions: {
        settings: {
          inTabOrder: false,
          assistiveMml: true,
          collapsible: false,
          speech: false,
          braille: false,
          enrich: false,
        },
      },
    },
    startup: {
      typeset: false,
      ready() {
        const mj = window.MathJax as MathJaxObject;
        // Typora's adjustment: render CJK characters in the operator dictionary as text.
        try {
          const ranges = mj._.core?.MmlTree?.OperatorDictionary?.RANGES;
          if (ranges) {
            for (const index of [28, 30, 33, 47]) {
              if (ranges[index]) ranges[index][3] = "mtext";
            }
          }
        } catch {
          // Keep default dictionary if MathJax internals differ.
        }
        mj.startup.defaultReady();
        mj.startup.document.addStyleSheet();
      },
    },
    tex: {
      maxBuffer: 10 * 1024,
      processEscapes: true,
      macros,
      packages: { "[+]": ["noundefined", "autoload", "ams", "textmacros"] },
      tags: autoNumber ? "all" : "none",
      formatError(jax: MathJaxTexJax, err: MathJaxErrorNode) {
        const message = err.message.replace(/\n.*/, "");
        return jax.parseOptions.nodeFactory.create("error", message, err.id, `Error: ${message}`);
      },
      useLabelIds: true,
    },
    svg: { scale: 1, linebreaks: { inline: false } },
  };
}

function load(): Promise<MathJaxObject> {
  loading ??= new Promise<MathJaxObject>((resolve, reject) => {
    const base = vendorBaseUrl();
    loadedAutoNumber = options.autoNumber;
    window.MathJax = buildMathJaxConfig(base, loadedAutoNumber);

    const fail = (err: unknown) => {
      loading = null;
      loadedAutoNumber = null;
      reject(err instanceof Error ? err : new Error(String(err)));
    };

    const script = document.createElement("script");
    script.src = `${base}/mathjax/tex-svg.js`;
    script.async = true;
    script.onerror = () => fail(new Error("MathJax failed to load"));
    script.onload = () => {
      const mj = window.MathJax as MathJaxObject;
      mj.startup.promise.then(() => resolve(prepare(mj)), fail);
    };
    document.head.append(script);
  });
  return loading;
}

/** Apply post-startup adjustments and SVG hardening to every MathJax conversion. */
function prepare(mj: MathJaxObject): MathJaxObject {
  const doc = mj.startup.document;
  doc.removeRenderAction("addMenu");
  doc.addRenderAction("afterRender", 1001, () => {}, (math) => {
    const svg = math.typesetRoot.querySelector("svg");
    if (!svg) return;
    dropUnsafeLinks(svg);
    for (const el of svg.querySelectorAll("[id]")) {
      if (!/^mjx-/i.test(el.id)) el.id = `mjx-${el.id}`;
    }
    for (const el of svg.querySelectorAll("[class]")) {
      const keep = (el.getAttribute("class") ?? "").split(/\s+/).filter((cls) => /^mjx-/i.test(cls));
      el.setAttribute("class", keep.join(" "));
    }
    const label = math.typesetRoot.getAttribute("aria-label");
    if (svg.parentElement === math.typesetRoot && label) {
      svg.setAttribute("alt", label);
    }
  });
  return mj;
}

const XLINK_NS = "http://www.w3.org/1999/xlink";
const SAFE_SCHEMES = new Set(["http", "https", "mailto", "file"]);

/** Return the URL scheme as interpreted by browsers (ignoring ASCII tabs/newlines/controls). */
export function urlScheme(url: string): string | null {
  const clean = url.replace(/[\t\n\r]/g, "").replace(/^[\u0000- ]+/, "");
  return /^([a-z][a-z0-9+.-]*):/i.exec(clean)?.[1].toLowerCase() ?? null;
}

/** Return whether a URL uses an allowed scheme (`http`, `https`, `mailto`, `file`) or is relative. */
export function safeUrl(url: string): boolean {
  const scheme = urlScheme(url);
  return scheme === null || SAFE_SCHEMES.has(scheme);
}

/**
 * Strip unsafe `href` / `xlink:href` attributes from anchor elements, catching
 * obfuscated schemes such as `java\tscript:` in addition to MathJax's `ui/safe`.
 */
export function dropUnsafeLinks(root: ParentNode): void {
  for (const anchor of root.querySelectorAll("a")) {
    for (const [ns, name] of [
      [null, "href"],
      [XLINK_NS, "href"],
    ] as const) {
      const url = anchor.getAttributeNS(ns, name);
      if (url !== null && !safeUrl(url)) {
        anchor.removeAttributeNS(ns, name);
      }
    }
    // Also check literal `xlink:href` in HTML-parsed fragments without XML namespace resolution.
    const rawXlink = anchor.getAttribute("xlink:href");
    if (rawXlink !== null && !safeUrl(rawXlink)) {
      anchor.removeAttribute("xlink:href");
    }
  }
}

const measured = new Map<boolean, Metrics>();

function metrics(mj: MathJaxObject, display: boolean): Metrics {
  let cached = measured.get(display);
  if (!cached) {
    const host = document.querySelector("#write>p") ?? document.querySelector("#write") ?? document.body;
    cached = mj.getMetricsFor(host, display);
    measured.set(display, cached);
  }
  return cached;
}

const cache = new Map<string, Rendered>();
const CACHE_LIMIT = 500;
let chain: Promise<unknown> = Promise.resolve();

/** Clear cached rendered formulas so subsequent conversions re-render. */
export function clearMathCache(): void {
  cache.clear();
  measured.clear();
}

/** Render TeX sequentially (so equation numbering stays ordered) and cache the result. */
export function renderTex(tex: string, display: boolean, start = 1): Promise<Rendered> {
  const numbered = display && effectiveAutoNumber();
  const key = `${display ? (numbered ? start : "d") : "i"}\0${tex}`;
  const hit = cache.get(key);
  if (hit) {
    cache.delete(key);
    cache.set(key, hit);
    return Promise.resolve(hit);
  }
  const run = async (): Promise<Rendered> => {
    const mj = await load();
    const tags = mj.startup.input[0].parseOptions.tags;
    if (numbered) {
      // Preserve labels across blocks so `\eqref` resolves across equations.
      const labels = tags.allLabels;
      mj.texReset(start - 1);
      mj.startup.input[0].parseOptions.tags.allLabels = labels;
    }
    const node = await mj.tex2svgPromise(tex, metrics(mj, display));
    const next = numbered ? mj.startup.input[0].parseOptions.tags.counter + 1 : start;
    const result: Rendered = { node, next };
    cache.set(key, result);
    if (cache.size > CACHE_LIMIT) {
      const oldest = cache.keys().next().value;
      if (oldest !== undefined) cache.delete(oldest);
    }
    return result;
  };
  const result = chain.then(run, run);
  chain = result.catch(() => {});
  return result;
}

/**
 * Render `tex` to a cloned `mjx-container` containing sanitized SVG output.
 * When `container` is provided, replaces its children with the rendered node.
 */
export async function renderTexToSvg(
  tex: string,
  display: boolean,
  container?: Element,
): Promise<HTMLElement> {
  const { node } = await renderTex(tex, display);
  const clone = node.cloneNode(true) as HTMLElement;
  dropUnsafeLinks(clone);
  if (container) {
    container.replaceChildren(clone);
  }
  return clone;
}

/** Resolve once all queued math conversions have completed. */
export async function mathIdle(): Promise<void> {
  let seen: Promise<unknown>;
  do {
    seen = chain;
    await seen;
    await new Promise<void>((done) => setTimeout(done, 0));
  } while (seen !== chain);
}
