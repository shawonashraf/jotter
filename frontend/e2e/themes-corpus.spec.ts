import fs from "node:fs";
import path from "node:path";
import { expect, type Page, test } from "@playwright/test";

interface ThemeManifest {
  name: string;
  source: "custom-protocol" | "builtin";
  themeCssUrl: string | null;
  baseUserCssUrl: string | null;
  themeUserCssUrl: string | null;
  stylesheets: string[];
  appearance: "Light" | "Dark" | "Auto";
}

interface JotterTestApi {
  applyThemeManifest(manifest: ThemeManifest): Promise<string>;
  getMarkdown(): string;
  execCommand(id: string): boolean;
}

declare global {
  interface Window {
    __jotter?: JotterTestApi;
  }
}

const DEFAULT_CORPUS_DIR = "C:\\Users\\Shawon\\Projects\\typora-rust-spikes\\spikes\\002-theme-compat\\staged-themes";
const REPORT_PATH = path.resolve(process.cwd(), "..", "docs", "evidence", "theme-corpus-report.json");
const THEME_ORIGIN = "http://jotter-theme.localhost";
const APP_ORIGIN = "http://127.0.0.1:1420";

const TARGET_THEMES: { name: string; candidates: string[] }[] = [
  { name: "github", candidates: ["github.css"] },
  { name: "night", candidates: ["night.css"] },
  { name: "newsprint", candidates: ["newsprint.css"] },
  { name: "pixyll", candidates: ["pixyll.css"] },
  { name: "whitey", candidates: ["whitey.css"] },
  { name: "solarized-light", candidates: ["solarized-light.css", "solarized.css"] },
  { name: "solarized-dark", candidates: ["solarized-dark.css"] },
  { name: "dropbox", candidates: ["dropbox.css"] },
  { name: "han", candidates: ["han.css"] },
  { name: "barfi", candidates: ["barfi.css"] },
  { name: "formal-light-pro", candidates: ["formal-light-pro.css"] },
  { name: "formal-dark-pro", candidates: ["formal-dark-pro.css"] },
];

const MIME_TYPES: Record<string, string> = {
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".jpeg": "image/jpeg",
  ".gif": "image/gif",
  ".webp": "image/webp",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
  ".ttf": "font/ttf",
  ".otf": "font/otf",
  ".eot": "application/vnd.ms-fontobject",
};

const FIXTURE_MARKDOWN = [
  "# Heading One",
  "",
  "## Heading Two",
  "",
  "### Heading Three",
  "",
  "A paragraph with **bold**, *italic*, `inline code`, and a [link](https://example.invalid).",
  "",
  "> A blockquote line for theme contrast checks.",
  "",
  "- Bullet item one",
  "- Bullet item two",
  "",
  "1. Ordered item one",
  "2. Ordered item two",
  "",
  "- [x] Completed task",
  "- [ ] Open task",
  "",
  "```js",
  "function greet(name) {",
  "  return `hello ${name}`;",
  "}",
  "```",
  "",
  "| Column A | Column B |",
  "| --- | --- |",
  "| Alpha | Beta |",
  "| Gamma | Delta |",
  "",
  "$$",
  "E = mc^2",
  "$$",
  "",
  "```mermaid",
  "graph TD;",
  "  A-->B;",
  "```",
  "",
  "---",
  "",
].join("\n");

interface ResolvedTheme {
  name: string;
  cssFile: string;
  rootDir: string;
  sourceGroup: "staged-themes" | "typora-runtime-themes";
  fullPath: string;
  bytes: number;
}

function resolveCorpusThemes(): ResolvedTheme[] {
  const corpusDir = process.env.JOTTER_THEME_CORPUS_DIR || DEFAULT_CORPUS_DIR;
  const typoraDir = process.env.JOTTER_TYPORA_THEMES_DIR?.trim() ?? "";
  const roots: { dir: string; sourceGroup: "staged-themes" | "typora-runtime-themes" }[] = [];
  if (fs.existsSync(corpusDir)) {
    roots.push({ dir: path.resolve(corpusDir), sourceGroup: "staged-themes" });
  }
  if (typoraDir && fs.existsSync(typoraDir) && path.resolve(typoraDir) !== path.resolve(corpusDir)) {
    roots.push({ dir: path.resolve(typoraDir), sourceGroup: "typora-runtime-themes" });
  }

  const resolved: ResolvedTheme[] = [];
  for (const target of TARGET_THEMES) {
    let found: ResolvedTheme | null = null;
    for (const root of roots) {
      for (const candidate of target.candidates) {
        const fullPath = path.join(root.dir, candidate);
        if (fs.existsSync(fullPath) && fs.statSync(fullPath).isFile()) {
          found = {
            name: target.name,
            cssFile: candidate,
            rootDir: root.dir,
            sourceGroup: root.sourceGroup,
            fullPath,
            bytes: fs.statSync(fullPath).size,
          };
          break;
        }
      }
      if (found) break;
    }
    if (found) resolved.push(found);
  }
  return resolved;
}

