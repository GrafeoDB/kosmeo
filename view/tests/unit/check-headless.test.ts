import { expect, it } from "vitest";
import { rendererImports } from "../../scripts/check-headless.ts";

const files: Record<string, string> = {
  "d/headless.js": `export { a as pca3 } from "./pca-1.js";`,
  "d/pca-1.js": `import { b } from "./maths-2.js"; export { b as a };`,
  "d/maths-2.js": `import "./pca-1.js"; export const b = 1;`,
  "d/bad.js": `export { a } from "./pca-1.js"; import { x } from "./view-3.js";`,
  "d/view-3.js": `import { jsx } from "react/jsx-runtime"; import "./graph.css"; const t = await import("three"); import { Sigma } from 'sigma';`,
};
const read = (path: string) => files[path.replaceAll("\\", "/")]!;

it("follows the relative imports and finds none from a clean entry, through a cycle", () => {
  expect(rendererImports("d/headless.js", read)).toEqual([]);
});

it("finds React, CSS, a dynamic three.js and Sigma a chunk imports", () => {
  expect(rendererImports("d/bad.js", read).map((line) => line.replace(/^.*-> /, ""))).toEqual(["react/jsx-runtime", "./graph.css", "three", "sigma"]);
});
