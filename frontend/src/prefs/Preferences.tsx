// Separate Preferences window exposing Appearance, Theme, Themes folder picker,
// Markdown flavor toggles, autoNumberMath, remote resource policy, and YAML export settings.
//
// Adapted from Marpora (`web/src/prefs/Preferences.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createSignal, For, Match, Show, Switch } from "solid-js";
import { activeThemeName, type Appearance, type Backend, type Settings, type ThemeInfo } from "../ipc";
import { DARK_THEME_ID, LIGHT_THEME_ID } from "../chrome/theme";

type Item =
  | {
      kind: "check";
      label: string;
      checked(s: Settings): boolean;
      change(on: boolean): void;
    }
  | {
      kind: "select";
      label: string;
      options(): [value: string, label: string][];
      value(s: Settings): string;
      change(value: string): void;
    }
  | {
      kind: "text";
      label: string;
      placeholder?: string;
      readOnly?: boolean;
      value(s: Settings): string;
    }
  | {
      kind: "buttons";
      buttons: { label: string; run(): void }[];
    };

interface Group {
  title: string;
  hint?: string;
  items: Item[];
}

interface Panel {
  name: string;
  note?: string;
  groups: Group[];
}

const matches = (query: string, text: string) => query !== "" && text.toLowerCase().includes(query.toLowerCase());

