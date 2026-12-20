// Typora 1 stylesheet cascade loader via `<link rel="stylesheet">` tags.
// ZERO CSS rewriting: external themes are served verbatim by the Rust shell at
// `http://jotter-theme.localhost/...`, and bundled defaults load from `/themes/...`.
//
// Cascade order:
//   1. `#theme-css`           (current theme)
//   2. `#theme-base-user-css` (`base.user.css`, if present)
//   3. `#theme-user-css`      (`{theme}.user.css`, if present)
//
// Adapted in concept from Marpora (`web/src/chrome/theme.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import type { Appearance, Backend, ThemeManifest } from "../ipc";

export const THEME_PROTOCOL_ORIGIN = "http://jotter-theme.localhost";
export const LIGHT_THEME_ID = "jotter-light";
export const DARK_THEME_ID = "jotter-dark";

function ensureLink(id: string, href: string | null): Promise<void> {
  const existing = document.getElementById(id);
  if (!href) {
    existing?.remove();
    return Promise.resolve();
  }

  let link: HTMLLinkElement;
  if (existing instanceof HTMLLinkElement) {
    link = existing;
  } else {
    existing?.remove();
    link = document.createElement("link");
    link.id = id;
    link.rel = "stylesheet";
  }

  // Re-append to guarantee cascade order (`#theme-css` -> `#theme-base-user-css` -> `#theme-user-css`).
  document.head.append(link);

  if (link.getAttribute("href") === href) {
    return Promise.resolve();
  }

  return new Promise((resolve) => {
    const done = () => resolve();
    link.addEventListener("load", done, { once: true });
    link.addEventListener("error", done, { once: true });
    link.href = href;
  });
}

export function bundledThemeUrl(id: string): string {
  const safeId = id === DARK_THEME_ID ? DARK_THEME_ID : LIGHT_THEME_ID;
  const base = import.meta.env.BASE_URL || "/";
  return `${base}themes/${safeId}.css`;
}

export function resolveFallbackThemeId(appearance: Appearance): string {
  if (appearance === "Dark") return DARK_THEME_ID;
  if (
    appearance === "Auto" &&
    typeof window !== "undefined" &&
    window.matchMedia?.("(prefers-color-scheme: dark)").matches
  ) {
    return DARK_THEME_ID;
  }
  return LIGHT_THEME_ID;
}

export async function applyManifest(manifest: ThemeManifest): Promise<string> {
  await ensureLink("theme-css", manifest.themeCssUrl);
  await ensureLink("theme-base-user-css", manifest.baseUserCssUrl);
  await ensureLink("theme-user-css", manifest.themeUserCssUrl);
  document.body.dataset.theme = manifest.name;
  return manifest.name;
}

/**
 * Load and apply `name` via `<link rel="stylesheet">` tags without rewriting any CSS.
 * Returns the theme name actually applied.
 */
export async function applyTheme(
  backend: Backend,
  name?: string | null,
  appearance: Appearance = "Auto",
): Promise<string> {
  const fallbackId = resolveFallbackThemeId(appearance);
  const manifest = await backend.themeManifest(name ?? fallbackId).catch((): ThemeManifest => {
    const url = bundledThemeUrl(fallbackId);
    return {
      name: fallbackId,
      source: "builtin",
      themeCssUrl: url,
      baseUserCssUrl: null,
      themeUserCssUrl: null,
      stylesheets: [url],
      appearance,
    };
  });
  return applyManifest(manifest);
}
