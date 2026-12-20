import { expect, type Page, test } from "@playwright/test";

interface JotterTestApi {
  getCanonicalSource(): Promise<string>;
  getMarkdown(): string;
  setReadOnly(on: boolean): void;
  execCommand(id: string): boolean;
  getSelection(): { from: number; to: number; head: number; text: string };
  setFlavor?(flavor: {
    inlineMath?: boolean;
    highlight?: boolean;
    subscript?: boolean;
    superscript?: boolean;
  }): void;
}

declare global {
  interface Window {
    __jotter?: JotterTestApi;
  }
}

async function setupEditor(page: Page, errors: string[]) {
  page.on("pageerror", (err) => errors.push(err.message));
  await page.goto("/");
  await page.waitForSelector("#write.ProseMirror");
  await page.waitForFunction(() => Boolean(window.__jotter));
}

async function loadViaSourceMode(page: Page, markdown: string) {
  await page.keyboard.press("Control+/");
  await expect(page.locator("#typora-source .CodeMirror")).toBeVisible();
  await page.evaluate((text) => {
    const cm = (
      document.querySelector("#typora-source .CodeMirror") as unknown as {
        CodeMirror: { setValue(v: string): void };
      }
    ).CodeMirror;
    cm.setValue(text);
  }, markdown);
  await page.keyboard.press("Control+/");
  await expect(page.locator("#write")).toBeVisible();
}

test.describe("MathJax 4 LaTeX and diagram rendering", () => {
  test("vendor_mathjax_serves_javascript_on_windows", async ({ page }) => {
    const response = await page.request.get("/vendor/mathjax/tex-svg.js");
    expect(response.status()).toBe(200);
    const contentType = response.headers()["content-type"] ?? "";
    expect(contentType.toLowerCase()).toContain("javascript");
  });

  test("inline_and_display_math_render_svg_and_edit_live", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    // Inline math renders by default when typed live (e.g. `$x$`).
    await page.locator("#write").click();
    await page.keyboard.type("Value $x$ here");
    await expect(
      page.locator("#write .md-inline-math .md-inline-math-container > mjx-container > svg"),
    ).toHaveCount(1, { timeout: 15_000 });

    const markdown = [
      "# Math",
      "",
      "Inline $E = mc^2$ and $\\R^n$.",
      "",
      "$$",
      "\\int_0^1 x^2\\,dx = \\frac{1}{3}",
      "$$",
      "",
    ].join("\n");
    await loadViaSourceMode(page, markdown);

    const inlineSvgs = page.locator("#write .md-inline-math .md-inline-math-container > mjx-container > svg");
    const blockSvg = page.locator("#write .md-math-block .md-math-container > mjx-container > svg");

    await expect(inlineSvgs).toHaveCount(2, { timeout: 15_000 });
    await expect(blockSvg).toHaveCount(1, { timeout: 15_000 });

    const boxes = await page.evaluate(() => {
      const inline = [
        ...document.querySelectorAll("#write .md-inline-math .md-inline-math-container > mjx-container > svg"),
      ].map((el) => {
        const r = el.getBoundingClientRect();
        return { width: r.width, height: r.height };
      });
      const blockEl = document.querySelector("#write .md-math-block .md-math-container > mjx-container > svg");
      const br = blockEl?.getBoundingClientRect();
      return {
        inline,
        block: br ? { width: br.width, height: br.height } : null,
      };
    });

    expect(boxes.inline.length).toBe(2);
    for (const box of boxes.inline) {
      expect(box.width).toBeGreaterThan(0);
      expect(box.height).toBeGreaterThan(0);
    }
    expect(boxes.block).not.toBeNull();
    expect(boxes.block!.width).toBeGreaterThan(0);
    expect(boxes.block!.height).toBeGreaterThan(0);

    const svgBefore = await blockSvg.evaluate((el) => el.outerHTML);

    // Click display math block to open TeX editor, replace formula, and leave block.
    await page.locator("#write .md-math-block .md-math-container").click();
    await expect(page.locator("#write .md-math-block")).toHaveClass(/md-rawblock-on-edit/);
    await expect(
      page.locator("#write .md-math-block .md-mathjax-preview > mjx-container > svg"),
    ).toHaveCount(1, {
      timeout: 15_000,
    });

    await page.keyboard.press("End");
    await page.keyboard.press("Shift+Home");
    await page.keyboard.type("\\sum_{i=1}^n i");

    // Wait for live preview to update, then exit by clicking the heading.
    await page.locator("#write h1").click();
    await expect(page.locator("#write .md-math-block")).not.toHaveClass(/md-rawblock-on-edit/);

    await expect
      .poll(async () => blockSvg.evaluate((el) => el.outerHTML), { timeout: 15_000 })
      .not.toBe(svgBefore);

    const serialized = await page.evaluate(() => window.__jotter!.getMarkdown());
    expect(serialized).toContain("\\sum_{i=1}^n i");
    expect(errors).toEqual([]);
  });

  test("mathjax_ui_safe_blocks_javascript_href", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    await loadViaSourceMode(page, "$$\n\\href{javascript:alert(1)}{click}\n$$\n");

    const block = page.locator("#write .md-math-block");
    await expect(block.locator("mjx-container > svg")).toHaveCount(1, { timeout: 15_000 });

    const unsafeHrefs = await block.evaluate((root) => {
      const hits: string[] = [];
      for (const el of root.querySelectorAll("[href], [*|href]")) {
        const href = el.getAttribute("href") ?? "";
        const xlink =
          el.getAttribute("xlink:href") ??
          el.getAttributeNS("http://www.w3.org/1999/xlink", "href") ??
          "";
        if (/javascript\s*:/i.test(href) || /javascript\s*:/i.test(xlink)) {
          hits.push(href || xlink);
        }
      }
      return hits;
    });

    expect(unsafeHrefs).toEqual([]);
    expect(errors).toEqual([]);
  });

  test("mermaid_diagram_renders_svg_and_supports_click_to_edit", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    await loadViaSourceMode(page, "```mermaid\ngraph TD;\n  A-->B;\n```\n");

    const svg = page.locator("#write .md-diagram-panel svg");
    await expect(svg).toHaveCount(1, { timeout: 15_000 });

    const box = await svg.boundingBox();
    expect(box).not.toBeNull();
    expect(box!.width).toBeGreaterThan(0);
    expect(box!.height).toBeGreaterThan(0);

    // Click diagram panel to open editable fenced source.
    await page.locator("#write .md-diagram-panel").click();
    const fence = page.locator('#write pre.md-fences[lang="mermaid"]');
    await expect(fence).toHaveClass(/md-focus/);
    await expect(fence.locator(".CodeMirror")).toBeVisible();
    await expect(fence.locator(".CodeMirror-code")).toContainText("A-->B");

    expect(errors).toEqual([]);
  });
});
