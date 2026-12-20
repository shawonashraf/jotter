import { Node as PMNode } from "prosemirror-model";
import { EditorState, type Plugin, TextSelection } from "prosemirror-state";
import { type Decoration, type DecorationSet, EditorView } from "prosemirror-view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { activeHeadingIndex, countDoc, outlineEqual, outlineOf } from "../src/chrome/store";
import { alertPlugin } from "../src/editor/alert";
import { createEditor } from "../src/editor/editor";
import { highlightPlugin } from "../src/editor/fence";
import { MathBlockView, mathBlocksIdle, refreshMathBlocks, revealAllMathBlocks } from "../src/editor/mathblock";
import { nodeViews } from "../src/editor/nodeviews";
import { schema } from "../src/editor/schema";
import { searchPlugin, setSearch, stepSearch } from "../src/editor/search";
import { setWhitespace, whitespacePlugin } from "../src/editor/whitespace";
import * as mathMod from "../src/math";

function buildLargeDoc(sections: number): PMNode {
  const blocks: PMNode[] = [];
  for (let i = 0; i < sections; i++) {
    blocks.push(schema.nodes.heading.create({ level: 2 }, schema.text(`Section ${i}`)));
    blocks.push(
      schema.nodes.paragraph.create(
        null,
        schema.text(`Paragraph ${i} with several words for counting and search matching alpha beta.`),
      ),
    );
    if (i % 10 === 0) {
      blocks.push(
        schema.nodes.blockquote.create(
          null,
          schema.nodes.paragraph.create(null, [
            schema.text("[!NOTE]"),
            schema.nodes.soft_break.create(),
            schema.text(`Alert body ${i}`),
          ]),
        ),
      );
    }
  }
  return schema.nodes.doc.create(null, blocks);
}

function pluginDecos<T>(plugin: Plugin<T>, state: EditorState): DecorationSet | null | undefined {
  return plugin.props.decorations?.call(plugin, state) as DecorationSet | null | undefined;
}

