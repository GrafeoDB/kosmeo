import { expect, it } from "vitest";
import { counted, withoutCss } from "../../scripts/check-size.ts";

it("counts what a browser loads: the views' chunks and style.css, not the engine's files or the declarations", () => {
  expect(["kosmeo_bg.wasm", "engine-wasm.worker-Cs-d91kF.js", "engine-js.worker-BEtrHAIM.js"].filter(counted)).toEqual([]);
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
