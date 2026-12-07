// Checks `kosmeo/graphology` in the built package (crates/bindings/wasm/pkg) on a duck-typed stand-in for a graphology
// graph: the layout arrays it reads (ids, edges with self-loops and parallel edges kept, sizes, weights, edge types),
// the attribute and shape errors, and positions written back, then one run of the engine on what it read. The kit's
// unit tests run it on real graphology. Run after ./scripts/build-wasm.sh: node scripts/check-graphology.ts
import { fromGraphology, assignPositions } from "../crates/bindings/wasm/pkg/graphology.js";
import init, { Options, runLayout } from "../crates/bindings/wasm/pkg/index.js";

type Attributes = Record<string, unknown>;

// The four methods kosmeo/graphology uses, with graphology's callback arguments, over plain maps
function stub(nodes: [string, Attributes][], edges: [string, string, string, Attributes][]) {
  const attributes = new Map(nodes.map(([id, a]) => [id, { ...a }]));
  return {
    get order() { return attributes.size; },
    forEachNode(fn: (id: string, a: Attributes) => void) { for (const [id, a] of attributes) fn(id, a); },
    forEachEdge(fn: (key: string, a: Attributes, source: string, target: string) => void) {
      for (const [key, source, target, a] of edges) fn(key, a, source, target);
    },
    setNodeAttribute(id: string, name: string, value: unknown) { attributes.get(id)![name] = value; },
    attributes,
  };
}

const failures: string[] = [];
const same = (name: string, got: unknown, want: unknown) => {
  const text = (v: unknown) => JSON.stringify(ArrayBuffer.isView(v) ? Array.from(v as ArrayLike<number>) : v);
  if (text(got) !== text(want)) failures.push(`${name}: got ${text(got)}, want ${text(want)}`);
};
const throws = (name: string, fn: () => unknown, check: (e: any) => boolean) => {
  try { fn(); failures.push(`${name}: did not throw`); } catch (e) { if (!check(e)) failures.push(`${name}: threw ${e}`); }
};

const graph = () => stub(
  [["a", { size: 2 }], ["b", { size: 3 }], ["c", { size: 4 }]],
  [["e0", "a", "b", { weight: 1, type: "knows" }], ["e1", "b", "c", { weight: 2, type: "likes" }],
   ["e2", "c", "c", { weight: 3, type: "knows" }], ["e3", "a", "b", { weight: 4, type: "knows" }]],
);

const plain = fromGraphology(graph());
same("ids", plain.ids, ["a", "b", "c"]);
same("nodeCount", plain.nodeCount, 3);
same("edges keep self-loops and parallel edges", plain.edges, [0, 1, 1, 2, 2, 2, 0, 1]);
if (!(plain.edges instanceof Uint32Array)) failures.push("edges is not a Uint32Array");
same("no attribute named, no arrays", [plain.size, plain.edgeWeights, plain.edgeType, plain.types], [undefined, undefined, undefined, undefined]);

const full = fromGraphology(graph(), { size: "size", weight: "weight", edgeType: "type" });
same("size", full.size, [2, 3, 4]);
same("edgeWeights", full.edgeWeights, [1, 2, 3, 4]);
same("edgeType in order of first appearance", full.edgeType, [0, 1, 0, 0]);
same("types", full.types, ["knows", "likes"]);
if (!(full.size instanceof Float32Array) || !(full.edgeWeights instanceof Float32Array) || !(full.edgeType instanceof Uint32Array)) {
  failures.push("size, edgeWeights or edgeType has the wrong array type");
}

const refused = (option: string, named: string) => (e: any) =>
  e?.name === "KosmeoError" && e.code === "InvalidOption" && e.detail?.option === option && String(e.message).includes(named);
const missing = stub([["a", { size: 1 }], ["lonely", {}]], []);
throws("a node without the size attribute", () => fromGraphology(missing, { size: "size" }), refused("size", "lonely"));
const nan = stub([["a", {}], ["b", {}]], [["heavy", "a", "b", { weight: Number.NaN }]]);
throws("a non-finite weight", () => fromGraphology(nan, { weight: "weight" }), refused("weight", "heavy"));
const untyped = stub([["a", {}], ["b", {}]], [["plain", "a", "b", {}]]);
throws("an edge without the edgeType attribute", () => fromGraphology(untyped, { edgeType: "type" }), refused("edgeType", "plain"));
throws("not a graph", () => fromGraphology({ order: 1 } as never), (e) => e instanceof TypeError && /forEachNode/.test(e.message) && /forEachEdge/.test(e.message));

const target = graph();
assignPositions(target, plain.ids, new Float32Array([1, 2, 3, 4, 5, 6]));
same("2D positions written as x and y", ["a", "b", "c"].map((id) => [target.attributes.get(id)!.x, target.attributes.get(id)!.y]), [[1, 2], [3, 4], [5, 6]]);
assignPositions(target, plain.ids, new Float32Array([1, 2, 3, 4, 5, 6, 7, 8, 9]), { dimensions: 3 });
same("3D positions written as x, y and z", [target.attributes.get("c")!.x, target.attributes.get("c")!.y, target.attributes.get("c")!.z], [7, 8, 9]);
throws("positions of another length", () => assignPositions(target, plain.ids, new Float32Array(5)), (e) => e instanceof RangeError);
throws("dimensions other than 2 or 3", () => assignPositions(target, plain.ids, new Float32Array(12), { dimensions: 4 as never }), (e) => e instanceof RangeError && /dimensions/.test(e.message));
throws("a target without setNodeAttribute", () => assignPositions({} as never, plain.ids, new Float32Array(6)), (e) => e instanceof TypeError && /setNodeAttribute/.test(e.message));

// What it reads is what the engine takes: the arrays go into Options under their own names
await init();
const options = new Options();
options.preset = "classic";
options.seed = 7;
options.size = full.size;
options.edgeWeights = full.edgeWeights;
options.edgeType = full.edgeType;
options.types = full.types;
const run = await runLayout(full.nodeCount, full.edges, options, { frames: false });
const laid = graph();
assignPositions(laid, full.ids, run.positions);
if (![...laid.attributes.values()].every((a) => Number.isFinite(a.x) && Number.isFinite(a.y))) failures.push("the engine's positions are not all finite");

if (failures.length) {
  for (const failure of failures) console.error(`FAIL ${failure}`);
  process.exit(1);
}
console.log("ok: kosmeo/graphology reads ids, edges, sizes, weights and edge types, refuses what is missing, and writes positions back");