export function Preferences(props: { backend: Backend; settings: Settings; themes: ThemeInfo[] }) {
  const [settings, setSettings] = createSignal(props.settings);
  const [themes, setThemes] = createSignal(props.themes);
  const [active, setActive] = createSignal(0);
  const [query, setQuery] = createSignal("");

  props.backend.onSettingsChanged((s) => {
    setSettings(s);
    void props.backend.listThemes().then(setThemes, () => {});
  });

  const update = (patch: Partial<Settings>) => {
    const cur = settings();
    const next: Settings = {
      ...cur,
      ...patch,
      theme: patch.theme ? { ...patch.theme } : { ...cur.theme },
      flavor: patch.flavor ? { ...patch.flavor } : { ...cur.flavor },
    };
    void props.backend.updateSettings(next).then(setSettings);
  };

  const setActiveTheme = (themeName: string) => {
    const cur = settings();
    const darkSlot =
      cur.appearance === "Dark" ||
      (cur.appearance === "Auto" &&
        typeof window !== "undefined" &&
        window.matchMedia?.("(prefers-color-scheme: dark)").matches);
    const nextTheme = darkSlot
      ? { ...cur.theme, dark: themeName, appearance: cur.appearance }
      : { ...cur.theme, light: themeName, appearance: cur.appearance };
    update({ theme: nextTheme });
  };

  const themeOptions = (): [string, string][] => {
    const options: [string, string][] = [
      [LIGHT_THEME_ID, "Jotter Light (Bundled)"],
      [DARK_THEME_ID, "Jotter Dark (Bundled)"],
    ];
    for (const t of themes()) {
      if (!options.some(([id]) => id === t.name)) {
        options.push([t.name, t.name]);
      }
    }
    return options;
  };

  const flavorCheck = (label: string, key: keyof Settings["flavor"]): Item => ({
    kind: "check",
    label,
    checked: (s) => s.flavor[key],
    change: (on) => update({ flavor: { ...settings().flavor, [key]: on } }),
  });

  const pickThemesFolder = async () => {
    const picked = await props.backend.pickFolder(settings().themesDir ?? undefined);
    if (picked) {
      const cur = settings();
      const next = await props.backend.updateSettings({
        ...cur,
        themesDir: picked,
        theme: { ...cur.theme },
        flavor: { ...cur.flavor },
      });
      setSettings(next);
      setThemes(await props.backend.listThemes().catch(() => []));
    }
  };

  const panels: Panel[] = [
    {
      name: "Appearance",
      groups: [
        {
          title: "Appearance & Theme",
          items: [
            {
              kind: "select",
              label: "Appearance",
              options: () => [
                ["Light", "Light"],
                ["Dark", "Dark"],
                ["Auto", "Follow System"],
              ],
              value: (s) => s.appearance,
              change: (value) => {
                const appearance = value as Appearance;
                update({ appearance, theme: { ...settings().theme, appearance } });
              },
            },
            {
              kind: "select",
              label: "Theme",
              options: themeOptions,
              value: (s) => activeThemeName(s),
              change: (value) => setActiveTheme(value),
            },
            {
              kind: "text",
              label: "Themes folder",
              placeholder: "Bundled defaults only",
              readOnly: true,
              value: (s) => s.themesDir ?? "",
            },
            {
              kind: "buttons",
              buttons: [{ label: "Choose Themes Folder…", run: () => void pickThemesFolder() }],
            },
          ],
        },
        {
          title: "Window",
          items: [
            {
              kind: "check",
              label: "Show status bar",
              checked: (s) => s.showStatusBar,
              change: (on) => update({ showStatusBar: on }),
            },
          ],
        },
      ],
    },
    {
      name: "Markdown",
      note: "(Syntax changes take effect in newly loaded or reloaded documents.)",
      groups: [
        {
          title: "Syntax Support",
          items: [
            flavorCheck("Inline Math (e.g. $\\LaTeX$)", "inlineMath"),
            flavorCheck("Subscript (e.g. H~2~O)", "subscript"),
            flavorCheck("Superscript (e.g. X^2^)", "superscript"),
            flavorCheck("Highlight (e.g. ==key==)", "highlight"),
          ],
        },
        {
          title: "Math",
          items: [
            {
              kind: "check",
              label: "Auto-number display math equations",
              checked: (s) => s.autoNumberMath,
              change: (on) => update({ autoNumberMath: on }),
            },
          ],
        },
      ],
    },
    {
      name: "Security",
      groups: [
        {
          title: "Network & Themes",
          hint: "Allow remote images, fonts, and stylesheets (e.g. web fonts in Typora themes). Applies immediately to standalone exports; WebView2 live-editor CSP changes take effect on next app launch.",
          items: [
            {
              kind: "check",
              label: "Allow remote resources",
              checked: (s) => s.allowRemote,
              change: (on) => update({ allowRemote: on }),
            },
          ],
        },
      ],
    },
    {
      name: "Export",
      groups: [
        {
          title: "YAML Front Matter",
          hint: "Keep disabled unless you trust export directives inside Markdown files.",
          items: [
            {
              kind: "check",
              label: "Allow YAML export settings",
              checked: (s) => s.allowYamlExportSettings,
              change: (on) => update({ allowYamlExportSettings: on }),
            },
          ],
        },
      ],
    },
  ];

  const groupHit = (g: Group) => matches(query(), g.title) || (g.hint !== undefined && matches(query(), g.hint));
  const itemHit = (item: Item) =>
    item.kind === "buttons" ? item.buttons.some((b) => matches(query(), b.label)) : matches(query(), item.label);
  const panelHit = (p: Panel) => p.groups.some((g) => groupHit(g) || g.items.some(itemHit));
  const searching = () => query() !== "";
  const nothingFound = () => searching() && !panels.some(panelHit);

  const renderItem = (item: Item) => (
    <Switch>
      <Match when={item.kind === "check" && item}>
        {(it) => (
          <div class="checkbox row" classList={{ "search-hit": itemHit(it()) }}>
            <label>
              <input
                type="checkbox"
                checked={it().checked(settings())}
                onChange={(e) => it().change(e.currentTarget.checked)}
              />
              {it().label}
            </label>
          </div>
        )}
      </Match>
      <Match when={item.kind === "select" && item}>
        {(it) => (
          <table class="label-input-group">
            <tbody>
              <tr classList={{ "search-hit": itemHit(it()) }}>
                <td>
                  <span>{it().label}</span>
                </td>
                <td>
                  <div class="row">
                    <select
                      aria-label={it().label}
                      value={it().value(settings())}
                      onChange={(e) => it().change(e.currentTarget.value)}
                    >
                      <For each={it().options()}>
                        {([value, label]) => (
                          <option value={value} selected={value === it().value(settings())}>
                            {label}
                          </option>
                        )}
                      </For>
                    </select>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        )}
      </Match>
      <Match when={item.kind === "text" && item}>
        {(it) => (
          <table class="label-input-group">
            <tbody>
              <tr classList={{ "search-hit": itemHit(it()) }}>
                <td>
                  <span>{it().label}</span>
                </td>
                <td>
                  <div class="row">
                    <input
                      type="text"
                      aria-label={it().label}
                      placeholder={it().placeholder}
                      readOnly={it().readOnly}
                      value={it().value(settings())}
                    />
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        )}
      </Match>
      <Match when={item.kind === "buttons" && item}>
        {(it) => (
          <div class="row" classList={{ "search-hit": itemHit(it()) }} style={{ "margin-top": "6px" }}>
            <For each={it().buttons}>
              {(b) => (
                <button type="button" aria-label={b.label} class="btn btn-default" onClick={() => b.run()}>
                  {b.label}
                </button>
              )}
            </For>
          </div>
        )}
      </Match>
    </Switch>
  );

  return (
    <div class="window">
      <div class="window-content">
        <div class="pane-group" classList={{ "on-performance-search": searching() }}>
          <div class="pane-sm sidebar">
            <ul class="list-group">
              <li class="list-group-header">
                <div>
                  <input
                    class="search-input"
                    type="search"
                    placeholder="Search preferences…"
                    value={query()}
                    onInput={(e) => setQuery(e.currentTarget.value.trim())}
                  />
                </div>
              </li>
              <li class="list-group-content">
                <For each={panels}>
                  {(p, i) => (
                    <span
                      class="nav-group-item"
                      classList={{ active: active() === i(), "no-search-hit": searching() && !panelHit(p) }}
                      onClick={() => setActive(i())}
                    >
                      {p.name}
                    </span>
                  )}
                </For>
              </li>
            </ul>
          </div>
          <div class="pane">
            <div class="content no-results" classList={{ "display-none": !nothingFound() }}>
              <div>No results found for "{query()}"</div>
            </div>
            <For each={panels}>
              {(p, i) => (
                <div
                  class="content"
                  classList={{ "display-none": nothingFound() || active() !== i() }}
                  data-panel={p.name.toLowerCase()}
                >
                  <Show when={p.note}>
                    <div class="panel-content-hint row" style={{ "margin-left": "0px" }}>
                      {p.note}
                    </div>
                  </Show>
                  <For each={p.groups}>
                    {(g) => (
                      <div class="input-group" classList={{ "search-hit": groupHit(g) }}>
                        <h5 class="input-group-header">
                          <span class="input-group-header-title">{g.title}</span>
                          <Show when={g.hint}>
                            <span class="input-group-header-hint">{g.hint}</span>
                          </Show>
                        </h5>
                        <div class="input-group-content">
                          <For each={g.items}>{renderItem}</For>
                        </div>
                      </div>
                    )}
                  </For>
                </div>
              )}
            </For>
          </div>
        </div>
      </div>
    </div>
  );
}
