import { expect, it } from "vitest";
import { counted } from "../../scripts/check-size.ts";

it("leaves the engine's wasm and its two workers out, and counts every file of the views", () => {
  expect(["kosmeo_bg.wasm", "engine-wasm.worker-Cs-d91kF.js", "engine-js.worker-BEtrHAIM.js"].filter(counted)).toEqual([]);
  const views = ["index.js", "headless.js", "renderer-WIvClUND.js", "style.css", "types/index.d.ts", "types\\graph\\GraphView.d.ts"];
  expect(views.filter(counted)).toEqual(views);
  // A view chunk whose name only starts like the engine's is the views'
  expect(counted("engine-run-AbC123.js")).toBe(true);
});
