// Checks `kosmeo/cytoscape` and `kosmeo/reactflow` in the built package (crates/bindings/wasm/pkg): a layout round
// trip through real Cytoscape.js (headless) and React Flow's node shape, rectangles kept apart for each preset family,
// the caller's own sizes and captions handed through, and the engine's refusals passed on.
// Run after ./scripts/build-wasm.sh and npm ci: node scripts/check-adapters.ts
import cytoscape from "cytoscape";
import type { Edge, Node } from "@xyflow/react";
import kosmeo from "../crates/bindings/wasm/pkg/cytoscape.js";
import { layoutReactFlow } from "../crates/bindings/wasm/pkg/reactflow.js";

cytoscape.use(kosmeo);
const failures: string[] = [];
const check = (name: string, ok: boolean, detail = "") => ok || failures.push(`${name}${detail ? `: ${detail}` : ""}`);

// A tree of 30 nodes and 8 more edges, with rectangles from 40 x 20 to 160 x 60, from a fixed seed
let seed = 7;
const rnd = () => (seed = (seed * 1103515245 + 12345) % 2147483648) / 2147483648;
const n = 30;
const pairs: [number, number][] = [];
for (let v = 1; v < n; v++) pairs.push([Math.floor(rnd() * v), v]);
const tree = pairs.slice();
for (let k = 0; k < 8; k++) {
  const a = Math.floor(rnd() * n), b = Math.floor(rnd() * n);
  if (a !== b) pairs.push([a, b]);
}
const width = Array.from({ length: n }, () => 40 + Math.floor(rnd() * 120));
const height = Array.from({ length: n }, () => 20 + Math.floor(rnd() * 40));

// Pairs of rectangles (given by their centres) that overlap by more than half a pixel both ways
function overlaps(cx: number[], cy: number[], w: number[], h: number[]): number {
  let count = 0;
  for (let i = 0; i < cx.length; i++) for (let j = i + 1; j < cx.length; j++) {
    const ox = Math.min(cx[i] + w[i] / 2, cx[j] + w[j] / 2) - Math.max(cx[i] - w[i] / 2, cx[j] - w[j] / 2);
    const oy = Math.min(cy[i] + h[i] / 2, cy[j] + h[j] / 2) - Math.max(cy[i] - h[i] / 2, cy[j] - h[j] / 2);
    if (ox > 0.5 && oy > 0.5) count++;
  }
  return count;
}

function graph(edges: [number, number][]) {
  return cytoscape({
    headless: true,
    styleEnabled: true,
    style: [{ selector: "node", style: { width: "data(w)", height: "data(h)", shape: "rectangle", "border-width": 0 } }],
    elements: [
      ...width.map((w, i) => ({ data: { id: `n${i}`, w, h: height[i] } })),
      ...edges.map(([s, t], k) => ({ data: { id: `e${k}`, source: `n${s}`, target: `n${t}` } })),
    ],
  });
}

// Runs a layout and resolves with its error, or null once layoutstop fired
function run(cy: ReturnType<typeof cytoscape>, options: Record<string, unknown>): Promise<unknown> {
  return new Promise((resolve) => {
    const layout = cy.layout({ name: "kosmeo", fit: false, ...options, error: resolve, stop: () => resolve(null) } as any);
    layout.run();
  });
}

// One preset per family; the layered family on the tree, where its circles of half the diagonal keep clear
for (const [preset, edges] of [["classic", pairs], ["kosmeo", pairs], ["tree", tree]] as const) {
  const cy = graph(edges as [number, number][]);
  const error = await run(cy, { preset });
  check(`cytoscape ${preset} runs`, error === null, String(error));
  const p = width.map((_, i) => cy.$id(`n${i}`).position());
  check(`cytoscape ${preset} sets finite positions`, p.every(({ x, y }) => Number.isFinite(x) && Number.isFinite(y)));
  const count = overlaps(p.map((q) => q.x), p.map((q) => q.y), width, height);
  check(`cytoscape ${preset} keeps the rectangles apart`, count === 0, `${count} overlapping pairs`);
  cy.destroy();
}

