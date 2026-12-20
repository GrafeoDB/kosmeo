// Checks that Node loads every `asset` export by name: each carries a `node` condition to its WASM entry, which reads
// kosmeo_bg.wasm from disk, so an app's tests under Node (jsdom included) lay out with the engine instead of failing
// to fetch the .wasm beside the asset glue. Run: node scripts/check-node-exports.ts [PKG], PKG the built package
// (`crates/bindings/wasm/pkg` unless given).
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [pkg = "crates/bindings/wasm/pkg"] = process.argv.slice(2);
// An app with the package installed under its own name, so each import resolves as an app's does
const app = mkdtempSync(join(tmpdir(), "kosmeo-node-"));
mkdirSync(join(app, "node_modules"));
symlinkSync(resolve(pkg), join(app, "node_modules", "kosmeo"), "junction");
const failures: string[] = [];
try {
  // Each entry with a preset its engines draw
  const entries: Array<[string, string]> = [
    ["kosmeo/asset", "kosmeo"],
    ["kosmeo/energy/asset", "kosmeo"],
    ["kosmeo/force/asset", "classic"],
    ["kosmeo/layered/asset", "tree"],
  ];
  for (const [name, preset] of entries) {
    const probe = join(app, `${name.replaceAll("/", "-")}.mjs`);
    writeFileSync(
      probe,
      [
        `const k = await import(${JSON.stringify(name)});`,
        "await k.default();",
        "const options = new k.Options();",
        `options.preset = ${JSON.stringify(preset)};`,
        "const run = new k.Layout(3, new Uint32Array([0, 1, 1, 2]), options);",
        "while (!run.step(100)) {}",
        'export const ok = k.backend() === "wasm" && run.result().positions.length === 6;',
      ].join("\n"),
    );
    let ok = false;
    try {
      ok = (await import(pathToFileURL(probe).href)).ok;
    } catch (error) {
      console.log(`      ${String((error as Error).message ?? error)}`);
    }
    console.log(`${ok ? "ok  " : "FAIL"}  ${name} loads under Node and lays out`);
    if (!ok) failures.push(name);
  }
} finally {
  rmSync(app, { recursive: true, force: true });
}
if (failures.length > 0) process.exit(1);
