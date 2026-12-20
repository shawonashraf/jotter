// Quick Open modal (`#typora-quick-open`).
//
// Adapted from Marpora (`web/src/chrome/QuickOpen.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createEffect, createMemo, createSignal, For, on, Show } from "solid-js";
import { type Backend, report } from "../ipc";
import { basename, highlight, type QuickItem, quickPath, rankQuick } from "./library";
import { setUi, ui } from "./store";

const RECENT_SHOWN = 12;
const MAX_RESULTS = 100;

export function QuickOpen(props: { backend: Backend; onOpenFile(path: string): void }) {
  let input!: HTMLInputElement;
  let listEl!: HTMLDivElement;
  const [query, setQuery] = createSignal("");
  const [recent, setRecent] = createSignal<QuickItem[]>([]);
  const [files, setFiles] = createSignal<{ root: string | null; items: QuickItem[] }>({ root: null, items: [] });
  const [searching, setSearching] = createSignal(false);
  const [active, setActive] = createSignal(0);
  let walks = 0;

  createEffect(
    on(
      () => ui.quickOpen,
      (open) => {
        if (!open) return;
        input.select();
        input.focus();
        setActive(0);
        props.backend
          .recentFiles()
          .then((paths) => setRecent(paths.map((path, i) => ({ name: basename(path), path, modified: -i }))), report);
        const walk = ++walks;
        setSearching(true);
        void props.backend
          .listFiles()
          .then((tree) => {
            if (walk !== walks) return;
            const items = tree
              ? tree.entries
                  .filter((e) => !e.isDir)
                  .map((e, i) => ({ name: e.name, path: e.path, modified: -i }))
              : [];
            setFiles({ root: tree?.root ?? null, items });
          })
          .catch(report)
          .finally(() => {
            if (walk === walks) setSearching(false);
          });
      },
    ),
  );

  const sections = createMemo(() => {
    const root = files().root;
    const seen = new Set(ui.path ? [ui.path] : []);
    const pick = (items: QuickItem[], max: number) => {
      const out = rankQuick(
        items.filter((i) => !seen.has(i.path)),
        query(),
        root,
        null,
      ).slice(0, max);
      for (const i of out) seen.add(i.path);
      return out;
    };
    return {
      recent: pick(recent(), query().trim() ? MAX_RESULTS : RECENT_SHOWN),
      files: pick(files().items, MAX_RESULTS),
    };
  });

  const all = () => [...sections().recent, ...sections().files];
  createEffect(on(query, () => setActive(0)));

  const close = () => setUi("quickOpen", false);
  const open = (path: string) => {
    close();
    props.onOpenFile(path);
  };
  const move = (by: number) => {
    const n = all().length;
    if (!n) return;
    const next = (active() + by + n) % n;
    setActive(next);
    listEl.querySelector(`[data-index="${next}"]`)?.scrollIntoView({ block: "nearest" });
  };

  const keydown = (e: KeyboardEvent) => {
    const key = e.key;
    if (key === "Escape" || (key.toLowerCase() === "o" && e.shiftKey && (e.ctrlKey || e.metaKey))) {
      close();
    } else if (key === "ArrowUp" || (e.ctrlKey && !e.metaKey && key === "p")) {
      move(-1);
    } else if (key === "ArrowDown" || (e.ctrlKey && !e.metaKey && key === "n")) {
      move(1);
    } else if (key === "Enter") {
      const item = all()[active()];
      if (item) open(item.path);
    } else if (key !== "Tab") {
      e.stopPropagation();
      return;
    }
    e.preventDefault();
    e.stopPropagation();
  };

  const renderItem = (it: QuickItem, index: () => number) => (
    <div
      class="typora-quick-open-item"
      classList={{ active: index() === active() }}
      data-path={it.path}
      data-is-dir="false"
      data-index={index()}
      onMouseDown={(e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        open(it.path);
      }}
    >
      <div class="typora-quick-open-item-title">
        <Marked text={it.name} query={query()} />
      </div>
      <div class="typora-quick-open-item-path">
        <Marked text={quickPath(it.path, files().root, null)} query={query()} />
      </div>
    </div>
  );

  return (
    <div id="typora-quick-open" class="modal-dialog" style={{ display: ui.quickOpen ? "block" : "none" }}>
      <div id="typora-quick-open-input">
        <input
          ref={input}
          type="text"
          class="input"
          tabindex="1"
          spellcheck={false}
          placeholder="Search by file name"
          onInput={(e) => setQuery(e.currentTarget.value)}
          onKeyDown={keydown}
          onBlur={() => setTimeout(close, 200)}
        />
      </div>
      <div class="typora-quick-open-list" id="typora-quick-open-list" ref={listEl}>
        <div
          class="ty-quick-open-category"
          id="ty-quick-open-recent-category"
          style={{ display: sections().recent.length ? "block" : "none" }}
        >
          <div class="ty-quick-open-category-title">Recent Files</div>
          <div id="ty-quick-open-recent-list-inner" class="ty-quick-open-category-list-inner">
            <For each={sections().recent}>{(it, i) => renderItem(it, i)}</For>
          </div>
        </div>
        <div
          class="ty-quick-open-category"
          id="ty-quick-open-infolder-category"
          classList={{ "ty-has-prev": sections().recent.length > 0 }}
          style={{ display: sections().files.length || searching() ? "block" : "none" }}
        >
          <div class="ty-quick-open-category-title">File Results</div>
          <div class="typora-quick-open-list-inner">
            <For each={sections().files}>{(it, i) => renderItem(it, () => sections().recent.length + i())}</For>
            <Show when={searching()}>
              <div class="typora-quick-open-info-item">
                <div class="typora-quick-open-info">Searching</div>
              </div>
            </Show>
          </div>
        </div>
      </div>
    </div>
  );
}

function Marked(props: { text: string; query: string }) {
  return <For each={highlight(props.text, props.query)}>{([part, hit]) => (hit ? <b>{part}</b> : part)}</For>;
}