function resolveSafeFile(rootDir: string, urlPath: string): string | null {
  let decoded: string;
  try {
    decoded = decodeURIComponent(urlPath);
  } catch {
    return null;
  }
  const rel = decoded.replace(/^\/+/, "");
  if (!rel || rel.includes("\0")) return null;
  const resolvedRoot = path.resolve(rootDir);
  const candidate = path.resolve(resolvedRoot, rel);
  if (candidate !== resolvedRoot && !candidate.startsWith(resolvedRoot + path.sep)) {
    return null;
  }
  if (!fs.existsSync(candidate) || !fs.statSync(candidate).isFile()) return null;
  return candidate;
}

function mimeFor(filePath: string): string {
  return MIME_TYPES[path.extname(filePath).toLowerCase()] ?? "application/octet-stream";
}

async function waitForStylesheetsAndFrames(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const links = [
      document.getElementById("theme-css"),
      document.getElementById("theme-base-user-css"),
      document.getElementById("theme-user-css"),
    ].filter((el): el is HTMLLinkElement => el instanceof HTMLLinkElement);
    await Promise.all(
      links.map((link) => {
        if (link.sheet) return Promise.resolve();
        return new Promise<void>((resolve) => {
          link.addEventListener("load", () => resolve(), { once: true });
          link.addEventListener("error", () => resolve(), { once: true });
        });
      }),
    );
    await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
  });
}

async function loadFixtureViaSourceMode(page: Page, markdown: string): Promise<void> {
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
  await expect(page.locator("#write h1")).toHaveText("Heading One");
}

