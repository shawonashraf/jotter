// Safe link handling: intercepts clicks so the webview never navigates away, and opens
// `#heading` anchors in-document or dispatches Ctrl-click (plain click in Read-Only) via `openLink`.
//
// Adapted from Marpora (`web/src/editor/links.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Mark, Node as PMNode } from "prosemirror-model";
import { type EditorState, Plugin, PluginKey, TextSelection } from "prosemirror-state";
import type { EditorView } from "prosemirror-view";
import { report } from "../ipc";
import { schema } from "./schema";

export interface LinkOptions {
  openLink?(href: string): Promise<string | null>;
}

export function linkAt(state: EditorState, pos?: number): Mark | null {
  const $pos = state.doc.resolve(pos ?? state.selection.from);
  const marks = [...$pos.marks(), ...($pos.nodeAfter?.marks ?? [])];
  return marks.find((m) => m.type === schema.marks.link) ?? null;
}

function slug(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/\s+/g, "-")
    .replace(/[^\p{L}\p{N}_-]/gu, "");
}

export function headingFor(doc: PMNode, anchor: string): number | null {
  const want = slug(anchor);
  let found: number | null = null;
  doc.descendants((node, pos) => {
    if (found !== null) return false;
    if (node.type === schema.nodes.heading && (node.textContent === anchor || slug(node.textContent) === want)) {
      found = pos;
    }
    return node.isBlock && !node.isTextblock;
  });
  return found;
}

export function scrollToHeading(view: EditorView, anchor: string): boolean {
  const pos = headingFor(view.state.doc, anchor);
  if (pos === null) return false;
  view.dispatch(view.state.tr.setSelection(TextSelection.create(view.state.doc, pos + 1)));
  (view.nodeDOM(pos) as HTMLElement | null)?.scrollIntoView({ block: "start" });
  view.focus();
  return true;
}

export function openLink(view: EditorView, opts: LinkOptions, href: string): void {
  if (href.startsWith("#")) {
    scrollToHeading(view, safeDecode(href.slice(1)));
    return;
  }
  if (!opts.openLink) return;
  opts.openLink(href).then((anchor) => anchor !== null && scrollToHeading(view, anchor), report);
}

const mac = typeof navigator !== "undefined" && /Mac|iP(hone|[oa]d)/.test(navigator.platform);

function opens(view: EditorView, event: MouseEvent): boolean {
  return !view.editable || (mac ? event.metaKey : event.ctrlKey);
}

function anchorHref(a: Element): string | null {
  return a.getAttribute("href") ?? a.getAttributeNS("http://www.w3.org/1999/xlink", "href");
}

function safeDecode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return s;
  }
}

export function linksPlugin(opts: LinkOptions = {}): Plugin {
  return new Plugin({
    key: new PluginKey("jotter-links"),
    props: {
      handleClick(view, pos, event) {
        if (!opens(view, event)) return false;
        const link = linkAt(view.state, pos);
        if (!link?.attrs.href) return false;
        openLink(view, opts, String(link.attrs.href));
        return true;
      },
      handleDOMEvents: {
        click(view, event) {
          const target = event.target as Element | null;
          const a = target?.closest?.("a");
          if (!a || !view.dom.contains(a)) return false;
          event.preventDefault();
          if (a.hasAttribute("md-inline")) return true;
          const href = anchorHref(a);
          if (!href) return true;
          if (href.startsWith("#")) {
            const id = safeDecode(href.slice(1));
            const to = [...view.dom.querySelectorAll("[id]")].find((e) => e.id === id);
            if (to) {
              to.scrollIntoView({ block: "center" });
              return true;
            }
          }
          if (opens(view, event)) openLink(view, opts, href);
          return true;
        },
      },
    },
  });
}
