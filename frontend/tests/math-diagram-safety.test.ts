import { describe, expect, it, vi } from "vitest";
import { sanitizeSvg } from "../src/export-render";
import { buildMathJaxConfig, dropUnsafeLinks } from "../src/math";

const XLINK_NS = "http://www.w3.org/1999/xlink";

describe("math and diagram safety", () => {
  it("dropUnsafeLinks strips javascript/obfuscated/data schemes and preserves safe links", () => {
    const host = document.createElement("div");
    host.innerHTML = [
      '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">',
      '<a id="js-href" href="javascript:alert(1)"><text>bad1</text></a>',
      '<a id="tab-href" href="java\tscript:alert(2)"><text>bad2</text></a>',
      '<a id="js-xlink" xlink:href="javascript:alert(3)"><text>bad3</text></a>',
      '<a id="data-href" href="data:text/html,<script>alert(4)</script>"><text>bad4</text></a>',
      '<a id="https-link" href="https://example.com"><text>ok1</text></a>',
      '<a id="mailto-link" href="mailto:test@example.com"><text>ok2</text></a>',
      '<a id="frag-link" xlink:href="#mjx-eqn-1"><text>ok3</text></a>',
      "</svg>",
    ].join("");

    // Also attach a namespaced xlink:href directly (as Raphaël / SVG DOM builders do).
    const nsBad = document.createElementNS("http://www.w3.org/2000/svg", "a");
    nsBad.id = "ns-bad";
    nsBad.setAttributeNS(XLINK_NS, "href", "JAVASCRIPT:alert(5)");
    host.querySelector("svg")!.append(nsBad);

    dropUnsafeLinks(host);

    for (const id of ["js-href", "tab-href", "js-xlink", "data-href", "ns-bad"]) {
      const a = host.querySelector(`#${id}`)!;
      expect(a.getAttribute("href"), `${id} href`).toBeNull();
      expect(a.getAttribute("xlink:href"), `${id} xlink:href`).toBeNull();
      expect(a.getAttributeNS(XLINK_NS, "href"), `${id} ns xlink:href`).toBeNull();
    }

    expect(host.querySelector("#https-link")!.getAttribute("href")).toBe("https://example.com");
    expect(host.querySelector("#mailto-link")!.getAttribute("href")).toBe("mailto:test@example.com");
    expect(host.querySelector("#frag-link")!.getAttribute("xlink:href")).toBe("#mjx-eqn-1");
  });

  it("sanitizeSvg strips script tags, inline handlers, and javascript xlink hrefs", () => {
    const dirty = [
      '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" onload="alert(1)">',
      "<script>alert(1)</script>",
      '<rect width="10" height="10" onclick="steal()" />',
      '<a id="bad" xlink:href="javascript:alert(1)"><text>x</text></a>',
      '<a id="ok" href="https://example.com"><text>safe</text></a>',
      "</svg>",
    ].join("");

    const cleaned = sanitizeSvg(dirty);
    const lower = cleaned.toLowerCase();

    expect(lower).toContain("<svg");
    expect(lower).toContain("safe");
    expect(lower).not.toContain("<script");
    expect(lower).not.toContain("onload=");
    expect(lower).not.toContain("onclick=");
    expect(lower).not.toContain("javascript:");
    expect(cleaned).toContain("https://example.com");
  });

  it("buildMathJaxConfig configures options.safeOptions rather than top-level safe", () => {
    const cfgOn = buildMathJaxConfig("/vendor", true) as {
      safe?: unknown;
      options: { safeOptions: { safeProtocols: Record<string, boolean> } };
      tex: { tags: string };
      svg: { linebreaks: { inline: boolean } };
    };
    const cfgOff = buildMathJaxConfig("/vendor", false) as { tex: { tags: string } };

    expect(cfgOn.safe).toBeUndefined();
    expect(cfgOn.options.safeOptions.safeProtocols).toEqual({
      http: true,
      https: true,
      mailto: true,
      file: true,
      javascript: false,
      data: false,
    });
    expect(cfgOn.tex.tags).toBe("all");
    expect(cfgOff.tex.tags).toBe("none");
    expect(cfgOn.svg.linebreaks.inline).toBe(false);
  });

  it("keeps autoNumber locked to loaded MathJax tags mode across live toggles", async () => {
    vi.resetModules();
    const math = await import("../src/math");

    const texReset = vi.fn();
    let counter = 0;
    const origAppend = document.head.append.bind(document.head);
    const appendSpy = vi.spyOn(document.head, "append").mockImplementation((...nodes) => {
      origAppend(...nodes);
      const script = nodes.find((n): n is HTMLScriptElement => n instanceof HTMLScriptElement);
      if (script && script.src.includes("tex-svg.js")) {
        const fakeMj = {
          texReset: (start = 0) => {
            texReset(start);
            counter = start;
          },
          getMetricsFor: () => ({}),
          tex2svgPromise: async (tex: string) => {
            counter += 1;
            const el = document.createElement("mjx-container");
            el.setAttribute("data-tex", tex);
            el.setAttribute("data-eq", String(counter));
            return el;
          },
          startup: {
            promise: Promise.resolve(),
            defaultReady: () => {},
            document: {
              addStyleSheet: () => {},
              removeRenderAction: () => {},
              addRenderAction: () => {},
            },
            input: [{ parseOptions: { tags: { get counter() { return counter; }, allLabels: {} } } }],
          },
          _: {},
        };
        window.MathJax = fakeMj;
        script.onload?.(new Event("load"));
      }
    });

    try {
      math.setMathOptions({ autoNumber: true });
      expect(math.effectiveAutoNumber()).toBe(true);

      const first = await math.renderTex("a = 1", true, 1);
      expect(first.node.getAttribute("data-eq")).toBe("1");
      expect(texReset).toHaveBeenLastCalledWith(0);

      // Toggle true -> false -> true after MathJax loaded: effectiveAutoNumber stays true
      // and texReset still resets before rendering a different formula (no climbing counter).
      math.setMathOptions({ autoNumber: false });
      expect(math.effectiveAutoNumber()).toBe(true);
      const second = await math.renderTex("b = 2", true, 1);
      expect(second.node.getAttribute("data-eq")).toBe("1");
      expect(texReset).toHaveBeenLastCalledWith(0);

      math.setMathOptions({ autoNumber: true });
      expect(math.effectiveAutoNumber()).toBe(true);
      const third = await math.renderTex("c = 3", true, 1);
      expect(third.node.getAttribute("data-eq")).toBe("1");
      expect(texReset).toHaveBeenLastCalledWith(0);
    } finally {
      appendSpy.mockRestore();
      delete window.MathJax;
    }
  });
});
