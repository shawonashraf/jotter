// Status bar word count and popover (`#footer-word-count` / `#footer-word-count-info`).
//
// Adapted from Marpora (`web/src/chrome/WordCount.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { For, onCleanup, onMount, Show } from "solid-js";
import { DELIMITER_KEY, setUi, ui } from "./store";

const WORDS_PER_MINUTE = 382;

const LABELS = [
  ["Words", "Word"],
  ["Characters", "Character"],
  ["Lines", "Line"],
  ["Minutes", "Minute"],
] as const;

function setDelimiter(d: number): void {
  setUi("wordDelimiter", d);
  try {
    localStorage.setItem(DELIMITER_KEY, String(d));
  } catch {
    // Kept for this window only.
  }
}

const minutes = () => Math.round(ui.counts.words / WORDS_PER_MINUTE);

function shown(d: number): [number, number] {
  const c = ui.counts;
  const pairs: [number, number][] = [
    [c.words, c.selWords],
    [c.chars, c.selChars],
    [c.lines, 0],
    [minutes(), 0],
  ];
  return pairs[d] ?? [c.words, c.selWords];
}

export function wordCountLabel(d = ui.wordDelimiter): string {
  const [all, sel] = shown(d);
  const [plural, singular] = LABELS[d] ?? LABELS[0];
  if (d === 3 && all === 0) return `≤ 1 ${singular}`;
  if (sel > 0 && sel < all) return `${sel} / ${all} ${plural}`;
  return `${all} ${all === 1 ? singular : plural}`;
}

export function WordCount() {
  let popover: HTMLUListElement | undefined;
  const close = () => setUi("wordCountPopover", false);
  const outside = (e: MouseEvent) => {
    const target = e.target as Node;
    if (
      ui.wordCountPopover &&
      !popover?.contains(target) &&
      !document.getElementById("footer-word-count")?.contains(target)
    ) {
      close();
    }
  };
  const escape = (e: KeyboardEvent) => {
    if (ui.wordCountPopover && e.key === "Escape") close();
  };
  onMount(() => {
    document.addEventListener("mousedown", outside, true);
    document.addEventListener("keydown", escape, true);
  });
  onCleanup(() => {
    document.removeEventListener("mousedown", outside, true);
    document.removeEventListener("keydown", escape, true);
  });
  const rows = () => [
    { id: "footer-word-count-td", value: ui.counts.words },
    { id: "footer-char-count-td", value: ui.counts.chars },
    { id: "footer-line-count-td", value: ui.counts.lines },
    { id: "footer-read-time-count-td", value: minutes() || "≤ 1" },
  ];
  return (
    <>
      <span
        id="footer-word-count"
        class="footer-item footer-item-right"
        classList={{ active: ui.wordCountPopover }}
        onClick={() => setUi("wordCountPopover", !ui.wordCountPopover)}
      >
        <span id="footer-word-count-label">{wordCountLabel()}</span>
      </span>
      <Show when={ui.wordCountPopover}>
        <ul
          ref={popover}
          id="footer-word-count-info"
          class="dropdown-menu"
          classList={{ "ty-show-word-count-in-selection": ui.counts.selChars > 0 }}
          role="menu"
        >
          <li>
            <table class="ty-footer-word-count-all">
              <tbody>
                <For each={rows()}>
                  {(row, i) => (
                    <tr
                      classList={{ "ty-word-count-active": ui.wordDelimiter === i() }}
                      data-delimiter={i()}
                      onClick={() => {
                        setDelimiter(i());
                        close();
                      }}
                    >
                      <td id={row.id}>{row.value}</td>
                      <td>{LABELS[i()][0]}</td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </li>
          <li class="divider footer-word-count-selection" />
          <li class="footer-word-count-selection footer-word-count-info-line">
            In Selection: <span id="footer-word-count-td-sel">{ui.counts.selWords}</span> Words,{" "}
            <span id="footer-char-count-td-sel">{ui.counts.selChars}</span> Characters
          </li>
        </ul>
      </Show>
    </>
  );
}
