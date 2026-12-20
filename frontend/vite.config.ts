import { defineConfig } from "vite";
import solid from "vite-plugin-solid";
import { vendorPlugin } from "./src/vendor-plugin.ts";

// Tauri expects a fixed port and does not need the browser to open.
export default defineConfig({
  plugins: [solid(), vendorPlugin()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  // Loaded on demand; listed so the dev server doesn't discover them late and reload.
  optimizeDeps: { include: ["mermaid", "flowchart.js", "raphael", "lodash/core"] },
  build: {
    outDir: "../web",
    emptyOutDir: true,
    target: "esnext",
    sourcemap: true,
    rollupOptions: {
      input: {
        main: "index.html",
        preferences: "preferences.html",
        about: "about.html",
        exportRender: "export-render.html",
      },
    },
    // CodeMirror modes load on demand; inlining them would bloat the bundle.
    assetsInlineLimit: (file) => (file.includes("codemirror") ? false : undefined),
  },
  test: { environment: "jsdom", exclude: ["**/node_modules/**", "e2e/**"] },
});
