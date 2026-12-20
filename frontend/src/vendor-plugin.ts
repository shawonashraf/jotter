// Windows-safe POSIX MathJax vendor plugin for Vite.
//
// Adapted from Marpora (`web/vite.windows.config.ts`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import { createReadStream, existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join, posix, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

function defaultModulesDir(): string {
  if (import.meta.url.startsWith("file:")) {
    return fileURLToPath(new URL("../node_modules/", import.meta.url));
  }
  return resolve(process.cwd(), "node_modules");
}

/**
 * Packages served under `/vendor/<name>/` in their own directory layout, because
 * MathJax resolves extension and font chunk URLs at run time.
 */
const VENDOR: { name: string; include: (relPosixPath: string) => boolean }[] = [
  {
    name: "mathjax",
    include: (p) => p === "tex-svg.js" || /^(input|output|a11y|ui|adaptors)\/.*\.js$/.test(p),
  },
  {
    name: "@mathjax/mathjax-newcm-font",
    include: (p) => /^svg\/dynamic\/.*\.js$/.test(p),
  },
];

/** Recursively list all files under `dir` using POSIX forward-slash relative paths. */
export function walkPosix(dir: string, base = dir): string[] {
  return readdirSync(dir).flatMap((entry) => {
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) {
      return walkPosix(full, base);
    }
    const rel = relative(base, full).split(sep).join("/").replace(/\\/g, "/");
    return [rel];
  });
}

/**
 * Resolve a URL path under `/vendor/` (or already stripped of `/vendor`) to an
 * existing vendored file path on disk, or `null` if disallowed or missing.
 */
export function vendorFile(url: string, modulesDir = defaultModulesDir()): string | null {
  const raw = url.split("?")[0].split("#")[0];
  let decoded: string;
  try {
    decoded = decodeURIComponent(raw);
  } catch {
    return null;
  }
  if (decoded.includes("\0")) return null;

  // Normalize Windows backslashes to POSIX slashes before resolving dot segments
  // so `..` and `..\` traversal attempts are caught uniformly on Windows.
  const slashed = decoded.replace(/\\/g, "/");
  const normalized = posix.normalize(slashed).replace(/^\/+/, "");
  const withoutVendorPrefix = normalized.startsWith("vendor/") ? normalized.slice("vendor/".length) : normalized;

  if (
    !withoutVendorPrefix ||
    withoutVendorPrefix.startsWith("..") ||
    /^[a-zA-Z]:/.test(withoutVendorPrefix) ||
    slashed.includes("..")
  ) {
    return null;
  }

  for (const { name, include } of VENDOR) {
    const prefix = `${name}/`;
    if (!withoutVendorPrefix.startsWith(prefix)) continue;

    const rest = withoutVendorPrefix.slice(prefix.length);
    if (!rest || rest.startsWith("/") || rest.includes("..") || /^[a-zA-Z]:/.test(rest)) {
      return null;
    }
    if (!include(rest)) {
      return null;
    }

    const pkgRoot = resolve(modulesDir, ...name.split("/"));
    const candidate = resolve(pkgRoot, ...rest.split("/"));
    if (!candidate.startsWith(pkgRoot + sep)) {
      return null;
    }
    if (existsSync(candidate) && statSync(candidate).isFile()) {
      return candidate;
    }
    return null;
  }

  return null;
}

/** Vite plugin serving MathJax & NewCM font chunks in dev and emitting them in build. */
export function vendorPlugin(modulesDir = defaultModulesDir()): Plugin {
  return {
    name: "jotter-vendor",
    configureServer(server) {
      server.middlewares.use("/vendor", (req, res, next) => {
        const file = vendorFile(req.url ?? "", modulesDir);
        if (!file) return next();
        res.setHeader("Content-Type", "text/javascript; charset=utf-8");
        res.setHeader("X-Content-Type-Options", "nosniff");
        createReadStream(file).pipe(res);
      });
    },
    generateBundle() {
      for (const { name, include } of VENDOR) {
        const dir = resolve(modulesDir, ...name.split("/"));
        for (const rel of walkPosix(dir).filter(include)) {
          const diskPath = resolve(dir, ...rel.split("/"));
          this.emitFile({
            type: "asset",
            fileName: `vendor/${name}/${rel}`,
            source: readFileSync(diskPath),
          });
        }
      }
    },
  };
}
