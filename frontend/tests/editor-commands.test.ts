import { DOMSerializer } from "prosemirror-model";
import { EditorState, NodeSelection, TextSelection } from "prosemirror-state";
import { DecorationSet, EditorView } from "prosemirror-view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createSourceEditor } from "../src/chrome/source";
import { alertOf, QuoteView, setAlert } from "../src/editor/alert";
import { commands, createTable, insertTable } from "../src/editor/commands";
import { markdownInputRules } from "../src/editor/inputrules";
import { nodeViews } from "../src/editor/nodeviews";
import { readonlyPlugin, setReadonly } from "../src/editor/readonly";
import { revealDecorations } from "../src/editor/reveal";
import { MARK_ORDER, schema } from "../src/editor/schema";
import { addColumn, addRow, goToNextCell, tableAt, tableMarkdown, tablePlugin } from "../src/editor/table";
import { tasksPlugin } from "../src/editor/tasks";
import { createMemoryBackend } from "../src/ipc";
import { DEFAULT_FLAVOR, setFlavor } from "../src/md";

vi.mock("../src/cm", () => ({
  codemirror: vi.fn(async () => {
    let value = "";
    const fakeCm = {
      getValue: () => value,
      setValue: (v: string) => {
        value = v;
      },
      getCursor: () => ({ line: 0, ch: 0 }),
      setCursor: () => {},
      scrollIntoView: () => {},
      focus: () => {},
      refresh: () => {},
      on: () => {},
      off: () => {},
      getWrapperElement: () => document.createElement("div"),
      clearHistory: () => {},
      undo: () => {},
      redo: () => {},
      execCommand: () => {},
      posFromIndex: () => ({ line: 0, ch: 0 }),
      indexFromPos: () => 0,
      markText: () => ({ clear: () => {} }),
      setSelection: () => {},
      getSelection: () => "",
      replaceRange: () => {},
      operation: <T>(fn: () => T) => fn(),
      getLine: () => "",
      setOption: () => {},
      lineCount: () => 1,
      findWordAt: () => ({ anchor: { line: 0, ch: 0 }, head: { line: 0, ch: 0 } }),
      replaceSelection: () => {},
    };
    return () => fakeCm;
  }),
  loadMode: vi.fn(async () => "markdown"),
  loadAddon: vi.fn(async () => undefined),
  modeInfo: vi.fn(() => undefined),
}));

function stateWithText(text: string, from = 1, to = from): EditorState {
  const doc = schema.nodes.doc.create(null, schema.nodes.paragraph.create(null, text ? schema.text(text) : null));
  return EditorState.create({ doc, selection: TextSelection.create(doc, from, to) });
}

function run(state: EditorState, id: string): EditorState {
  let next = state;
  const cmd = commands[id];
  expect(cmd, `command ${id} exists`).toBeDefined();
  const ok = cmd(state, (tr) => {
    next = state.apply(tr);
  });
  expect(ok, `command ${id} applied`).toBe(true);
  return next;
}

