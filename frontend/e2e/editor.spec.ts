import { expect, type Page, test } from "@playwright/test";

interface JotterTestApi {
  getCanonicalSource(): Promise<string>;
  getMarkdown(): string;
  setReadOnly(on: boolean): void;
  execCommand(id: string): boolean;
  getSelection(): { from: number; to: number; head: number; text: string };
}

declare global {
  interface Window {
    __jotter?: JotterTestApi;
  }
}

async function waitForSelectionChange(page: Page, action: () => Promise<void>) {
  const armed = page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        const done = () => {
          document.removeEventListener("selectionchange", done);
          resolve();
        };
        document.addEventListener("selectionchange", done, { once: true });
        setTimeout(() => {
          document.removeEventListener("selectionchange", done);
          resolve();
        }, 250);
      }),
  );
  await action();
  await armed;
  await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => r())));
}

async function setupEditor(page: Page, errors: string[]) {
  page.on("pageerror", (err) => errors.push(err.message));
  await page.goto("/");
  await page.waitForSelector("#write.ProseMirror");
  await page.waitForFunction(() => Boolean(window.__jotter));
  await page.locator("#write").click();
}

test.describe("Typora 1 ProseMirror WYSIWYG editor", () => {
  test("inline_markers_hide_outside_caret_and_reveal_inside", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    await page.keyboard.type("**bold** plain");
    const strong = page.locator("#write strong", { hasText: "bold" });
    await expect(strong).toBeVisible();
    // Caret is outside `**bold**` (after " plain"), so markers are hidden.
    await expect(page.locator("#write .md-meta")).toHaveCount(0);

    // Move caret inside `bold` via ArrowLeft across " plain" and the end of `bold`.
    for (let i = 0; i < 8; i++) {
      await waitForSelectionChange(page, () => page.keyboard.press("ArrowLeft"));
    }
    await expect(page.locator("#write .md-meta.md-before")).toHaveText("**");
    await expect(page.locator("#write .md-meta.md-after")).toHaveText("**");

    // Leave `**bold**` back to end of paragraph -> markers hide again.
    await waitForSelectionChange(page, () => page.keyboard.press("End"));
    await expect(page.locator("#write .md-meta")).toHaveCount(0);
    expect(errors).toEqual([]);
  });

  test("block_shortcuts_and_input_rules", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    // `# ` heading rule + Control+1..6
    await page.keyboard.type("# Heading One");
    await expect(page.locator("#write h1")).toHaveText("Heading One");

    await page.keyboard.press("Control+2");
    await expect(page.locator("#write h2")).toHaveText("Heading One");
    await page.keyboard.press("Control+6");
    await expect(page.locator("#write h6")).toHaveText("Heading One");
    await page.keyboard.press("Control+1");
    await expect(page.locator("#write h1")).toHaveText("Heading One");

    // `> ` quote rule
    await page.keyboard.press("Enter");
    await page.keyboard.type("> Quoted text");
    await expect(page.locator("#write blockquote p")).toHaveText("Quoted text");

    // Exit quote into paragraph
    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");

    // `- [ ] ` task item rule -> `ul.task-list > li.task-list-item` with clickable checkbox
    await page.keyboard.type("- [ ] Ship feature");
    const taskList = page.locator("#write ul.task-list");
    await expect(taskList).toHaveCount(1);
    const taskItem = taskList.locator("li.task-list-item");
    await expect(taskItem).toHaveCount(1);
    await expect(taskItem).toHaveClass(/task-list-not-done/);
    await taskItem.locator('input[type="checkbox"]').click();
    await expect(taskItem).toHaveClass(/task-list-done/);

    // Control+B / Control+I / Control+E + undo/redo
    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");
    await page.keyboard.press("Control+b");
    await page.keyboard.type("B");
    await page.keyboard.press("Control+b");
    await page.keyboard.press("Control+i");
    await page.keyboard.type("I");
    await page.keyboard.press("Control+i");
    await page.keyboard.press("Control+e");
    await page.keyboard.type("C");
    await page.keyboard.press("Control+e");

    await expect(page.locator("#write strong")).toHaveText("B");
    await expect(page.locator("#write em")).toHaveText("I");
    await expect(page.locator("#write code")).toHaveText("C");

    // Undo and redo
    await page.keyboard.press("Control+z");
    await expect(page.locator("#write code")).toHaveCount(0);
    await page.keyboard.press("Control+y");
    await expect(page.locator("#write code")).toHaveText("C");

    expect(errors).toEqual([]);
  });

  test("table_navigation_and_editing", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    // Insert 2x2 table via input rule (`| H1 | H2 |` + Enter)
    await page.keyboard.type("| Name | Role |");
    await page.keyboard.press("Enter");
    await expect(page.locator("#write table.md-table")).toHaveCount(1);

    // Cursor lands in first body cell (row 1, col 0)
    await page.keyboard.type("Ada");
    await waitForSelectionChange(page, () => page.keyboard.press("Tab"));
    await page.keyboard.type("Engineer");

    // Shift+Tab navigates back to previous cell
    await waitForSelectionChange(page, () => page.keyboard.press("Shift+Tab"));
    await expect(page.locator("#write tbody td").nth(0)).toHaveText("Ada");

    // Add row below and add column after
    await page.keyboard.press("Control+Enter");
    await page.keyboard.type("Grace");
    await waitForSelectionChange(page, () => page.keyboard.press("Tab"));
    await page.keyboard.type("Admiral");

    await page.evaluate(() => window.__jotter!.execCommand("table-col-after"));
    await expect(page.locator("#write thead th")).toHaveCount(3);
    await expect(page.locator("#write tbody tr")).toHaveCount(2);

    // Verify serialized GFM pipe table via Source Mode (`Control+/`)
    await page.keyboard.press("Control+/");
    await expect(page.locator("#typora-source .CodeMirror")).toBeVisible();
    const sourceText = await page.evaluate(
      () => (document.querySelector("#typora-source .CodeMirror") as unknown as { CodeMirror: { getValue(): string } }).CodeMirror.getValue(),
    );
    expect(sourceText).toMatch(/\| *Name *\| *Role *\|/);
    expect(sourceText).toMatch(/\| *---/);
    expect(sourceText).toContain("Ada");
    expect(sourceText).toContain("Grace");

    expect(errors).toEqual([]);
  });

  test("source_mode_toggle_preserves_canonical_bytes", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    await page.keyboard.type("# Source Test");
    await page.keyboard.press("Enter");
    await page.keyboard.type("Initial body");

    // Toggle into source mode with Control+/
    await page.keyboard.press("Control+/");
    await expect(page.locator("body")).toHaveClass(/typora-sourceview-on/);
    await expect(page.locator("#typora-source .CodeMirror")).toBeVisible();
    await expect(page.locator("#write")).toBeHidden();

    // Edit directly in CodeMirror 5 with canonical extra spacing / exact line format
    const canonical = "# Source Test\n\nInitial body\n\nAdded in source\n";
    await page.evaluate((text) => {
      const cm = (document.querySelector("#typora-source .CodeMirror") as unknown as { CodeMirror: { setValue(v: string): void } }).CodeMirror;
      cm.setValue(text);
    }, canonical);

    // Toggle back to WYSIWYG with footer button `</>`
    await page.locator("#toggle-sourceview-btn").click();
    await expect(page.locator("body")).not.toHaveClass(/typora-sourceview-on/);
    await expect(page.locator("#write")).toBeVisible();
    await expect(page.locator("#write p", { hasText: "Added in source" })).toBeVisible();

    const stored = await page.evaluate(() => window.__jotter!.getCanonicalSource());
    expect(stored).toBe(canonical);

    // Toggle back into source mode WITHOUT editing in WYSIWYG -> canonical bytes preserved verbatim
    await page.keyboard.press("Control+/");
    await expect(page.locator("#typora-source .CodeMirror")).toBeVisible();
    const roundTripped = await page.evaluate(
      () => (document.querySelector("#typora-source .CodeMirror") as unknown as { CodeMirror: { getValue(): string } }).CodeMirror.getValue(),
    );
    expect(roundTripped).toBe(canonical);

    expect(errors).toEqual([]);
  });

  test("cdp_ime_composition_and_zwj_emoji_navigation", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    const cdp = await page.context().newCDPSession(page);

    // Type `**boldx**`, move left before `x` and delete `x` so caret sits at `bold|` inside `**bold**`.
    await page.keyboard.type("**boldx**");
    await waitForSelectionChange(page, () => page.keyboard.press("ArrowLeft"));
    await page.keyboard.press("Delete");
    await expect(page.locator("#write strong")).toHaveText("bold");
    await expect(page.locator("#write .md-meta.md-before")).toHaveText("**");
    await expect(page.locator("#write .md-meta.md-after")).toHaveText("**");

    // Compose IME input ("nihao" -> "你好") inside `**bold**`
    await cdp.send("Input.imeSetComposition", { text: "nihao", selectionStart: 5, selectionEnd: 5 });
    await cdp.send("Input.insertText", { text: "你好" });
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => r())));

    await expect(page.locator("#write strong")).toHaveText("bold你好");
    const mdAfterIme = await page.evaluate(() => window.__jotter!.getMarkdown());
    expect(mdAfterIme).toContain("**bold你好**");
    expect(mdAfterIme).not.toContain("nihao");
    expect(mdAfterIme).not.toContain("你好你好");

    // Insert ZWJ emoji sequence `a👨‍👩‍👧‍👦b` on a new paragraph
    await page.keyboard.press("End");
    await page.keyboard.press("Enter");
    const zwj = "👨‍👩‍👧‍👦";
    await cdp.send("Input.insertText", { text: `a${zwj}b` });
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => r())));

    const endSel = await page.evaluate(() => window.__jotter!.getSelection());
    const afterB = endSel.head;

    // ArrowLeft over `b`
    await waitForSelectionChange(page, () => page.keyboard.press("ArrowLeft"));
    const afterEmoji = (await page.evaluate(() => window.__jotter!.getSelection())).head;
    expect(afterB - afterEmoji).toBe(1);

    // ArrowLeft over entire ZWJ emoji cluster (`zwj.length` UTF-16 code units)
    await waitForSelectionChange(page, () => page.keyboard.press("ArrowLeft"));
    const afterA = (await page.evaluate(() => window.__jotter!.getSelection())).head;
    expect(afterEmoji - afterA).toBe(zwj.length);

    // ArrowRight back over entire ZWJ emoji cluster
    await waitForSelectionChange(page, () => page.keyboard.press("ArrowRight"));
    const backAfterEmoji = (await page.evaluate(() => window.__jotter!.getSelection())).head;
    expect(backAfterEmoji).toBe(afterEmoji);

    expect(errors).toEqual([]);
  });

  test("find_replace_focus_typewriter_and_readonly", async ({ page }) => {
    const errors: string[] = [];
    await setupEditor(page, errors);

    await page.keyboard.type("alpha beta alpha gamma");

    // Control+F opens search panel painted above #write and highlights matches
    await page.keyboard.press("Control+f");
    const panel = page.locator("#md-searchpanel");
    await expect(panel).toBeVisible();
    await page.locator("#search-panel-input").fill("alpha");
    await expect(page.locator("#write .md-search-hit")).toHaveCount(2);
    await expect(page.locator("#search-panel-status")).toHaveText("1 / 2");

    // Check panel z-index paints above #write
    const above = await page.evaluate(() => {
      const p = document.querySelector("#md-searchpanel")!;
      const z = Number.parseInt(getComputedStyle(p).zIndex || "0", 10);
      const rect = p.getBoundingClientRect();
      const top = document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2);
      return z > 0 && p.contains(top);
    });
    expect(above).toBe(true);

    // Close find panel with Escape
    await page.keyboard.press("Escape");
    await expect(panel).toBeHidden();

    // Focus Mode (F8) adds .on-focus-mode
    await page.keyboard.press("F8");
    await expect(page.locator("body")).toHaveClass(/on-focus-mode/);

    // Typewriter Mode (F9) adds .ty-on-typewriter-mode and centers active block
    for (let i = 0; i < 30; i++) {
      await page.keyboard.press("Enter");
      await page.keyboard.type(`Line ${i}`);
    }
    await page.keyboard.press("F9");
    await expect(page.locator("body")).toHaveClass(/ty-on-typewriter-mode/);
    await page.evaluate(() => new Promise<void>((r) => requestAnimationFrame(() => r())));

    const centered = await page.evaluate(() => {
      const content = document.querySelector("content")!;
      const active = document.querySelector("#write .md-focus")!;
      const cRect = content.getBoundingClientRect();
      const aRect = active.getBoundingClientRect();
      const cMid = cRect.top + cRect.height / 2;
      const aMid = aRect.top + aRect.height / 2;
      return Math.abs(cMid - aMid) < cRect.height * 0.25;
    });
    expect(centered).toBe(true);

    // Read-Only blocks edits
    const beforeRo = await page.locator("#write").innerText();
    await page.evaluate(() => window.__jotter!.setReadOnly(true));
    await page.locator("#write").click();
    await page.keyboard.type("SHOULD_NOT_APPEAR");
    const afterRo = await page.locator("#write").innerText();
    expect(afterRo).toBe(beforeRo);

    expect(errors).toEqual([]);
  });
});
