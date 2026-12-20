import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";
import pkg from "./package.json" with { type: "json" };

// The engine and React stay the app's: every dependency and peer is external, subpaths included
const names = [...Object.keys(pkg.dependencies), ...Object.keys(pkg.peerDependencies)];
const external = (id: string) => names.some((name) => id === name || id.startsWith(`${name}/`));

// A worker's URL as library mode writes it, which an app's bundler copies as an asset without reading its imports
const LIB_WORKER = /new URL\(\s*\/\* @vite-ignore \*\/\s*new URL\("([^"?]+\.worker-[\w-]+\.js)", import\.meta\.url\)\.href,\s*"" \+ import\.meta\.url\s*\)/g;
const WORKER_FILE = /\.worker-[\w-]+\.js/g;

/**
 * The workers' URLs as `new Worker(new URL("./x.worker-hash.js", import.meta.url), { type: "module" })`, the form
 * Vite and webpack build a worker from, its bare kosmeo imports resolved to the app's kosmeo. `?no-inline` keeps a
 * worker a file where a bundler takes it for an asset under its inline limit, a data: URL `worker-src 'self'` refuses
 * (Vite drops the query); a server ignores it.
 */
function workersStayFiles(): Plugin {
  return {
    name: "kosmeo-view-workers-stay-files",
    apply: "build",
    enforce: "post",
    generateBundle(_options, bundle) {
      for (const chunk of Object.values(bundle)) {
        if (chunk.type !== "chunk" || chunk.fileName.includes(".worker-")) continue;
        chunk.code = chunk.code.replace(LIB_WORKER, 'new URL("./$1?no-inline", import.meta.url)');
        const named = chunk.code.match(WORKER_FILE)?.length ?? 0;
        const plain = chunk.code.match(/new URL\("\.\/[^"?]+\.worker-[\w-]+\.js\?no-inline", import\.meta\.url\)/g)?.length ?? 0;
        if (named !== plain) this.error(`${chunk.fileName} names a worker in a form other than new URL("./x.worker-hash.js", import.meta.url)`);
      }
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
  // ES workers, as the views start them ({ type: "module" }): an IIFE one reads import.meta.url as self.location.href.
  // kosmeo stays a bare import in them too, so the app's bundler builds each worker from the app's own kosmeo (one
  // kosmeo_bg.wasm, the main thread's version) and the plain-JS build only into kosmeo-view/js-engine's worker
  worker: { format: "es", rolldownOptions: { external, output: { codeSplitting: false } } },
  // Relative asset URLs, so the workers are found wherever the package is served from
  base: "./",
  build: {
    target: "es2022",
    assetsDir: ".",
    // The workers stay files (a page's CSP may allow `worker-src 'self'` only)
    assetsInlineLimit: 0,
    lib: { entry: { index: "src/index.ts", headless: "src/headless.ts", parts: "src/parts.ts", styles: "src/styles.ts", "js-engine": "src/js-engine.ts" }, formats: ["es"], fileName: (_format, name) => `${name}.js`, cssFileName: "style" },
    rollupOptions: { external },
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./tests/setup.ts"],
    // The stylesheet as kosmeo-view/styles carries it, for its test; the views' own CSS imports stay empty in jsdom
    css: { include: [/kosmeo-view\.css\?inline/] },
    // Node fetches no kosmeo_bg.wasm beside kosmeo/asset's glue: the main thread's engine runs on the same build with
    // its module inlined
    alias: [{ find: /^kosmeo\/asset$/, replacement: "kosmeo/wasm" }],
    include: ["tests/unit/**/*.test.{ts,tsx}"],
  },
});
