// Checks the WASM package's 0.1.0 option surface: `hide` parsing (names through `types`), and the result's 2.5D
// and group fields. Run: node scripts/check-options.ts [ENTRY], ENTRY the build to check (the WASM build
// `crates/bindings/wasm/pkg/kosmeo.js` unless given).
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [entry = "crates/bindings/wasm/pkg/kosmeo.js"] = process.argv.slice(2);
const kosmeo = await import(pathToFileURL(resolve(entry)).href);
await kosmeo.default();
const { Layout, Options } = kosmeo;
const edges = new Uint32Array([0, 1, 1, 2, 2, 0, 2, 3]);
const failures: string[] = [];
const expect = (what: string, ok: boolean): void => {
  console.log(`${ok ? "ok  " : "FAIL"}  ${what}`);
  if (!ok) failures.push(what);
};
const throws = (build: () => unknown, pattern: RegExp): boolean => {
  try {
    build();
    return false;
  } catch (error) {
    return pattern.test(String(error.message ?? error));
  }
};

const plain = new Options();
plain.preset = "tree";
const run = new Layout(4, edges, plain);
while (!run.step(100)) {}
const result = run.result();
expect("layer is an Int8Array of zeros", result.layer instanceof Int8Array && result.layer.every((l) => l === 0));
expect("opacity is all 1", result.opacity.every((o) => o === 1));
expect("derived is empty", result.derived.length === 0);
expect("groupBounds is empty", result.groupBounds.length === 0);
expect("hidden is null without hide", result.hidden === null);

const typed = () => {
  const options = new Options();
  options.preset = "classic";
  options.types = ["Person", "Knows"];
  options.nodeType = new Uint32Array([0, 0, 0, 0]);
  return options;
};
// K5 crosses in every straight-line drawing, so auto always finds a type to hide: node type Person is on every node
// (never chosen), each edge is Knows or Likes
const k5 = new Uint32Array([0, 1, 0, 2, 0, 3, 0, 4, 1, 2, 1, 3, 1, 4, 2, 3, 2, 4, 3, 4]);
const hiddenOf = (hide: unknown) => {
  const options = typed();
  options.types = ["Person", "Knows", "Likes"];
  options.nodeType = new Uint32Array([0, 0, 0, 0, 0]);
  options.edgeType = new Uint32Array([1, 2, 1, 2, 1, 2, 1, 2, 1, 2]);
  options.hide = hide;
  const run = new Layout(5, k5, options);
  while (!run.step(100)) {}
  return run.result();
};
const shaped = (h: any): boolean =>
  h !== null &&
  ["node", "edge"].includes(h.kind) &&
  typeof h.type === "string" &&
  typeof h.score === "number" &&
  typeof h.hiddenNodes === "number" &&
  Array.isArray(h.candidates);
{
  const result = hiddenOf("auto");
  const h = result.hidden;
  expect('hide "auto" returns { kind, type, score, hiddenNodes, candidates }', shaped(h));
  expect(
    'hide "auto" scores every candidate with the same shape',
    shaped(h) && h.candidates.length > 0 && h.candidates.every((c) => shaped({ ...c, candidates: [] })),
  );
  expect("hide \"auto\" hides an edge type: every node stays on layer 0", result.layer.every((l) => l === 0));
}
{
  const result = hiddenOf({ edge: "Knows" });
  const h = result.hidden;
  expect(
    "hide { edge } by name hides that edge type",
    shaped(h) && h.kind === "edge" && h.type === "Knows" && h.hiddenNodes === 0 && h.candidates.length === 0,
  );
}
expect(
  "an unknown type name is refused",
  throws(() => {
    const options = typed();
    options.hide = { node: "Place" };
    new Layout(4, edges, options);
  }, /no type named/),
);
expect(
  "dimensions other than 2 or 3 are refused",
  throws(() => {
    const options = new Options();
    options.dimensions = 4;
    new Layout(4, edges, options);
  }, /dimensions/),
);

expect('the tree preset is drawn as "tree", with no reason', result.drawnAs === "tree" && result.drawnReason === "");
{
  // An energy preset from 1,000 nodes is drawn as classic, and says so
  const n = 1000;
  const ring = new Uint32Array(2 * n).map((_, i) => (i % 2 === 0 ? i / 2 : ((i - 1) / 2 + 1) % n));
  const options = new Options();
  options.preset = "spectral";
  const big = new Layout(n, ring, options);
  while (!big.step(1000)) {}
  const routed = big.result();
  expect('spectral at 1,000 nodes is drawn as "classic", with a reason', routed.drawnAs === "classic" && routed.drawnReason.length > 0);
}
{
  const auto = hiddenOf("auto");
  expect("hideCandidates lists every scored type", Array.isArray(auto.hideCandidates) && auto.hideCandidates.length > 0);
  expect("hiddenTypes lists the hidden type", Array.isArray(auto.hiddenTypes) && auto.hiddenTypes.length === 1);
  expect("without hide, hideCandidates and hiddenTypes are empty", result.hideCandidates.length === 0 && result.hiddenTypes.length === 0);
}
expect(
  '"springs" is a known preset, not built yet',
  throws(() => {
    const options = new Options();
    options.preset = "springs";
    new Layout(4, edges, options);
  }, /springs/),
);

{
  // What auto chose, in one shape: { engine, leafStacking, hide, circle }
  const c = result.chosen;
  expect("chosen names the engine and the tree's leaf blocks", c.engine === "layered" && c.leafStacking !== null && c.hide === null && c.circle === null);
  const small = new Options();
  small.preset = "spectral";
  small.exactBelow = 3;
  const routed = new Layout(4, edges, small);
  while (!routed.step(1000)) {}
  const r = routed.result();
  expect("exactBelow routes a small graph to classic, and chosen says so", r.drawnAs === "classic" && r.chosen.engine === "multilevel");
  const full = new Options();
  full.preset = "spectral";
  full.exactBelow = 3;
  full.detail = "full";
  const kept = new Layout(4, edges, full);
  while (!kept.step(1000)) {}
  expect('detail "full" keeps the energy engine', kept.result().chosen.engine === "energy");
  const ring = new Options();
  ring.preset = "circle";
  ring.circleStart = "greedy";
  const circled = new Layout(4, edges, ring);
  while (!circled.step(1000)) {}
  expect("circleStart pins the start order", circled.result().chosen.circle.start === "greedy");
  expect("a circle keeps every node on the ring by default", circled.result().chosen.circle.lift === false);
  ring.circleLift = true;
  const lifted = new Layout(4, edges, ring);
  while (!lifted.step(1000)) {}
  expect("circleLift lifts and reports it", lifted.result().chosen.circle.lift === true);
  const off = new Options();
  off.preset = "tree";
  off.leafStacking = false;
  const flat = new Layout(4, edges, off);
  while (!flat.step(1000)) {}
  expect("leafStacking false reports no blocks", flat.result().chosen.leafStacking === null);
  expect("a tree reports its direction", result.chosen.tree.direction === "down");
  expect(
    "a bad tree direction is refused",
    throws(() => {
      const options = new Options();
      options.preset = "tree";
      options.treeDirection = "up";
      new Layout(4, edges, options);
    }, /unknown tree_direction "up"/),
  );
  expect(
    "a bad switch is refused",
    throws(() => {
      const options = new Options();
      options.hideRelayout = "sometimes";
      new Layout(4, edges, options);
    }, /hideRelayout|hide_relayout/),
  );
}

if (failures.length) {
  console.error(`FAIL: ${failures.length} check(s)`);
  process.exit(1);
}
console.log(`ok: ${entry} has the 0.1.0 option surface`);
