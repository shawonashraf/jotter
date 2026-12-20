import { Node as PMNode } from "prosemirror-model";
import { EditorState } from "prosemirror-state";
import { Decoration } from "prosemirror-view";
import { describe, expect, it, vi } from "vitest";
import { buildAll, changedRanges, rebuild } from "../src/editor/blockwise";
import { schema } from "../src/editor/schema";
import { diffBlocks, DocSync } from "../src/editor/sync";
import { createMemoryBackend } from "../src/ipc";

function docOf(...texts: string[]): PMNode {
  return schema.nodes.doc.create(
    null,
    texts.map((t) => schema.nodes.paragraph.create(null, t ? schema.text(t) : null)),
  );
}

describe("blockwise diffing and DocSync", () => {
  it("emits Patch { start: 2, delete: 1, insert: [...] } when editing block 2 of 5", async () => {
    const initialMd = ["Block 0", "Block 1", "Block 2", "Block 3", "Block 4"].join("\n\n");
    const backend = createMemoryBackend(initialMd);
    const applyPatchSpy = vi.spyOn(backend, "applyPatch");

    const doc0 = docOf("Block 0", "Block 1", "Block 2", "Block 3", "Block 4");
    const serialize = vi.fn((nodes: readonly { type: string; content?: { text?: string }[] }[]) =>
      nodes.map((n) => (n.content ?? []).map((c) => c.text ?? "").join("")),
    );

    const sync = new DocSync(backend, doc0, 0, {
      delay: 0,
      serializeBlocks: serialize,
    });

    // Replace only block 2 ("Block 2" -> "Block 2 edited") via a real ProseMirror transaction
    let block2Start = 0;
    for (let i = 0; i < 2; i++) block2Start += doc0.child(i).nodeSize;
    const block2 = doc0.child(2);

    const state0 = EditorState.create({ doc: doc0, plugins: [sync.plugin()] });
    const tr = state0.tr.insertText(" edited", block2Start + block2.nodeSize - 1);
    const state1 = state0.apply(tr);

    // Structural sharing: blocks 0, 1, 3, 4 are identical object references
    expect(state1.doc.child(0)).toBe(doc0.child(0));
    expect(state1.doc.child(1)).toBe(doc0.child(1));
    expect(state1.doc.child(2)).not.toBe(doc0.child(2));
    expect(state1.doc.child(3)).toBe(doc0.child(3));
    expect(state1.doc.child(4)).toBe(doc0.child(4));

    const range = diffBlocks(doc0, state1.doc);
    expect(range).not.toBeNull();
    expect(range!.start).toBe(2);
    expect(range!.delete).toBe(1);
    expect(range!.insert).toHaveLength(1);
    expect(range!.insert[0].textContent).toBe("Block 2 edited");

    // Flush via DocSync directly using a minimal EditorView-like handle
    sync.attachDoc(() => state1.doc);
    await sync.flush();

    expect(serialize).toHaveBeenCalledTimes(1);
    expect(serialize.mock.calls[0][0]).toHaveLength(1);
    expect(applyPatchSpy).toHaveBeenCalledTimes(1);
    expect(applyPatchSpy).toHaveBeenCalledWith({
      baseVersion: 0,
      start: 2,
      delete: 1,
      insert: ["Block 2 edited"],
    });

    const updated = await backend.initialDocument();
    expect(updated.version).toBe(1);
    expect(updated.source).toBe("Block 0\n\nBlock 1\n\nBlock 2 edited\n\nBlock 3\n\nBlock 4\n");
  });

  it("rebuilds blockwise decorations only for the touched top-level block", () => {
    const doc0 = docOf("Zero", "One", "Two", "Three", "Four");
    const visited: string[] = [];
    const build = (doc: PMNode, from: number, to: number) => {
      const decos: Decoration[] = [];
      doc.nodesBetween(from, to, (node, pos) => {
        if (node.type.name === "paragraph") {
          visited.push(node.textContent);
          decos.push(Decoration.node(pos, pos + node.nodeSize, { "data-b": node.textContent }));
          return false;
        }
        return true;
      });
      return decos;
    };

    const set0 = buildAll(doc0, build);
    expect(visited).toEqual(["Zero", "One", "Two", "Three", "Four"]);

    visited.length = 0;
    let block2Start = 0;
    for (let i = 0; i < 2; i++) block2Start += doc0.child(i).nodeSize;
    const state0 = EditorState.create({ doc: doc0 });
    const tr = state0.tr.insertText("!", block2Start + doc0.child(2).nodeSize - 1);

    const set1 = rebuild(set0, tr, changedRanges(tr), build);
    expect(visited).toEqual(["Two!"]);
    expect(set1.find().map((d) => (d as unknown as { spec: Record<string, unknown> }).spec)).toHaveLength(5);
  });
});
