import { expect, it } from "vitest";
import { counted, importsOf, sceneChunk, threeD, verdict, withoutCss } from "../../scripts/check-size.ts";

it("counts what a browser loads: the views' chunks and style.css, not the engine's files or the declarations", () => {
  expect(["engine-wasm.worker-Cs-d91kF.js", "engine-js.worker-BEtrHAIM.js"].filter(counted)).toEqual([]);
  // A WASM module in the kit's dist is counted: the app's bundler takes kosmeo_bg.wasm from kosmeo itself
  expect(counted("kosmeo_bg.wasm")).toBe(true);
  expect(["types/index.d.ts", "types\\graph\\GraphView.d.ts"].filter(counted)).toEqual([]);
  const views = ["index.js", "headless.js", "renderer-WIvClUND.js", "styles.js", "style.css"];
  expect(views.filter(counted)).toEqual(views);
  // A view chunk whose name only starts like the engine's is the views'
  expect(counted("engine-run-AbC123.js")).toBe(true);
});

it("counts styles.js's own code, not its copy of style.css", () => {
  const css = '.a{font:"Mono"}\n/*$vite$:1*/';
  const js = 'var e = ".a{font:\\"Mono\\"}";\nfunction t() {}\nexport { e as STYLES, t as injectStyles };\n';
  expect(withoutCss(js, css)).toBe('var e = "";\nfunction t() {}\nexport { e as STYLES, t as injectStyles };\n');
  // A styles.js that carries the CSS some other way is refused, not counted twice
  expect(withoutCss("var e = 1;", css)).toBeNull();
});

it("reads every import form a chunk uses, and no package or worker reference", () => {
  const code = [
    'import { a } from "./a-1.js";',
    'export { b } from "./b-2.js";',
    'import "./c-3.js";',
    'import{d}from"./a-1.js";',
    'const m = () => import("./d-4.js");',
    'import x from "react";',
    'const k = import("kosmeo");',
    'new URL("./engine-wasm.worker-X.js", import.meta.url);',
  ].join("\n");
  expect(importsOf(code)).toEqual(["a-1.js", "b-2.js", "c-3.js", "d-4.js"]);
});

it("finds the 3D chunk by its module's name, and only one", () => {
  expect(sceneChunk(["index.js", "scene3d-Idq5qSIc.js", "pick-mhmbWWsp.js"])).toBe("scene3d-Idq5qSIc.js");
  expect(sceneChunk(["index.js", "pick-mhmbWWsp.js"])).toBeNull();
  expect(sceneChunk(["scene3d-a.js", "scene3d-b.js"])).toBeNull();
  expect(sceneChunk(["types/graph3d/scene3d-x.js"])).toBeNull();
});

it("puts in 3d the 3D chunk and what only it reaches; a chunk shared with 2D stays in core; a cycle ends", () => {
  const imports = new Map([
    ["index.js", ["a.js", "renderer.js", "scene3d-x.js"]],
    ["headless.js", []],
    ["renderer.js", ["shared.js"]],
    ["scene3d-x.js", ["shared.js", "only3d.js", "a.js"]],
    ["only3d.js", ["deep3d.js"]],
    ["deep3d.js", ["scene3d-x.js"]],
    ["a.js", []],
    ["shared.js", []],
  ]);
  expect([...threeD(imports, "scene3d-x.js")].sort()).toEqual(["deep3d.js", "only3d.js", "scene3d-x.js"]);
});

it("warns outside CI within 32 bytes over, and fails in CI at one byte over", () => {
  expect(verdict(88_000, 88_000, true)).toBe("pass");
  expect(verdict(88_001, 88_000, true)).toBe("fail");
  expect(verdict(88_032, 88_000, false)).toBe("warn");
  expect(verdict(88_033, 88_000, false)).toBe("fail");
});
