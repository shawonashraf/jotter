// @vitest-environment node
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { vendorFile, walkPosix } from "../src/vendor-plugin";

const MODULES_DIR = resolve(import.meta.dirname, "../node_modules");

describe("vendor-plugin Windows POSIX handling", () => {
  it("vendorFile_resolves_mathjax_with_posix_slashes_on_windows", () => {
    const texSvgPrefixed = vendorFile("/vendor/mathjax/tex-svg.js", MODULES_DIR);
    const texSvgStripped = vendorFile("/mathjax/tex-svg.js", MODULES_DIR);
    const textMacros = vendorFile("/mathjax/input/tex/extensions/textmacros.js", MODULES_DIR);
    const fontChunk = vendorFile("/@mathjax/mathjax-newcm-font/svg/dynamic/arrows.js", MODULES_DIR);

    expect(texSvgPrefixed).not.toBeNull();
    expect(texSvgStripped).not.toBeNull();
    expect(textMacros).not.toBeNull();
    expect(fontChunk).not.toBeNull();

    for (const resolved of [texSvgPrefixed, texSvgStripped, textMacros, fontChunk]) {
      expect(resolved?.endsWith(".js")).toBe(true);
      expect(existsSync(resolved!)).toBe(true);
    }

    expect(vendorFile("/mathjax/../../package.json", MODULES_DIR)).toBeNull();
    expect(vendorFile("/mathjax/..\\..\\package.json", MODULES_DIR)).toBeNull();
    expect(vendorFile("/mathjax/..%5c..%5cpackage.json", MODULES_DIR)).toBeNull();
    expect(vendorFile("/vendor/mathjax/%2e%2e/%2e%2e/package.json", MODULES_DIR)).toBeNull();
  });

  it("walkPosix_emits_forward_slash_relative_paths", () => {
    const mathjaxFiles = walkPosix(resolve(MODULES_DIR, "mathjax"));
    const fontFiles = walkPosix(resolve(MODULES_DIR, "@mathjax/mathjax-newcm-font"));

    expect(mathjaxFiles.length).toBeGreaterThan(0);
    expect(fontFiles.length).toBeGreaterThan(0);
    expect(mathjaxFiles).toContain("tex-svg.js");

    for (const rel of [...mathjaxFiles, ...fontFiles]) {
      expect(rel).not.toContain("\\");
    }
  });

  it("codemirror_loader_uses_csp_safe_external_script_src_without_inline_code", () => {
    const cmSource = readFileSync(resolve(import.meta.dirname, "../src/cm.ts"), "utf8");
    expect(cmSource).toContain("script.src = url");
    expect(cmSource).not.toMatch(/script\.(text|textContent|innerHTML)\s*=/);
  });
});
