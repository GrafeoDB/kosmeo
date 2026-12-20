import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";
import pkg from "./package.json" with { type: "json" };

// The engine and React stay the app's: every dependency and peer is external, subpaths included
const names = [...Object.keys(pkg.dependencies), ...Object.keys(pkg.peerDependencies)];
const external = (id: string) => names.some((name) => id === name || id.startsWith(`${name}/`));

/**
 * The workers stay files in an app's build: an app's Vite inlines a file under its assetsInlineLimit (4 kB; a small
 * worker entry can be) as a data: URL, which `worker-src 'self'` refuses. `?no-inline` keeps it a file (Vite drops the
 * query); a server ignores it.
 */
function workersStayFiles(): Plugin {
  return {
    name: "kosmeo-view-workers-stay-files",
    apply: "build",
    enforce: "post",
    generateBundle(_options, bundle) {
      for (const chunk of Object.values(bundle)) {
        if (chunk.type === "chunk") chunk.code = chunk.code.replace(/(new URL\("[^"?]*\.worker-[\w-]+\.js)(", import\.meta\.url\))/g, "$1?no-inline$2");
      }
    },
  };
}

/**
 * The engine worker gets kosmeo_bg.wasm's URL from the page (engine-wasm.ts), so kosmeo/asset's own default, the file
 * beside its glue, goes: library mode would otherwise inline a second copy into the worker, as base64.
 */
function wasmFromPage(): Plugin {
  return {
    name: "kosmeo-view-wasm-from-page",
    enforce: "pre",
    transform(code, id) {
      // kosmeo/asset/kosmeo.js, under node_modules or where the workspace link resolves it
      if (!/[\\/]asset[\\/]kosmeo\.js$/.test(id)) return null;
      const out = code.replace("new URL('kosmeo_bg.wasm', import.meta.url)", "undefined");
      if (out === code) throw new Error("kosmeo/asset no longer loads kosmeo_bg.wasm by new URL: see wasmFromPage");
      return out;
    },
  };
}

/** JSR pairs each entry with its declarations only through this first line (package.json's `types`, relative). */
function selfTypes(): Plugin {
  return {
    name: "kosmeo-view-self-types",
    apply: "build",
    enforce: "post",
    generateBundle(_options, bundle) {
      for (const chunk of Object.values(bundle)) {
        if (chunk.type === "chunk" && chunk.isEntry) chunk.code = `// @ts-self-types="./types/${chunk.name}.d.ts"\n${chunk.code}`;
      }
    },
  };
}

export default defineConfig({
  plugins: [react(), workersStayFiles(), selfTypes()],
  // ES workers, as the views start them ({ type: "module" }): an IIFE one reads import.meta.url as self.location.href
  // and each in one file, kosmeo's GPU driver with it: an app's bundler copies a worker without reading its imports
  worker: { format: "es", plugins: () => [wasmFromPage()], rolldownOptions: { output: { codeSplitting: false } } },
  // Relative asset URLs, so the workers and kosmeo_bg.wasm are found wherever the package is served from
  base: "./",
  build: {
    target: "es2022",
    assetsDir: ".",
    // The workers and the WASM module stay files (a page's CSP may allow `worker-src 'self'` only)
    assetsInlineLimit: 0,
    lib: { entry: { index: "src/index.ts", headless: "src/headless.ts", parts: "src/parts.ts", styles: "src/styles.ts" }, formats: ["es"], fileName: (_format, name) => `${name}.js`, cssFileName: "style" },
    rollupOptions: { external },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./tests/setup.ts"],
    // The stylesheet as kosmeo-view/styles carries it, for its test; the views' own CSS imports stay empty in jsdom
    css: { include: [/kosmeo-view\.css\?inline/] },
    include: ["tests/unit/**/*.test.{ts,tsx}"],
  },
});