test.describe("Unmodified Typora 1 theme cascade and 12-theme corpus audit", () => {
  test("applies_typora1_cascade_order_without_rewriting_css", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (err) => errors.push(err.message));

    const syntheticFiles: Record<string, string> = {
      "/test-theme.css": [
        "/* synthetic base theme */",
        "body { background-color: rgb(250, 240, 230); color: rgb(20, 30, 40); }",
        "#write { font-family: Georgia, serif; }",
        "#write p { letter-spacing: 0px; }",
        "#typora-sidebar { background-color: rgb(220, 210, 200); }",
      ].join("\n"),
      "/base.user.css": [
        "/* synthetic base user override */",
        "body { color: rgb(11, 22, 33); }",
        "#write p { letter-spacing: 1px; }",
      ].join("\n"),
      "/test-theme.user.css": [
        "/* synthetic theme user override */",
        "body { background-color: rgb(10, 20, 30); }",
        "#write p { letter-spacing: 3px; }",
      ].join("\n"),
      "/plain-theme.css": "body { background-color: rgb(245, 245, 245); }",
    };

    const servedUrls: string[] = [];
    await page.route(`${THEME_ORIGIN}/**`, async (route) => {
      const url = new URL(route.request().url());
      const body = syntheticFiles[url.pathname];
      if (body === undefined) {
        await route.fulfill({ status: 404, contentType: "text/plain", body: "not found" });
        return;
      }
      servedUrls.push(url.pathname);
      await route.fulfill({
        status: 200,
        headers: {
          "Access-Control-Allow-Origin": "*",
          "Content-Type": "text/css; charset=utf-8",
          "Cache-Control": "no-store",
        },
        body,
      });
    });

    await page.goto("/");
    await page.waitForSelector("#write.ProseMirror");
    await page.waitForFunction(() => Boolean(window.__jotter));
    await page.locator("#write").click();
    await page.keyboard.type("Cascade probe paragraph");

    await page.evaluate(async () => {
      await window.__jotter!.applyThemeManifest({
        name: "test-theme",
        source: "custom-protocol",
        themeCssUrl: "http://jotter-theme.localhost/test-theme.css",
        baseUserCssUrl: "http://jotter-theme.localhost/base.user.css",
        themeUserCssUrl: "http://jotter-theme.localhost/test-theme.user.css",
        stylesheets: [
          "http://jotter-theme.localhost/test-theme.css",
          "http://jotter-theme.localhost/base.user.css",
          "http://jotter-theme.localhost/test-theme.user.css",
        ],
        appearance: "Light",
      });
    });
    await waitForStylesheetsAndFrames(page);

    const cascadeInfo = await page.evaluate(() => {
      const headChildren = [...document.head.children];
      const baseIndex = headChildren.findIndex((el) => {
        if (el.tagName === "STYLE" && (el.getAttribute("data-vite-dev-id") ?? "").includes("base.css")) {
          return true;
        }
        if (el.tagName === "LINK" && el.getAttribute("rel") === "stylesheet") {
          const href = el.getAttribute("href") ?? "";
          return href.includes("base.css") || href.includes("/assets/main-");
        }
        return false;
      });
      const themeLinks = [...document.head.querySelectorAll('link[rel="stylesheet"]')].filter((el) =>
        ["theme-css", "theme-base-user-css", "theme-user-css"].includes(el.id),
      );
      const themeIndices = themeLinks.map((el) => headChildren.indexOf(el));

      const inlineStyles = [...document.querySelectorAll("style")].map((el) => ({
        id: el.id,
        viteDevId: el.getAttribute("data-vite-dev-id"),
        text: el.textContent ?? "",
      }));

      const nonViteThemeInlineStyles = inlineStyles.filter(
        (s) =>
          !s.viteDevId &&
          (s.text.includes("synthetic base theme") ||
            s.text.includes("synthetic base user override") ||
            s.text.includes("synthetic theme user override") ||
            s.id.includes("theme")),
      );

      const p = document.querySelector("#write p")!;
      const body = document.body;
      const write = document.querySelector("#write")!;
      const sidebar = document.querySelector("#typora-sidebar")!;
      return {
        baseIndex,
        themeIds: themeLinks.map((el) => el.id),
        themeHrefs: themeLinks.map((el) => el.getAttribute("href")),
        themeIndices,
        nonViteThemeInlineStyles,
        computed: {
          bodyBg: getComputedStyle(body).backgroundColor,
          bodyColor: getComputedStyle(body).color,
          writeFont: getComputedStyle(write).fontFamily,
          paragraphLetterSpacing: getComputedStyle(p).letterSpacing,
          sidebarBg: getComputedStyle(sidebar).backgroundColor,
        },
        bodyDatasetTheme: document.body.dataset.theme,
      };
    });

    expect(cascadeInfo.baseIndex).toBeGreaterThanOrEqual(0);
    expect(cascadeInfo.themeIds).toEqual(["theme-css", "theme-base-user-css", "theme-user-css"]);
    expect(cascadeInfo.themeIndices[0]).toBeGreaterThan(cascadeInfo.baseIndex);
    expect(cascadeInfo.themeIndices[1]).toBeGreaterThan(cascadeInfo.themeIndices[0]);
    expect(cascadeInfo.themeIndices[2]).toBeGreaterThan(cascadeInfo.themeIndices[1]);
    expect(cascadeInfo.nonViteThemeInlineStyles).toEqual([]);
    expect(servedUrls).toEqual(["/test-theme.css", "/base.user.css", "/test-theme.user.css"]);
    expect(cascadeInfo.bodyDatasetTheme).toBe("test-theme");

    // Precedence: `{theme}.user.css` > `base.user.css` > `{theme}.css`.
    expect(cascadeInfo.computed.bodyBg).toBe("rgb(10, 20, 30)");
    expect(cascadeInfo.computed.bodyColor).toBe("rgb(11, 22, 33)");
    expect(cascadeInfo.computed.writeFont).toContain("Georgia");
    expect(cascadeInfo.computed.paragraphLetterSpacing).toBe("3px");
    expect(cascadeInfo.computed.sidebarBg).toBe("rgb(220, 210, 200)");

    // Switching to a theme without user CSS removes the old user `<link>` tags cleanly.
    await page.evaluate(async () => {
      await window.__jotter!.applyThemeManifest({
        name: "plain-theme",
        source: "custom-protocol",
        themeCssUrl: "http://jotter-theme.localhost/plain-theme.css",
        baseUserCssUrl: null,
        themeUserCssUrl: null,
        stylesheets: ["http://jotter-theme.localhost/plain-theme.css"],
        appearance: "Light",
      });
    });
    await waitForStylesheetsAndFrames(page);
    await expect(page.locator("#theme-css")).toHaveCount(1);
    await expect(page.locator("#theme-base-user-css")).toHaveCount(0);
    await expect(page.locator("#theme-user-css")).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => getComputedStyle(document.body).backgroundColor)).toBe(
      "rgb(245, 245, 245)",
    );
    expect(errors).toEqual([]);
  });

  test("audits_12_theme_corpus_individually", async ({ browser }) => {
    test.setTimeout(180_000);
    const themes = resolveCorpusThemes();
    test.skip(themes.length === 0, "No Typora 1 theme corpus directory found.");

    const dprs = [1, 1.5, 2];
    const perThemeMap = new Map<
      string,
      {
        theme: string;
        cssFile: string;
        sourceGroup: "staged-themes" | "typora-runtime-themes";
        bytes: number;
        status: "pass" | "fail";
        checks: {
          dpr: number;
          viewport: { width: number; height: number };
          httpStatus: number | null;
          stylesheetLoaded: boolean;
          inlineRewrittenStyleCount: number;
          styles: Record<string, string>;
          sourceModeStyles: {
            headerColor: string | null;
            cursorColor: string | null;
            cursorBorderLeftColor: string | null;
            cmBg: string | null;
            cmColor: string | null;
          };
          horizontalOverflow: {
            document: boolean;
            content: boolean;
            docScrollWidth: number;
            docClientWidth: number;
            contentScrollWidth: number;
            contentClientWidth: number;
          };
          blockedRemoteRequests: string[];
          missingLocalAssets: string[];
          pageErrors: string[];
          issues: string[];
        }[];
      }
    >();

    for (const t of themes) {
      perThemeMap.set(t.name, {
        theme: t.name,
        cssFile: t.cssFile,
        sourceGroup: t.sourceGroup,
        bytes: t.bytes,
        status: "pass",
        checks: [],
      });
    }

    for (const dpr of dprs) {
      const context = await browser.newContext({
        viewport: { width: 1200, height: 900 },
        deviceScaleFactor: dpr,
      });
      const page = await context.newPage();

      let activeTheme: ResolvedTheme | null = null;
      let activeHttpStatus: number | null = null;
      let activeBlocked: string[] = [];
      let activeMissingAssets: string[] = [];
      let activeErrors: string[] = [];

      page.on("pageerror", (err) => {
        activeErrors.push(err.message);
      });

      await page.route("**/*", async (route) => {
        const rawUrl = route.request().url();
        if (rawUrl.startsWith("data:") || rawUrl.startsWith("blob:") || rawUrl.startsWith("about:")) {
          await route.continue();
          return;
        }
        if (rawUrl.startsWith(APP_ORIGIN)) {
          await route.continue();
          return;
        }
        if (rawUrl.startsWith(THEME_ORIGIN)) {
          if (!activeTheme) {
            await route.fulfill({ status: 404, body: "no active theme" });
            return;
          }
          const parsed = new URL(rawUrl);
          const filePath = resolveSafeFile(activeTheme.rootDir, parsed.pathname);
          if (!filePath) {
            activeMissingAssets.push(parsed.pathname);
            await route.fulfill({
              status: 404,
              headers: { "Access-Control-Allow-Origin": "*" },
              contentType: "text/plain",
              body: "not found",
            });
            return;
          }
          const data = fs.readFileSync(filePath);
          if (parsed.pathname === `/${activeTheme.cssFile}`) {
            activeHttpStatus = 200;
          }
          await route.fulfill({
            status: 200,
            headers: {
              "Access-Control-Allow-Origin": "*",
              "Content-Type": mimeFor(filePath),
              "Cache-Control": "no-store",
            },
            body: data,
          });
          return;
        }
        // Block remote requests (e.g., Google Fonts in Barfi) and record them.
        activeBlocked.push(rawUrl);
        await route.abort("blockedbyclient");
      });

      await page.goto(APP_ORIGIN);
      await page.waitForSelector("#write.ProseMirror");
      await page.waitForFunction(() => Boolean(window.__jotter));
      await loadFixtureViaSourceMode(page, FIXTURE_MARKDOWN);
      await expect(page.locator("#write .md-math-block .md-math-container > mjx-container > svg")).toHaveCount(1, { timeout: 15_000 });
      await expect(page.locator("#write .md-diagram-panel svg")).toHaveCount(1, { timeout: 15_000 });

      for (const theme of themes) {
        activeTheme = theme;
        activeHttpStatus = null;
        activeBlocked = [];
        activeMissingAssets = [];
        activeErrors = [];

        const encoded = encodeURIComponent(theme.cssFile);
        await page.evaluate(
          async ({ name, cssUrl }) => {
            await window.__jotter!.applyThemeManifest({
              name,
              source: "custom-protocol",
              themeCssUrl: cssUrl,
              baseUserCssUrl: null,
              themeUserCssUrl: null,
              stylesheets: [cssUrl],
              appearance: "Light",
            });
          },
          { name: theme.name, cssUrl: `${THEME_ORIGIN}/${encoded}` },
        );
        await waitForStylesheetsAndFrames(page);
        // Allow fonts/sub-imports/remote requests to fire and settle.
        await page.waitForTimeout(150);

        // Ensure sidebar is open so `#typora-sidebar` is rendered in view when measuring.
        const sidebarOpen = await page.evaluate(() => document.body.classList.contains("pin-outline"));
        if (!sidebarOpen) {
          await page.keyboard.press("Control+Shift+L");
          await page.waitForTimeout(100);
        }

        const wysiwygData = await page.evaluate(() => {
          const link = document.getElementById("theme-css") as HTMLLinkElement | null;
          const inlineRewrittenStyleCount = [...document.querySelectorAll("style")].filter(
            (el) => !el.hasAttribute("data-vite-dev-id") && el.id.includes("theme"),
          ).length;

          const body = getComputedStyle(document.body);
          const write = getComputedStyle(document.querySelector("#write")!);
          const h1 = getComputedStyle(document.querySelector("#write h1")!);
          const p = getComputedStyle(document.querySelector("#write p")!);
          const blockquote = getComputedStyle(document.querySelector("#write blockquote")!);
          const fence = getComputedStyle(document.querySelector("#write pre.md-fences")!);
          const sidebar = getComputedStyle(document.querySelector("#typora-sidebar")!);
          const contentEl = document.querySelector("content")!;
          const docEl = document.documentElement;

          return {
            stylesheetLoaded: Boolean(link?.sheet),
            inlineRewrittenStyleCount,
            styles: {
              bodyBg: body.backgroundColor,
              bodyColor: body.color,
              writeBg: write.backgroundColor,
              writeColor: write.color,
              writeFont: write.fontFamily,
              writeFontSize: write.fontSize,
              h1Color: h1.color,
              h1Font: h1.fontFamily,
              pColor: p.color,
              blockquoteBorderLeft: blockquote.borderLeftColor,
              fenceBg: fence.backgroundColor,
              sidebarBg: sidebar.backgroundColor,
            },
            horizontalOverflow: {
              document: docEl.scrollWidth > docEl.clientWidth + 1,
              content: contentEl.scrollWidth > contentEl.clientWidth + 1,
              docScrollWidth: docEl.scrollWidth,
              docClientWidth: docEl.clientWidth,
              contentScrollWidth: contentEl.scrollWidth,
              contentClientWidth: contentEl.clientWidth,
            },
          };
        });

        // Toggle into Source Mode to measure `.CodeMirror` heading and cursor colors.
        await page.keyboard.press("Control+/");
        await expect(page.locator("#typora-source .CodeMirror")).toBeVisible();
        await page.waitForTimeout(100);
        const sourceModeStyles = await page.evaluate(() => {
          const cm = document.querySelector("#typora-source .CodeMirror");
          const header = document.querySelector("#typora-source .CodeMirror .cm-header");
          const cursor = document.querySelector("#typora-source .CodeMirror .CodeMirror-cursor");
          return {
            headerColor: header ? getComputedStyle(header).color : null,
            cursorColor: cursor ? getComputedStyle(cursor).color : null,
            cursorBorderLeftColor: cursor ? getComputedStyle(cursor).borderLeftColor : null,
            cmBg: cm ? getComputedStyle(cm).backgroundColor : null,
            cmColor: cm ? getComputedStyle(cm).color : null,
          };
        });
        await page.keyboard.press("Control+/");
        await expect(page.locator("#write")).toBeVisible();

        const issues: string[] = [];
        if (activeHttpStatus !== 200) issues.push(`theme CSS HTTP status ${activeHttpStatus}`);
        if (!wysiwygData.stylesheetLoaded) issues.push("#theme-css sheet failed to load");
        if (wysiwygData.inlineRewrittenStyleCount > 0) {
          issues.push(`unexpected inline theme <style> count: ${wysiwygData.inlineRewrittenStyleCount}`);
        }
        if (activeErrors.length > 0) issues.push(`page errors: ${activeErrors.join("; ")}`);
        if (wysiwygData.horizontalOverflow.document) {
          issues.push(
            `horizontal overflow on document (${wysiwygData.horizontalOverflow.docScrollWidth} > ${wysiwygData.horizontalOverflow.docClientWidth})`,
          );
        }
        if (wysiwygData.horizontalOverflow.content) {
          issues.push(
            `horizontal overflow on content (${wysiwygData.horizontalOverflow.contentScrollWidth} > ${wysiwygData.horizontalOverflow.contentClientWidth})`,
          );
        }
        if (activeMissingAssets.length > 0) {
          issues.push(`missing local assets: ${[...new Set(activeMissingAssets)].join(", ")}`);
        }
        if (theme.name === "pixyll") {
          if (sourceModeStyles.headerColor !== "rgb(66, 139, 202)") {
            issues.push(`pixyll .cm-header color expected rgb(66, 139, 202), got ${sourceModeStyles.headerColor}`);
          }
          if (sourceModeStyles.cursorBorderLeftColor !== "rgb(66, 139, 202)") {
            issues.push(
              `pixyll .CodeMirror-cursor border-left-color expected rgb(66, 139, 202), got ${sourceModeStyles.cursorBorderLeftColor}`,
            );
          }
        }
        if (theme.name === "solarized-dark" && sourceModeStyles.cursorBorderLeftColor === "rgb(0, 0, 0)") {
          issues.push("solarized-dark .CodeMirror-cursor border-left-color must not fall back to black");
        }
        if (theme.name === "barfi" && !activeBlocked.some((u) => u.includes("fonts.googleapis.com"))) {
          issues.push("barfi expected remote Google Fonts request to be blocked and recorded");
        }

        const record = perThemeMap.get(theme.name)!;
        if (issues.length > 0) record.status = "fail";
        record.checks.push({
          dpr,
          viewport: { width: 1200, height: 900 },
          httpStatus: activeHttpStatus,
          stylesheetLoaded: wysiwygData.stylesheetLoaded,
          inlineRewrittenStyleCount: wysiwygData.inlineRewrittenStyleCount,
          styles: wysiwygData.styles,
          sourceModeStyles,
          horizontalOverflow: wysiwygData.horizontalOverflow,
          blockedRemoteRequests: [...new Set(activeBlocked)],
          missingLocalAssets: [...new Set(activeMissingAssets)],
          pageErrors: [...activeErrors],
          issues,
        });
      }

      await context.close();
    }

    const reportThemes = [...perThemeMap.values()];
    const distinctSignatures = new Set(
      reportThemes.map((entry) => {
        const s = entry.checks[0]?.styles;
        return JSON.stringify([s?.bodyBg, s?.writeColor, s?.writeFont, s?.sidebarBg, s?.fenceBg]);
      }),
    );

    const report = {
      generatedAt: new Date().toISOString(),
      viewport: { width: 1200, height: 900 },
      deviceScaleFactors: dprs,
      themeCount: reportThemes.length,
      expectedThemeCount: TARGET_THEMES.length,
      distinctStyleSignatures: distinctSignatures.size,
      note: "Unmodified runtime CSS bytes served via test route simulating jotter-theme://; zero CSS rewriting performed. No theme files are bundled in jotter.",
      themes: reportThemes,
    };

    fs.mkdirSync(path.dirname(REPORT_PATH), { recursive: true });
    fs.writeFileSync(REPORT_PATH, `${JSON.stringify(report, null, 2)}\n`, "utf8");

    const expectedCount = process.env.JOTTER_TYPORA_THEMES_DIR?.trim() ? TARGET_THEMES.length : themes.length;
    expect(reportThemes.length).toBe(expectedCount);
    expect(distinctSignatures.size).toBe(reportThemes.length);

    const failures = reportThemes
      .filter((entry) => entry.status === "fail")
      .map((entry) => ({
        theme: entry.theme,
        issues: entry.checks.flatMap((c) => c.issues.map((i) => `dpr=${c.dpr}: ${i}`)),
      }));
    expect(failures).toEqual([]);
  });
});
