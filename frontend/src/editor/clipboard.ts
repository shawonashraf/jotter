// Smart copy/paste matching Typora 1: copies emit Markdown as plain text; pasted plain
// text is parsed as Markdown unless Shift-pasted (`plain === true` / Ctrl+Shift+V),
// which inserts raw plain text via ProseMirror's default behavior.
//
// Adapted from Marpora (`web/src/editor/clipboard.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { Fragment, Node as PMNode, Slice } from "prosemirror-model";
import { Plugin, PluginKey, Selection } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { report } from "../ipc";
import { parseMarkdown, type PMNodeJson, serializeBlocks as wasmSerializeBlocks } from "../md";
import { schema } from "./schema";

export interface ClipboardOptions {
  /** Persist a pasted image blob and return its document-relative reference. */
  saveImage?(image: Blob): Promise<string>;
}

/** Serialize a copied ProseMirror slice to Markdown blocks. */
export function sliceMarkdown(
  slice: Slice,
  serialize: (nodes: readonly PMNodeJson[]) => string[] = wasmSerializeBlocks,
): string {
  let content = slice.content;
  if (content.firstChild?.isInline) {
    content = Fragment.from(schema.nodes.paragraph.create(null, content));
  }
  const blocks: PMNodeJson[] = [];
  content.forEach((node) => blocks.push(node.toJSON() as PMNodeJson));
  return serialize(blocks).join("\n\n");
}

/** Parse pasted Markdown text into a ProseMirror slice. */
export function markdownSlice(text: string): Slice {
  const parsed = parseMarkdown(text);
  const doc = PMNode.fromJSON(schema, parsed.doc);
  if (!doc.childCount) return Slice.empty;
  const paragraph = schema.nodes.paragraph;
  const only = doc.childCount === 1 ? doc.firstChild : null;
  if (only?.type === paragraph) {
    const lead = /^[ \t]*/.exec(text)?.[0] ?? "";
    const trail = /[ \t]*\n*$/.exec(text)?.[0].replace(/\n/g, "") ?? "";
    const parts = [
      lead ? schema.text(lead) : null,
      ...only.content.content,
      trail ? schema.text(trail) : null,
    ].filter((part): part is PMNode => part !== null);
    return new Slice(Fragment.from(paragraph.create(null, parts)), 1, 1);
  }
  const open = (node: PMNode | null) => (node?.type === paragraph ? 1 : 0);
  return new Slice(doc.content, open(doc.firstChild), open(doc.lastChild));
}

const EXTENSIONS: Record<string, string> = {
  "image/png": "png",
  "image/jpeg": "jpg",
  "image/gif": "gif",
  "image/webp": "webp",
  "image/bmp": "bmp",
  "image/tiff": "tiff",
  "image/svg+xml": "svg",
};

export function imageExtension(type: string): string | null {
  return EXTENSIONS[type] ?? null;
}

export function insertImages(view: EditorView, srcs: string[]): void {
  const nodes = srcs.map((src) =>
    schema.nodes.image.create({ src, alt: (src.split("/").pop() ?? "").replace(/\.[^.]*$/, "") }),
  );
  view.dispatch(view.state.tr.replaceSelection(new Slice(Fragment.from(nodes), 0, 0)).scrollIntoView());
}

const IMAGE_FILE = /\.(png|jpe?g|gif|webp|bmp|tiff?|svg)$/i;
const MARKDOWN_FILE = /\.(md|markdown|mdown|mkd|txt)$/i;

export function dropFiles(
  view: EditorView,
  paths: string[],
  x: number,
  y: number,
  src: (path: string) => string,
  open: (path: string) => void,
): void {
  const markdown = paths.filter((p) => MARKDOWN_FILE.test(p));
  const others = paths.filter((p) => !MARKDOWN_FILE.test(p));
  if (others.length) {
    const at = view.posAtCoords({ left: x, top: y });
    if (at) view.dispatch(view.state.tr.setSelection(Selection.near(view.state.doc.resolve(at.pos))));
    const images = others.filter((p) => IMAGE_FILE.test(p));
    if (images.length) insertImages(view, images.map(src));
    for (const p of others.filter((p) => !IMAGE_FILE.test(p))) {
      const name = p.split(/[\\/]/).pop() ?? p;
      const link = schema.marks.link.create({ href: src(p) });
      view.dispatch(view.state.tr.replaceSelectionWith(schema.text(name, [link]), false).scrollIntoView());
    }
    view.focus();
  }
  for (const p of markdown) open(p);
}

export function clipboardPlugin(opts: ClipboardOptions = {}): Plugin {
  return new Plugin({
    key: new PluginKey("jotter-clipboard"),
    props: {
      clipboardTextSerializer: (slice, view) => {
        const { $from, $to } = view.state.selection;
        if ($from.parent.type.spec.code && $from.sameParent($to)) {
          return $from.parent.textBetween($from.parentOffset, $to.parentOffset);
        }
        return sliceMarkdown(slice);
      },
      // Ctrl+Shift+V (Shift-paste) passes `plain === true`, falling back to plain text.
      clipboardTextParser: (text, _$context, plain) =>
        plain ? (null as unknown as Slice) : markdownSlice(text),
      handlePaste(view, event) {
        const data = event.clipboardData;
        if (!data || view.state.selection.$from.parent.type.spec.code) return false;
        const html = data.getData("text/html");
        const images = [...data.files].filter((f) => imageExtension(f.type));
        if (images.length && !html && opts.saveImage) {
          const save = opts.saveImage;
          void Promise.all(images.map((f) => save(f))).then((srcs) => insertImages(view, srcs), report);
          return true;
        }
        const text = data.getData("text/plain");
        if (html.includes("data-pm-slice") && text) {
          view.dispatch(view.state.tr.replaceSelection(markdownSlice(text)).scrollIntoView());
          return true;
        }
        return false;
      },
    },
  });
}
