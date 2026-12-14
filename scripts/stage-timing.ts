// node scripts/stage-timing.ts   (after build-wasm) Times every combination the home stage offers, on the built
// package, as a Markdown table: the median of 3 runs. Node runs the same V8 as Chrome, so it stands in for the page.
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
// @ts-ignore: the site's stage is plain JavaScript in docs/, with no types of its own
import { DATASETS, PRESETS, dimsFor, optionsFor } from "../docs/assets/stage.js";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const k = await import(pathToFileURL(join(ROOT, "crates", "bindings", "wasm", "pkg", "index.js")).href);
await k.default();
const only = process.argv[2]; // optional dataset id, to time one dataset

console.log("| dataset | preset | dim | ms | drawn as | overlaps | crossings | hidden |\n| --- | --- | --- | ---: | --- | ---: | ---: | --- |");
for (const d of DATASETS) {
  if (only && d.id !== only) continue;
  const g = JSON.parse(readFileSync(join(ROOT, "docs", "assets", "graphs", `${d.file}.json`), "utf8"));
  for (const preset of PRESETS) {
    for (const dim of dimsFor(preset)) {
      const times: number[] = [];
      let row = "";
      for (let run = 0; run < 3; run++) {
        const o = optionsFor(new k.Options(), g, preset, dim, 1);
        const t = performance.now();
        const r = await k.runLayout(g.nodeType.length, new Uint32Array(g.edges), o, { frames: false });
        times.push(performance.now() - t);
        row = `${r.drawnAs} | ${r.clash} | ${r.crossings} | ${dim === "2.5D" ? (r.hidden?.type ?? "nothing") : ""}`;
        r.free(); o.free();
      }
      times.sort((a, b) => a - b);
      console.log(`| ${d.id} | ${preset} | ${dim} | ${Math.round(times[1])} | ${row} |`);
    }
  }
}
