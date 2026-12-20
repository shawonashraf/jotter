// Image helpers: zoom, syntax switch (`![]()` vs `<img>`), source updates, and removal.
//
// Adapted from Marpora (`web/src/editor/imagetools.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Node as PMNode } from "prosemirror-model";
import { type EditorState, NodeSelection } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { schema } from "./schema";

export interface ImageAt {
  pos: number;
  node: PMNode;
  src: string;
  alt: string;
  title: string;
  zoom: string | null;
  html: boolean;
}

function parseImg(html: string): HTMLImageElement | null {
  if (!/^\s*<img\b/i.test(html)) return null;
  const t = document.createElement("template");
  t.innerHTML = html;
  const img = t.content.firstElementChild;
  return img instanceof HTMLImageElement && img.hasAttribute("src") ? img : null;
}

export function imageNode(node: PMNode, pos: number): ImageAt | null {
  if (node.type === schema.nodes.image) {
    const { src, alt, title } = node.attrs;
    return {
      pos,
      node,
      src: String(src ?? ""),
      alt: String(alt ?? ""),
      title: String(title ?? ""),
      zoom: null,
      html: false,
    };
  }
  if (node.type !== schema.nodes.html_inline) return null;
  const img = parseImg(String(node.attrs.html ?? ""));
  if (!img) return null;
  return {
    pos,
    node,
    src: img.getAttribute("src") ?? "",
    alt: img.getAttribute("alt") ?? "",
    title: img.getAttribute("title") ?? "",
    zoom: img.style.getPropertyValue("zoom") || null,
    html: true,
  };
}

export function imageAt(state: EditorState): ImageAt | null {
  const sel = state.selection;
  if (sel instanceof NodeSelection) return imageNode(sel.node, sel.from);
  const $pos = sel.$from;
  const after = $pos.nodeAfter && imageNode($pos.nodeAfter, $pos.pos);
  if (after) return after;
  return $pos.nodeBefore ? imageNode($pos.nodeBefore, $pos.pos - $pos.nodeBefore.nodeSize) : null;
}

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");

export function imgHtml(attrs: { src: string; alt: string; title: string; style?: string }): string {
  const title = attrs.title ? ` title="${escape(attrs.title)}"` : "";
  const style = attrs.style ? ` style="${escape(attrs.style)}"` : "";
  return `<img src="${escape(attrs.src)}" alt="${escape(attrs.alt)}"${title}${style} />`;
}

function replaceImage(view: EditorView, at: ImageAt, node: PMNode): void {
  const tr = view.state.tr.replaceWith(at.pos, at.pos + at.node.nodeSize, node);
  tr.setSelection(NodeSelection.create(tr.doc, at.pos));
  view.dispatch(tr.scrollIntoView());
}

function otherStyle(at: ImageAt): string {
  const img = at.html ? parseImg(String(at.node.attrs.html ?? "")) : null;
  if (!img) return "";
  img.style.removeProperty("zoom");
  return img.getAttribute("style")?.trim() ?? "";
}

export function setImageZoom(view: EditorView, pct: number): boolean {
  const at = imageAt(view.state);
  if (!at) return false;
  const rest = otherStyle(at);
  const zoom = pct === 100 ? "" : `zoom:${pct}%;`;
  const style = [rest && (rest.endsWith(";") ? rest : `${rest};`), zoom].filter(Boolean).join(" ");
  if (!style && !at.html) return true;
  replaceImage(view, at, schema.nodes.html_inline.create({ html: imgHtml({ ...at, style }) }));
  return true;
}

export function switchImageSyntax(view: EditorView, html: boolean): boolean {
  const at = imageAt(view.state);
  if (!at) return false;
  if (at.html === html) return true;
  const { src, alt, title } = at;
  const node = html
    ? schema.nodes.html_inline.create({ html: imgHtml({ src, alt, title }) })
    : schema.nodes.image.create({ src, alt, title });
  replaceImage(view, at, node);
  return true;
}

export function withSrc(at: ImageAt, src: string): PMNode {
  if (!at.html) return schema.nodes.image.create({ ...at.node.attrs, src });
  const style = parseImg(String(at.node.attrs.html ?? ""))?.getAttribute("style") ?? undefined;
  return schema.nodes.html_inline.create({ html: imgHtml({ ...at, src, style }) });
}

export function setImageSrc(view: EditorView, at: ImageAt, src: string): void {
  replaceImage(view, at, withSrc(at, src));
}

export function removeImage(view: EditorView, at: ImageAt): void {
  view.dispatch(view.state.tr.delete(at.pos, at.pos + at.node.nodeSize).scrollIntoView());
}