// Refusals reach `error`: the engine's own, an unknown option, and 3D
const refusal = async (name: string, options: Record<string, unknown>, ok: (e: any) => boolean) => {
  const cy = graph(pairs);
  const e = await run(cy, options);
  cy.destroy();
  check(name, e !== null && ok(e), String(e));
};
await refusal("cytoscape passes on an unknown preset", { preset: "nope" }, (e) => e.code === "UnknownPreset");
await refusal("cytoscape passes on an engine refusal", { preset: "tree", budget: 5 }, (e) => e.name === "KosmeoError");
await refusal("cytoscape passes on an unknown option", { nope: 1 }, (e) => e instanceof TypeError);
await refusal("cytoscape refuses 3D", { preset: "ball" }, (e) => e.code === "Unsupported");
await refusal("cytoscape passes on a throw while placing", { preset: "classic", transform: () => { throw new Error("placing"); } }, (e) => e.message === "placing");

// React Flow: top-left positions, measured sizes, and the default radius for a node not measured yet
const nodes: Node[] = width.map((w, i) => ({
  id: `n${i}`,
  position: { x: 0, y: 0 },
  data: {},
  ...(i % 10 === 9 ? {} : { measured: { width: w, height: height[i] } }),
}));
const edges: Edge[] = pairs.map(([s, t], k) => ({ id: `e${k}`, source: `n${s}`, target: `n${t}` }));
const w = nodes.map((node) => node.measured?.width ?? 14);
const h = nodes.map((node) => node.measured?.height ?? 14);
for (const preset of ["classic", "kosmeo"]) {
  const placed = await layoutReactFlow(nodes, edges, { preset });
  check(`reactflow ${preset} keeps the nodes`, placed.length === n && placed.every((node, i) => node.id === nodes[i].id && node.data === nodes[i].data));
  const count = overlaps(placed.map((q, i) => q.position.x + w[i] / 2), placed.map((q, i) => q.position.y + h[i] / 2), w, h);
  check(`reactflow ${preset} keeps the rectangles apart`, count === 0, `${count} overlapping pairs`);
}

// A caller's own sizes go to the engine as given: the same run as giving half the diagonals as `size`
const halves = Float32Array.from(w.map((wi, i) => Math.hypot(wi, h[i]) / 2));
const theirs = await layoutReactFlow(nodes, edges, { preset: "classic", tuning: { captionGap: 9 } });
const given = await layoutReactFlow(nodes, edges, { preset: "classic", size: halves });
check("reactflow hands a caller's captionGap through", theirs.every((q, i) => q.position.x === given[i].position.x && q.position.y === given[i].position.y));

// `engine` takes an entry module
const force = await import("../crates/bindings/wasm/pkg/force/index.js");
const viaForce = await layoutReactFlow(nodes, edges, { preset: "classic", engine: force });
check("reactflow runs a given entry module", viaForce.every((q) => Number.isFinite(q.position.x)));

const rejects = async (name: string, fn: () => Promise<unknown>, ok: (e: any) => boolean) => {
  try { await fn(); failures.push(`${name}: resolved`); } catch (e) { check(name, ok(e), String(e)); }
};
await rejects("reactflow passes on an unknown preset", () => layoutReactFlow(nodes, edges, { preset: "nope" }), (e) => e.code === "UnknownPreset");
await rejects("reactflow refuses an edge to a missing node", () => layoutReactFlow(nodes, [{ id: "x", source: "n0", target: "zz" }]), (e) => e instanceof RangeError);
await rejects("reactflow refuses 3D", () => layoutReactFlow(nodes, edges, { preset: "ball" }), (e) => e.code === "Unsupported");

if (failures.length) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("kosmeo/cytoscape and kosmeo/reactflow: ok");