describe("large-document performance optimizations", () => {
  const cleanups: (() => void)[] = [];

  afterEach(() => {
    while (cleanups.length) cleanups.pop()!();
    vi.restoreAllMocks();
    document.body.innerHTML = "";
  });

  it("caches alertPlugin decorations incrementally across selection moves and unrelated edits", () => {
    const doc = buildLargeDoc(30);
    const state = EditorState.create({ doc, plugins: [alertPlugin] });
    const getDecos = (s: EditorState) => pluginDecos(alertPlugin, s);

    const initial = getDecos(state);
    expect(initial).toBeTruthy();

    // Move selection inside a plain paragraph (outside any alert marker) -> same DecorationSet object.
    const moved = state.apply(state.tr.setSelection(TextSelection.create(state.doc, 3)));
    expect(getDecos(moved)).toBe(initial);

    // Find the first blockquote position and verify entering [!NOTE] adds md-expand.
    let alertPos = -1;
    moved.doc.forEach((node, pos) => {
      if (alertPos < 0 && node.type.name === "blockquote") alertPos = pos;
    });
    expect(alertPos).toBeGreaterThan(0);

    const insideAlert = moved.apply(moved.tr.setSelection(TextSelection.create(moved.doc, alertPos + 3)));
    const insideDecos = getDecos(insideAlert);
    expect(insideDecos).not.toBe(initial);
    const expanded = insideDecos?.find(alertPos + 2, alertPos + 9).some((d: Decoration) =>
      String((d as unknown as { type?: { attrs?: { class?: string } } }).type?.attrs?.class ?? "").includes(
        "md-expand",
      ),
    );
    expect(expanded).toBe(true);

    // Leaving the alert removes md-expand.
    const leftAlert = insideAlert.apply(insideAlert.tr.setSelection(TextSelection.create(insideAlert.doc, 3)));
    const leftExpanded = getDecos(leftAlert)
      ?.find(alertPos + 2, alertPos + 9)
      .some((d: Decoration) =>
        String((d as unknown as { type?: { attrs?: { class?: string } } }).type?.attrs?.class ?? "").includes(
          "md-expand",
        ),
      );
    expect(leftExpanded).toBe(false);
  });

  it("caches whitespacePlugin decorations across selection moves and updates incrementally on edits", () => {
    const doc = schema.nodes.doc.create(null, [
      schema.nodes.paragraph.create(null, [
        schema.text("line one"),
        schema.nodes.soft_break.create(),
        schema.text("line two"),
      ]),
      schema.nodes.paragraph.create(null, schema.text("second paragraph")),
    ]);
    const host = document.createElement("div");
    document.body.append(host);
    const view = new EditorView(host, {
      state: EditorState.create({ doc, plugins: [whitespacePlugin] }),
    });
    cleanups.push(() => view.destroy());

    const getDecos = () => pluginDecos(whitespacePlugin, view.state);
    expect(getDecos()?.find().length ?? 0).toBe(0);

    setWhitespace(view, { indentFirstLine: false, ignoreLineBreak: true });
    const enabled = getDecos();
    expect(enabled?.find().length).toBe(1);

    // Selection-only move keeps exact same DecorationSet instance.
    view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, 2)));
    expect(getDecos()).toBe(enabled);

    // Inserting another soft_break updates decorations incrementally.
    const endOfSecond = view.state.doc.content.size - 1;
    view.dispatch(view.state.tr.insert(endOfSecond, schema.nodes.soft_break.create()));
    expect(getDecos()?.find().length).toBe(2);
  });

  it("caches searchPlugin DecorationSet across selection-only transactions", () => {
    const doc = buildLargeDoc(20);
    const host = document.createElement("div");
    document.body.append(host);
    const view = new EditorView(host, {
      state: EditorState.create({ doc, plugins: [searchPlugin] }),
    });
    cleanups.push(() => view.destroy());

    const getDecos = () => pluginDecos(searchPlugin, view.state);
    setSearch(view, /alpha/g, 0, false);
    const afterSearch = getDecos();
    expect(afterSearch?.find().length).toBe(20);

    // Selection-only move must reuse the cached DecorationSet.
    view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, 4)));
    expect(getDecos()).toBe(afterSearch);

    // Stepping highlights the next hit.
    stepSearch(view, 1);
    const afterStep = getDecos();
    expect(afterStep).not.toBe(afterSearch);
    expect(afterStep?.find().length).toBe(20);
  });

  it("caches outlineOf, binary-searches activeHeadingIndex, and counts large docs accurately", () => {
    const doc = buildLargeDoc(500);
    const outline1 = outlineOf(doc);
    const outline2 = outlineOf(doc);
    expect(outline1).toBe(outline2);
    expect(outline1).toHaveLength(500);

    expect(activeHeadingIndex(outline1, 0)).toBe(0);
    expect(activeHeadingIndex(outline1, outline1[0].pos - 1)).toBe(-1);
    expect(activeHeadingIndex(outline1, outline1[250].pos)).toBe(250);
    expect(activeHeadingIndex(outline1, outline1[250].pos + 5)).toBe(250);
    expect(activeHeadingIndex(outline1, doc.content.size)).toBe(499);

    // Paragraph-only edit keeps outlineEqual true and counts exact delta.
    const countsBefore = countDoc(doc);
    const paraPos = doc.child(0).nodeSize + 2;
    const state = EditorState.create({ doc });
    const nextState = state.apply(state.tr.insertText(" extra words", paraPos));
    const outlineAfter = outlineOf(nextState.doc);
    expect(outlineEqual(outline1, outlineAfter)).toBe(true);

    const countsAfter = countDoc(nextState.doc);
    expect(countsAfter.words).toBe(countsBefore.words + 2);
    expect(countsAfter.chars).toBe(countsBefore.chars + "extrawords".length);

    // Selection-only call reuses cached doc totals and computes selection counts.
    const withSelection = countDoc(nextState.doc, "hello world");
    expect(withSelection.words).toBe(countsAfter.words);
    expect(withSelection.selWords).toBe(2);
    expect(withSelection.selChars).toBe(11);
  });

  it("sets lazy loading and async decoding on ImageView", () => {
    const host = document.createElement("div");
    document.body.append(host);
    const doc = schema.nodes.doc.create(null, [
      schema.nodes.paragraph.create(null, [
        schema.nodes.image.create({ src: "pic.png", alt: "pic", title: "" }),
      ]),
    ]);
    const view = new EditorView(host, {
      state: EditorState.create({ doc }),
      nodeViews: nodeViews({ assetUrl: (s) => s }),
    });
    cleanups.push(() => view.destroy());

    const img = host.querySelector(".md-image img");
    expect(img).not.toBeNull();
    expect(img?.getAttribute("loading")).toBe("lazy");
    expect(img?.getAttribute("decoding")).toBe("async");
  });

  it("defers offscreen display math blocks via IntersectionObserver and respects autoNumber order", async () => {
    const callbacks: IntersectionObserverCallback[] = [];
    const observed = new Map<Element, IntersectionObserver>();

    class MockIntersectionObserver implements IntersectionObserver {
      readonly root = null;
      readonly rootMargin = "800px 0px";
      readonly scrollMargin = "0px";
      readonly thresholds = [0];
      constructor(private cb: IntersectionObserverCallback) {
        callbacks.push(cb);
      }
      observe(target: Element): void {
        observed.set(target, this);
      }
      unobserve(target: Element): void {
        observed.delete(target);
      }
      disconnect(): void {
        observed.clear();
      }
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
      trigger(target: Element): void {
        this.cb(
          [{ target, isIntersecting: true } as IntersectionObserverEntry],
          this,
        );
      }
    }

    const origIO = globalThis.IntersectionObserver;
    const origRAF = globalThis.requestAnimationFrame;
    globalThis.IntersectionObserver = MockIntersectionObserver as unknown as typeof IntersectionObserver;
    globalThis.requestAnimationFrame = ((fn: FrameRequestCallback) => {
      fn(0);
      return 1;
    }) as typeof requestAnimationFrame;
    cleanups.push(() => {
      globalThis.IntersectionObserver = origIO;
      globalThis.requestAnimationFrame = origRAF;
      mathMod.setMathOptions({ autoNumber: true });
    });

    const renderedCalls: Array<{ tex: string; start: number }> = [];
    vi.spyOn(mathMod, "renderTex").mockImplementation(async (tex, _display, start = 1) => {
      renderedCalls.push({ tex, start });
      const node = document.createElement("mjx-container");
      node.textContent = `${start}:${tex}`;
      return { node, next: start + 1 };
    });

    const doc = schema.nodes.doc.create(null, [
      schema.nodes.math_block.create(null, schema.text("a=1")),
      schema.nodes.math_block.create(null, schema.text("b=2")),
      schema.nodes.math_block.create(null, schema.text("c=3")),
    ]);

    const content = document.createElement("content");
    const host = document.createElement("div");
    content.append(host);
    document.body.append(content);

    mathMod.setMathOptions({ autoNumber: true });
    const view = new EditorView(host, {
      state: EditorState.create({ doc }),
      nodeViews: {
        math_block: (node, v, getPos, decos) => new MathBlockView(node, v, getPos, decos),
      },
    });
    cleanups.push(() => view.destroy());

    await mathBlocksIdle();
    // No block intersected yet -> nothing rendered offscreen!
    expect(renderedCalls).toHaveLength(0);

    // Block 1 (second block) becomes visible -> autoNumber renders blocks 0 and 1, NOT block 2!
    const domBlocks = [...host.querySelectorAll(".md-math-block")];
    expect(domBlocks).toHaveLength(3);
    const obs1 = observed.get(domBlocks[1]) as unknown as MockIntersectionObserver;
    expect(obs1).toBeTruthy();
    obs1.trigger(domBlocks[1]);

    await mathBlocksIdle();
    expect(renderedCalls).toEqual([
      { tex: "a=1", start: 1 },
      { tex: "b=2", start: 2 },
    ]);

    // Now block 2 becomes visible -> block 0 and block 1 hit cached nextNumber without re-calling renderTex!
    const obs2 = observed.get(domBlocks[2]) as unknown as MockIntersectionObserver;
    obs2.trigger(domBlocks[2]);
    await mathBlocksIdle();
    expect(renderedCalls).toEqual([
      { tex: "a=1", start: 1 },
      { tex: "b=2", start: 2 },
      { tex: "c=3", start: 3 },
    ]);

    // Explicitly verify revealAllMathBlocks & refreshMathBlocks still exist and settle cleanly.
    revealAllMathBlocks();
    refreshMathBlocks();
    await mathBlocksIdle();
  });

  it("renders only intersecting display math blocks when autoNumber is disabled", async () => {
    const observed = new Map<Element, MockIO>();

    class MockIO implements IntersectionObserver {
      readonly root = null;
      readonly rootMargin = "800px 0px";
      readonly scrollMargin = "0px";
      readonly thresholds = [0];
      constructor(private cb: IntersectionObserverCallback) {}
      observe(target: Element): void {
        observed.set(target, this);
      }
      unobserve(target: Element): void {
        observed.delete(target);
      }
      disconnect(): void {
        observed.clear();
      }
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
      trigger(target: Element): void {
        this.cb([{ target, isIntersecting: true } as IntersectionObserverEntry], this);
      }
    }

    const origIO = globalThis.IntersectionObserver;
    const origRAF = globalThis.requestAnimationFrame;
    globalThis.IntersectionObserver = MockIO as unknown as typeof IntersectionObserver;
    globalThis.requestAnimationFrame = ((fn: FrameRequestCallback) => {
      fn(0);
      return 1;
    }) as typeof requestAnimationFrame;
    cleanups.push(() => {
      globalThis.IntersectionObserver = origIO;
      globalThis.requestAnimationFrame = origRAF;
      mathMod.setMathOptions({ autoNumber: true });
    });

    const renderedTex: string[] = [];
    vi.spyOn(mathMod, "renderTex").mockImplementation(async (tex, _display, start = 1) => {
      renderedTex.push(tex);
      const node = document.createElement("mjx-container");
      node.textContent = tex;
      return { node, next: start };
    });

    mathMod.setMathOptions({ autoNumber: false });
    const doc = schema.nodes.doc.create(null, [
      schema.nodes.math_block.create(null, schema.text("first")),
      schema.nodes.math_block.create(null, schema.text("second")),
      schema.nodes.math_block.create(null, schema.text("third")),
    ]);

    const content = document.createElement("content");
    const host = document.createElement("div");
    content.append(host);
    document.body.append(content);

    const view = new EditorView(host, {
      state: EditorState.create({ doc }),
      nodeViews: {
        math_block: (node, v, getPos, decos) => new MathBlockView(node, v, getPos, decos),
      },
    });
    cleanups.push(() => view.destroy());

    const domBlocks = [...host.querySelectorAll(".md-math-block")];
    observed.get(domBlocks[2])!.trigger(domBlocks[2]);
    await mathBlocksIdle();

    // Only the third block intersected -> blocks 0 and 1 were never rendered!
    expect(renderedTex).toEqual(["third"]);
  });

  it("handles 50 edits and 50 selection moves in a 2,000-block document quickly", () => {
    const doc = buildLargeDoc(900); // ~2,000 top-level blocks
    const host = document.createElement("div");
    document.body.append(host);
    const editor = createEditor(host, {
      doc,
      assetUrl: (s) => s,
    });
    cleanups.push(() => editor.destroy());

    const start = performance.now();
    for (let i = 0; i < 50; i++) {
      const pos = Math.min(20 + i * 2, editor.view.state.doc.content.size - 1);
      editor.view.dispatch(editor.view.state.tr.insertText("x", pos));
      editor.view.dispatch(
        editor.view.state.tr.setSelection(TextSelection.create(editor.view.state.doc, pos + 1)),
      );
    }
    const elapsed = performance.now() - start;
    expect(elapsed).toBeLessThan(1500);
    // Keep highlightPlugin imported & exercised without unused warning
    expect(highlightPlugin).toBeTruthy();
  });
});
