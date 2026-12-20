import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const frontendDir = resolve(here, "..");
const repoRoot = resolve(frontendDir, "..");
const outDir = join(frontendDir, "src", "md", "pkg");
const wasmPath = join(repoRoot, "target", "wasm32-unknown-unknown", "release", "jotter_md.wasm");

function resolveWasmBindgen() {
  if (process.env.WASM_BINDGEN_BIN && existsSync(process.env.WASM_BINDGEN_BIN)) {
    return process.env.WASM_BINDGEN_BIN;
  }
  const probe = spawnSync("wasm-bindgen", ["--version"], { stdio: "ignore", shell: process.platform === "win32" });
  if (probe.status === 0) {
    return "wasm-bindgen";
  }
  throw new Error(
    "wasm-bindgen not found. Install wasm-bindgen-cli 0.2.129 on PATH or set WASM_BINDGEN_BIN.",
  );
}

function run(cmd, args, cwd) {
  const res = spawnSync(cmd, args, {
    cwd,
    stdio: "inherit",
    shell: process.platform === "win32" && !cmd.includes("\\") && !cmd.includes("/"),
  });
  if (res.error) throw res.error;
  if (res.status !== 0) process.exit(res.status ?? 1);
}

run(
  "cargo",
  ["build", "-p", "jotter-md", "--features", "wasm", "--target", "wasm32-unknown-unknown", "--release"],
  repoRoot,
);

const wasmBindgen = resolveWasmBindgen();
run(wasmBindgen, [wasmPath, "--target", "web", "--out-dir", outDir], repoRoot);