describe("schema and editor commands", () => {
  let view: EditorView | null = null;

  afterEach(() => {
    view?.destroy();
    view = null;
    document.body.innerHTML = "";
  });

  it("matches Rust crates/md/src/pm.rs MARK_ORDER exactly", () => {
    expect(MARK_ORDER).toEqual(["link", "em", "strong", "strike", "highlight", "sup", "sub", "code"]);
    expect(Object.keys(schema.marks)).toEqual(MARK_ORDER);
  });

  it("applies heading, quote, list, task, bold, italic, code, and table commands", () => {
    let state = stateWithText("hello world", 1, 6);

    // Inline marks: bold, italic, code, clear-format
    state = run(state, "strong");
    expect(state.doc.firstChild!.firstChild!.marks.map((m) => m.type.name)).toContain("strong");
    state = run(state, "em");
    expect(state.doc.firstChild!.firstChild!.marks.map((m) => m.type.name)).toEqual(["em", "strong"]);
    state = run(state, "code");
    expect(state.doc.firstChild!.firstChild!.marks.map((m) => m.type.name)).toEqual(["em", "strong", "code"]);
    state = run(state, "clear-format");
    expect(state.doc.firstChild!.firstChild!.marks).toHaveLength(0);

    // Heading 1..6 and toggle back to paragraph
    state = stateWithText("Title", 1);
    for (let level = 1; level <= 6; level++) {
      state = run(state, `heading-${level}`);
      expect(state.doc.firstChild!.type.name).toBe("heading");
      expect(state.doc.firstChild!.attrs.level).toBe(level);
    }
    state = run(state, "heading-6");
    expect(state.doc.firstChild!.type.name).toBe("paragraph");

    // Quote wrap and lift
    state = run(state, "quote");
    expect(state.doc.firstChild!.type.name).toBe("blockquote");
    state = run(state, "quote");
    expect(state.doc.firstChild!.type.name).toBe("paragraph");

    // Bullet list and task list
    state = run(state, "bullet-list");
    expect(state.doc.firstChild!.type.name).toBe("bullet_list");
    state = run(state, "task-list");
    expect(state.doc.firstChild!.type.name).toBe("bullet_list");
    expect(state.doc.firstChild!.firstChild!.type.name).toBe("list_item");
    expect(state.doc.firstChild!.firstChild!.attrs.checked).toBe(false);

    // Insert table, navigate with goToNextCell, add row & column
    state = stateWithText("", 1);
    let next = state;
    expect(
      insertTable(2, 1)(state, (tr) => {
        next = state.apply(tr);
      }),
    ).toBe(true);
    state = next;
    expect(tableAt(state)).toMatchObject({ row: 0, col: 0 });

    expect(
      goToNextCell(1)(state, (tr) => {
        next = state.apply(tr);
      }),
    ).toBe(true);
    state = next;
    expect(tableAt(state)).toMatchObject({ row: 0, col: 1 });

    expect(
      addRow(true)(state, (tr) => {
        next = state.apply(tr);
      }),
    ).toBe(true);
    state = next;
    expect(tableAt(state)!.table.child(1).childCount).toBe(2);

    expect(
      addColumn(true)(state, (tr) => {
        next = state.apply(tr);
      }),
    ).toBe(true);
    state = next;
    expect(tableAt(state)!.table.child(0).child(0).childCount).toBe(3);

    expect(tableMarkdown(state, (nodes) => nodes.map(() => "| a | b | c |"))).toContain("|");
  });

  it("emits Typora 1 ul.task-list > li.task-list-item classes statically and dynamically", () => {
    const taskList = schema.nodes.bullet_list.create(null, [
      schema.nodes.list_item.create({ checked: false }, schema.nodes.paragraph.create(null, schema.text("Todo"))),
      schema.nodes.list_item.create({ checked: true }, schema.nodes.paragraph.create(null, schema.text("Done"))),
    ]);
    const doc = schema.nodes.doc.create(null, [taskList]);

    // Static DOMSerializer check
    const frag = DOMSerializer.fromSchema(schema).serializeFragment(doc.content);
    const wrap = document.createElement("div");
    wrap.append(frag);
    const ul = wrap.querySelector("ul");
    expect(ul).not.toBeNull();
    expect(ul!.classList.contains("task-list")).toBe(true);
    const items = wrap.querySelectorAll("li.task-list-item");
    expect(items).toHaveLength(2);
    expect(items[0].classList.contains("task-list-not-done")).toBe(true);
    expect(items[1].classList.contains("task-list-done")).toBe(true);

    // Dynamic live EditorView check: converting bullet_list -> task-list adds ul.task-list
    const plainList = schema.nodes.bullet_list.create(null, [
      schema.nodes.list_item.create({ checked: null }, schema.nodes.paragraph.create(null, schema.text("Item"))),
    ]);
    const mount = document.createElement("div");
    document.body.append(mount);
    view = new EditorView(
      { mount },
      {
        state: EditorState.create({
          doc: schema.nodes.doc.create(null, [plainList]),
          selection: TextSelection.create(schema.nodes.doc.create(null, [plainList]), 3),
          plugins: [tasksPlugin],
        }),
      },
    );
    expect(view.dom.querySelector("ul")!.classList.contains("task-list")).toBe(false);
    commands["task-list"](view.state, view.dispatch, view);
    expect(view.dom.querySelector("ul")!.classList.contains("task-list")).toBe(true);
    expect(view.dom.querySelector("li.task-list-item input[type=checkbox]")).not.toBeNull();
  });

  it("emits Typora 1 DOM elements and classes for core block and inline nodes", () => {
    const alertNode = schema.nodes.blockquote.create(
      null,
      schema.nodes.paragraph.create(null, [schema.text("[!NOTE]"), schema.nodes.soft_break.create(), schema.text("Heads up")]),
    );
    expect(alertOf(alertNode)).toEqual({ type: "note", length: 7 });
    const quoteView = new QuoteView(alertNode);
    expect(quoteView.dom.classList.contains("md-alert")).toBe(true);
    expect(quoteView.dom.classList.contains("md-alert-note")).toBe(true);

    const doc = schema.nodes.doc.create(null, [
      schema.nodes.front_matter.create(null, schema.text("title: demo")),
      schema.nodes.heading.create({ level: 2 }, schema.text("Heading")),
      schema.nodes.code_block.create({ info: "ts" }, schema.text("const x = 1;")),
      createTable(2, 1, ["A", "B"]),
      schema.nodes.toc.create(),
      schema.nodes.math_block.create(null, schema.text("E = mc^2")),
      schema.nodes.paragraph.create(null, [
        schema.text("hi", [schema.marks.highlight.create()]),
        schema.text("2", [schema.marks.sup.create()]),
        schema.text("i", [schema.marks.sub.create()]),
        schema.nodes.math_inline.create({ tex: "x^2" }),
        schema.nodes.footnote_ref.create({ label: "1" }),
      ]),
    ]);

    const wrap = document.createElement("div");
    wrap.append(DOMSerializer.fromSchema(schema).serializeFragment(doc.content));

    expect(wrap.querySelector("pre.md-meta-block")).not.toBeNull();
    expect(wrap.querySelector("h2.md-heading")).not.toBeNull();
    expect(wrap.querySelector("pre.md-fences")).not.toBeNull();
    expect(wrap.querySelector("table.md-table")).not.toBeNull();
    expect(wrap.querySelector(".md-toc")).not.toBeNull();
    expect(wrap.querySelector(".md-math-block")).not.toBeNull();
    expect(wrap.querySelector("mark")).not.toBeNull();
    expect(wrap.querySelector("sup")).not.toBeNull();
    expect(wrap.querySelector("sub")).not.toBeNull();
    expect(wrap.querySelector(".md-inline-math")).not.toBeNull();
    expect(wrap.querySelector(".md-footnote")).not.toBeNull();
  });

  it("deduplicates outer reveal delimiters on adjacent text nodes with nested marks", () => {
    const strong = schema.marks.strong.create({ markup: "**" });
    const em = schema.marks.em.create({ markup: "*" });
    const doc = schema.nodes.doc.create(
      null,
      schema.nodes.paragraph.create(null, [
        schema.text("hello ", [strong]),
        schema.text("italic", [em, strong]),
        schema.text(" world", [strong]),
      ]),
    );
    // Caret directly between "hello " (strong) and "italic" (em+strong)
    const state = EditorState.create({ doc, selection: TextSelection.create(doc, 7) });
    const decos = revealDecorations(state).find();
    const specs = decos.map((d) => (d as unknown as { spec: { key?: string } }).spec.key).filter(Boolean) as string[];
    const strongBefore = specs.filter((k) => k.startsWith("strong:") && k.includes(":b:**"));
    const strongAfter = specs.filter((k) => k.startsWith("strong:") && k.includes(":a:**"));
    expect(strongBefore).toHaveLength(1);
    expect(strongAfter).toHaveLength(1);
    expect(specs.filter((k) => k.startsWith("em:") && k.includes(":b:*"))).toHaveLength(1);
    expect(specs.filter((k) => k.startsWith("em:") && k.includes(":a:*"))).toHaveLength(1);
  });

  it("inserts a block without throwing when a top-level NodeSelection is active", () => {
    for (const selectedNode of [schema.nodes.horizontal_rule.create(), schema.nodes.toc.create()]) {
      const doc = schema.nodes.doc.create(null, [selectedNode, schema.nodes.paragraph.create(null, schema.text("after"))]);
      const state = EditorState.create({ doc, selection: NodeSelection.create(doc, 0) });
      expect(state.selection.$from.depth).toBe(0);
      let next = state;
      expect(
        insertTable(2, 1)(state, (tr) => {
          next = state.apply(tr);
        }),
      ).toBe(true);
      expect(next.doc.child(0).type.name).toBe(selectedNode.type.name);
      expect(next.doc.child(1).type.name).toBe("table");
      expect(next.doc.child(2).type.name).toBe("paragraph");
    }
  });

  it("prepends an alert paragraph when a blockquote starts with a non-paragraph block", () => {
    const quote = schema.nodes.blockquote.create(null, [
      schema.nodes.bullet_list.create(null, [
        schema.nodes.list_item.create(null, schema.nodes.paragraph.create(null, schema.text("bullet"))),
      ]),
    ]);
    const doc = schema.nodes.doc.create(null, [quote]);
    // Cursor inside the bullet item's paragraph inside the blockquote
    const state = EditorState.create({ doc, selection: TextSelection.create(doc, 4) });
    let next = state;
    expect(
      setAlert("note")(state, (tr) => {
        next = state.apply(tr);
      }),
    ).toBe(true);
    const updatedQuote = next.doc.firstChild!;
    expect(updatedQuote.firstChild!.type.name).toBe("paragraph");
    expect(updatedQuote.child(1).type.name).toBe("bullet_list");
    expect(alertOf(updatedQuote)).toEqual({ type: "note", length: 7 });
  });

  it("aborts an in-flight source mode enter() when exit() is called before it settles", async () => {
    const backend = createMemoryBackend("hello world\n");
    let releaseDoc!: () => void;
    let enteredFetch!: () => void;
    const fetching = new Promise<void>((resolve) => {
      enteredFetch = resolve;
    });
    const origInitial = backend.initialDocument.bind(backend);
    backend.initialDocument = () =>
      new Promise((resolve) => {
        releaseDoc = () => {
          void origInitial().then(resolve);
        };
        enteredFetch();
      });

    const mount = document.createElement("div");
    const source = createSourceEditor(mount, {
      backend,
      getSync: () => null,
      getView: () => null,
      loadDoc: () => {},
    });

    const entering = source.enter();
    await fetching;
    const exiting = source.exit();
    releaseDoc();
    await Promise.all([entering, exiting]);

    expect(source.active).toBe(false);
    expect(document.body.classList.contains("typora-sourceview-on")).toBe(false);
    source.destroy();
  });

  it("handles ragged table caret decorations without crashing", () => {
    const ragged = schema.nodes.table.create(null, [
      schema.nodes.table_head.create(
        null,
        schema.nodes.table_row.create(null, [schema.nodes.table_header.create({ align: "left" }, schema.text("H1"))]),
      ),
      schema.nodes.table_body.create(
        null,
        schema.nodes.table_row.create(null, [
          schema.nodes.table_cell.create({ align: null }, schema.text("C1")),
          schema.nodes.table_cell.create({ align: null }, schema.text("C2")),
        ]),
      ),
    ]);
    const doc = schema.nodes.doc.create(null, [ragged]);
    // Place caret in the second cell of the body row (col=1, header only has col=0).
    let posInExtraCell = -1;
    doc.descendants((node, pos) => {
      if (node.isText && node.text === "C2") posInExtraCell = pos + 1;
    });
    expect(posInExtraCell).toBeGreaterThan(0);
    const state = EditorState.create({
      doc,
      selection: TextSelection.create(doc, posInExtraCell),
      plugins: [tablePlugin],
    });
    expect(tableAt(state)?.col).toBe(1);
    const decoFn = tablePlugin.props.decorations!;
    const set = decoFn.call(tablePlugin, state);
    expect(set).toBeInstanceOf(DecorationSet);
    const found = (set as DecorationSet).find();
    expect(found).toHaveLength(1);
    expect((found[0] as unknown as { spec: Record<string, unknown> }).spec.align).toBeNull();
  });

  it("blocks image and fence-language sub-inputs in read-only mode", () => {
    const doc = schema.nodes.doc.create(null, [
      schema.nodes.paragraph.create(null, schema.nodes.image.create({ src: "a.png", alt: "alt", title: "" })),
      schema.nodes.code_block.create({ info: "rust" }, schema.text("fn main() {}")),
    ]);
    const mount = document.createElement("div");
    document.body.append(mount);
    view = new EditorView(
      { mount },
      {
        state: EditorState.create({ doc, plugins: [readonlyPlugin] }),
        nodeViews: nodeViews({ assetUrl: (src) => src }),
      },
    );
    setReadonly(view, true);
    expect(view.editable).toBe(false);

    const img = view.dom.querySelector<HTMLImageElement>("img")!;
    const imgSrc = view.dom.querySelector<HTMLElement>(".md-image-src")!;
    const beforeImg = view.state.doc.child(0).child(0).attrs;
    const mousedown = new MouseEvent("mousedown", { button: 0, bubbles: false, cancelable: true });
    img.dispatchEvent(mousedown);
    expect(mousedown.defaultPrevented).toBe(false);
    imgSrc.textContent = "![changed](evil.png)";
    imgSrc.dispatchEvent(new Event("input", { bubbles: true }));
    expect(view.state.doc.child(0).child(0).attrs).toEqual(beforeImg);

    const langInput = view.dom.querySelector<HTMLElement>(".ty-cm-lang-input")!;
    langInput.textContent = "python";
    langInput.dispatchEvent(new Event("input", { bubbles: true }));
    expect(view.state.doc.child(1).attrs.info).toBe("rust");
  });

  it("dynamically toggles inline math input rule for typing $x$", () => {
    setFlavor({ ...DEFAULT_FLAVOR, inlineMath: false });
    const mount = document.createElement("div");
    document.body.append(mount);
    const initialDoc = schema.nodes.doc.create(null, schema.nodes.paragraph.create(null, schema.text("$x")));
    view = new EditorView(
      { mount },
      {
        state: EditorState.create({
          doc: initialDoc,
          selection: TextSelection.create(initialDoc, 3),
          plugins: [markdownInputRules()],
        }),
      },
    );

    const typeDollar = () =>
      view!.someProp("handleTextInput", (f) => f(view!, 3, 3, "$", () => view!.state.tr)) ?? false;

    // While inlineMath is disabled, typing closing `$` leaves `$x$` as plain text.
    expect(typeDollar()).toBe(false);

    // Enabling inlineMath at runtime activates the existing input rule immediately.
    setFlavor({ inlineMath: true });
    expect(typeDollar()).toBe(true);
    const first = view.state.doc.firstChild!.firstChild!;
    expect(first.type.name).toBe("math_inline");
    expect(first.attrs.tex).toBe("x");
    setFlavor({ ...DEFAULT_FLAVOR });
  });
});
