// Checks the WASM package's option surface: `hide` parsing (names through `types`), the result's 2.5D and group
// fields, the KosmeoError every throw is, progress(), and a sweep of accepted option sets on every preset that must
// never throw after create. Run: node scripts/check-options.ts [ENTRY], ENTRY the build to check (the WASM entry
// `crates/bindings/wasm/pkg/wasm.js` unless given; `index.js`, `js/index.js` and `asset/index.js` are the others).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [entry = "crates/bindings/wasm/pkg/wasm.js"] = process.argv.slice(2);
const kosmeo = await import(pathToFileURL(resolve(entry)).href);
// kosmeo/asset fetches the .wasm beside it, which Node's fetch can't do from a file: URL: hand it the bytes
const wasmFile = join(dirname(resolve(entry)), "kosmeo_bg.wasm");
await kosmeo.default(existsSync(wasmFile) ? { module_or_path: readFileSync(wasmFile) } : undefined);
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
{
  const same = (a: any, b: any) => a.positions.join() === b.positions.join();
  const types = (r: any) => r.hiddenTypes.map((h: any) => `${h.kind} ${h.type}`).join();
  // Nodes 0 to 2 are Person, 3 Place and 4 City
  const places = (hide: unknown) => {
    const options = typed();
    options.types = ["Person", "Knows", "Likes", "Place", "City"];
    options.nodeType = new Uint32Array([0, 0, 0, 3, 4]);
    options.edgeType = new Uint32Array([1, 2, 1, 2, 1, 2, 1, 2, 1, 2]);
    options.hide = hide;
    const run = new Layout(5, k5, options);
    while (!run.step(100)) {}
    return run.result();
  };
  const both = places({ node: ["Place", "City"], edge: "Likes" });
  expect(
    "hide takes lists: every type is hidden and listed, the node types first",
    types(both) === "node Place,node City,edge Likes" && both.layer.join() === "0,0,0,-1,-1",
  );
  expect("several types: hidden is the first, chosen.hide the reason", both.hidden.type === "Place" && typeof both.chosen.hide.reason === "string");
  const one = places({ node: "Place" });
  expect("a list of one name is that name", same(places({ node: ["Place"] }), one) && types(one) === "node Place");
  expect("a name twice is hidden once", types(places({ node: ["Place", "Place"] })) === "node Place");
  expect("empty lists hide nothing", places({ node: [], edge: [] }).hidden === null);
  for (const [hide, pattern] of [
    [{ node: ["Place", "Town"] }, /hide\.node: no type named "Town"/],
    [{ node: ["Place", "Knows"] }, /no node has type "Knows"/],
    [{ edge: ["Knows", "City"] }, /no edge has type "City"/],
    [{ node: ["Place", 4] }, /hide\.node is a type name or a list of them/],
    [{ node: 4 }, /hide\.node is a type name or a list of them/],
  ] as const) {
    expect(`hide ${JSON.stringify(hide)} is refused`, throws(() => places(hide), pattern));
  }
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
  "a type no node carries is refused, as a typo would hide nothing",
  throws(() => {
    const options = typed();
    options.hide = { node: "Knows" };
    new Layout(4, edges, options);
  }, /no node has type "Knows"/),
);
expect(
  "a node type past the names in types is refused",
  throws(() => {
    const options = typed();
    options.nodeType = new Uint32Array([0, 0, 0, 2]);
    new Layout(4, edges, options);
  }, /`nodeType` is 2; it must be an index into types/),
);
{
  const options = new Options();
  options.preset = "ball";
  options.dimensions = 2;
  let refused: any = null;
  try {
    new Layout(4, edges, options);
  } catch (error) {
    refused = error;
  }
  expect(
    "a 3D name with dimensions 2 is Unsupported, naming both",
    refused?.code === "Unsupported" && refused.detail.option === "dimensions" && refused.detail.layout === "ball",
  );
  options.tuning = { dragHops: 2, nope: 1 };
  options.dimensions = 3;
  refused = null;
  try {
    new Layout(4, edges, options);
  } catch (error) {
    refused = error;
  }
  expect("an unknown tuning key is named", refused?.code === "OptionOutOfRange" && refused.detail.key === "nope" && /"nope"/.test(refused.message));
}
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
  // springs from 1,000 nodes is drawn as classic, and says so
  const n = 1000;
  const ring = new Uint32Array(2 * n).map((_, i) => (i % 2 === 0 ? i / 2 : ((i - 1) / 2 + 1) % n));
  const options = new Options();
  options.preset = "springs";
  const big = new Layout(n, ring, options);
  while (!big.step(1000)) {}
  const routed = big.result();
  expect('springs at 1,000 nodes is drawn as "classic", with a reason', routed.drawnAs === "classic" && routed.drawnReason.length > 0);
}
{
  const auto = hiddenOf("auto");
  expect("hideCandidates lists every scored type", Array.isArray(auto.hideCandidates) && auto.hideCandidates.length > 0);
  expect("hiddenTypes lists the hidden type", Array.isArray(auto.hiddenTypes) && auto.hiddenTypes.length === 1);
  expect("without hide, hideCandidates and hiddenTypes are empty", result.hideCandidates.length === 0 && result.hiddenTypes.length === 0);
}
{
  const options = new Options();
  options.preset = "springs";
  const run = new Layout(4, edges, options);
  while (!run.step(1000)) {}
  const springs = run.result();
  expect(
    "springs lays out on the energy engine",
    springs.positions.length === 8 && springs.drawnAs === "springs" && springs.chosen.engine === "energy",
  );
}

{
  // What auto chose, in one shape: { engine, leafStacking, hide, circle }
  const c = result.chosen;
  expect("chosen names the engine and the tree's leaf blocks", c.engine === "layered" && c.leafStacking !== null && c.hide === null && c.circle === null);
  const small = new Options();
  small.preset = "kosmeo";
  small.exactBelow = 3;
  const coarse = new Layout(4, edges, small);
  while (!coarse.step(1000)) {}
  const c4 = coarse.result();
  expect(
    'kosmeo past exactBelow takes the coarse path under detail "auto": drawn as kosmeo on the force engine',
    c4.drawnAs === "kosmeo" && c4.chosen.engine === "force" && c4.drawnReason.includes("coarse graph"),
  );
  small.detail = "full";
  const own = new Layout(4, edges, small);
  while (!own.step(1000)) {}
  const stayed = own.result();
  expect(
    'kosmeo stays on the energy engine past exactBelow under detail "full", and chosen.start reports the auto start',
    stayed.drawnAs === "kosmeo" && stayed.chosen.engine === "energy" && JSON.stringify(stayed.chosen.start) === '{"name":"planar","area":"one","reason":"size"}',
  );
  small.detail = "fast";
  const routed = new Layout(4, edges, small);
  while (!routed.step(1000)) {}
  const r = routed.result();
  expect('detail "fast" routes from exactBelow to classic, and chosen says so', r.drawnAs === "classic" && r.chosen.engine === "force" && r.chosen.start === null);
  // The goals the caller set, by what the drawing layout does with them: compactness is the energy's, not classic's
  const goals = (preset: string, exactBelow?: number) => {
    const o = new Options();
    o.preset = preset;
    o.compactness = 0.6;
    if (exactBelow) {
      o.exactBelow = exactBelow;
      o.detail = "fast";
    }
    const run = new Layout(4, edges, o);
    while (!run.step(1000)) {}
    return JSON.stringify(run.result().chosen.goals);
  };
  expect("chosen.goals: compactness honoured below exactBelow", goals("kosmeo") === '{"honoured":["compactness"],"fixed":[],"ignored":[]}');
  expect("chosen.goals: compactness honoured once routed to classic (its room cap)", goals("kosmeo", 3) === '{"honoured":["compactness"],"fixed":[],"ignored":[]}');
  {
    const o = new Options();
    o.preset = "kosmeo";
    o.dials = { cross: 0.8, stress: 0 };
    const run = new Layout(4, edges, o);
    while (!run.step(1000)) {}
    expect("dials reach the energy engine and chosen.goals lists them", JSON.stringify(run.result().chosen.goals) === '{"honoured":["stress","cross"],"fixed":[],"ignored":[]}');
    const bad = (dials: unknown) => () => {
      const b = new Options();
      b.dials = dials;
      return new Layout(4, edges, b);
    };
    expect("an unknown dial name is UnknownTerm", throws(bad({ crossings: 0.5 }), /crossings/));
    expect("a dial off 0 to 1 is refused", throws(bad({ cross: 2 }), /cross/));
expect("a dial just past 1 is refused, not rounded into range", throws(bad({ cross: 1.00000001 }), /cross/));
    expect("a dial that isn't a number is InvalidOption", throws(bad({ cross: "high" }), /dials/));
  }
  {
    const o = new Options();
    let renamed;
    try {
      o.weights = new Float32Array(4).fill(1);
    } catch (error) {
      renamed = error;
    }
    expect("the removed weights is InvalidOption, renamed to edgeWeights", renamed?.code === "InvalidOption" && renamed.detail.renamed === "edgeWeights");
    expect("an unknown option key throws instead of being dropped", throws(() => (o.edgeWieghts = new Float32Array(4)), /edgeWieghts|extensible/));
  }
  {
    const drawn = (engine: string, preset?: string) => {
      const o = new Options();
      o.engine = engine;
      if (preset) o.preset = preset;
      const run = new Layout(4, edges, o);
      while (!run.step(1000)) {}
      const out = run.result();
      return `${out.drawnAs} ${out.chosen.engine} ${run.engine}`;
    };
    expect("engine picks its neutral preset and chosen names it", drawn("energy") === "kosmeo energy energy" && drawn("force") === "classic force force" && drawn("layered") === "layered layered layered");
    expect("engine with a preset it draws keeps the preset", drawn("layered", "circle") === "circle layered layered");
    let mismatch;
    try {
      drawn("force", "kosmeo");
    } catch (error) {
      mismatch = error;
    }
    expect("engine with another engine's preset is InvalidOption", mismatch?.code === "InvalidOption");
    expect("an unknown engine is UnknownName", throws(() => drawn("multilevel"), /multilevel/));
  }
  {
    const layered = (graph: Uint32Array, layering?: string) => {
      const o = new Options();
      o.preset = "layered";
      if (layering) o.layering = layering;
      const run = new Layout(4, graph, o);
      while (!run.step(1000)) {}
      return run.result().chosen.layering;
    };
    // A 4-cycle closes one cycle in four edges; a path is a DAG
    const ring = Uint32Array.from([0, 1, 1, 2, 2, 3, 3, 0]);
    const path = Uint32Array.from([0, 1, 1, 2, 2, 3]);
    expect("layering auto takes breadth where cycles carry no direction, the longest path on a DAG", layered(ring) === "breadth" && layered(path) === "longest-path");
    expect("layering can be pinned", layered(ring, "longest-path") === "longest-path" && layered(path, "breadth") === "breadth");
    expect("an unknown layering is UnknownName", throws(() => layered(path, "bfs"), /bfs/));
  }
  const dials = kosmeo.presetDials("kosmeo");
  const cross = dials.find((d: { goal: string }) => d.goal === "cross");
  expect("presetDials lists every term then compactness, with the preset's own values", dials.length === 18 && dials[17].goal === "compactness" && cross.status === "honoured" && cross.value > 0);
  const cone = kosmeo.presetDials("cone");
  expect("presetDials takes a 3D name, without weights off the energy presets but with the compactness the default equals", cone.slice(0, -1).every((d: { value: unknown }) => d.value === null) && typeof cone.at(-1).value === "number" && cone[1].goal === "node" && cone[1].status === "fixed");
  expect("presetDials takes an energy preset in 3D, without the crossing terms", kosmeo.presetDials("stress", 3).find((d: { goal: string }) => d.goal === "cross").status === "ignored");
  expect("presetDials refuses an unknown name", throws(() => kosmeo.presetDials("nope"), /nope/));
  expect("layoutName maps between the 2D and 3D names", kosmeo.layoutName("tree", 3) === "cone" && kosmeo.layoutName("cone", 2) === "tree" && kosmeo.layoutName("cone", 3) === "cone" && kosmeo.layoutName("kosmeo", 3) === "kosmeo");
  expect("layoutName refuses an unknown name and other dimensions", throws(() => kosmeo.layoutName("nope", 2), /nope/) && throws(() => kosmeo.layoutName("tree", 4), /dimensions/));
  const names = kosmeo.presetNames();
  expect("presetNames lists every preset with its 3D name or null", names.length === 12 && names.find((p: { name: string }) => p.name === "circle").name3d === "ball" && names.find((p: { name: string }) => p.name === "kosmeo").name3d === null);
  const full = new Options();
  full.preset = "kosmeo";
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
  // Nodes larger than the edge length overlap across the rows; with clearOverlaps the rows part
  const overlapping = (clear?: boolean): boolean => {
    const options = new Options();
    options.preset = "tree";
    options.size = new Float32Array(4).fill(50);
    options.clearOverlaps = clear;
    const run = new Layout(4, edges, options);
    while (!run.step(1000)) {}
    return run.result().missed.some((goal) => goal.startsWith("NodeOverlap"));
  };
  expect("clearOverlaps clears what is reported without it", overlapping() && overlapping(false) && !overlapping(true));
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
      options.leafStacking = "sometimes";
      new Layout(4, edges, options);
    }, /leafStacking|leaf_stacking/),
  );
}

{
  // focus and grouped: annealed on the energy engine below 1,000 nodes whatever exactBelow says, built from there
  const draw = (preset: string, more: (o: any) => void = () => {}) => {
    const options = new Options();
    options.preset = preset;
    more(options);
    const run = new Layout(4, edges, options);
    while (!run.step(1000)) {}
    return run.result();
  };
  const focus = draw("focus", (o) => (o.exactBelow = 3));
  expect(
    "focus reports its focus node and rings, and stays on the energy engine",
    focus.drawnAs === "focus" &&
      focus.chosen.engine === "energy" &&
      focus.chosen.focus?.node === 2 &&
      focus.chosen.focus?.rings === 1 &&
      focus.chosen.grouped === null,
  );
  const grouped = draw("grouped", (o) => (o.group = new Uint32Array([19, 19, 3, 3])));
  expect(
    "grouped reports its group source and count, and a box per group",
    grouped.chosen.grouped?.source === "group" &&
      grouped.chosen.grouped?.groups === 2 &&
      grouped.chosen.focus === null &&
      grouped.groupBounds.length === 8,
  );
  const typedGroups = draw("grouped", (o) => (o.nodeType = new Uint32Array([0, 1, 0, 1])));
  expect("grouped by nodeType says so", typedGroups.chosen.grouped?.source === "nodeType");
  const n = 1000;
  const ring = new Uint32Array(2 * n).map((_, i) => (i % 2 === 0 ? i / 2 : ((i - 1) / 2 + 1) % n));
  for (const preset of ["focus", "grouped"]) {
    const options = new Options();
    options.preset = preset;
    const run = new Layout(n, ring, options);
    while (!run.step(1000)) {}
    const result = run.result();
    expect(
      `${preset} from 1,000 nodes is built, not drawn as classic, and says so`,
      result.drawnAs === preset && result.drawnReason.includes("from 1,000 nodes") && result.chosen.engine === run.engine,
    );
  }
}

{
  // Every throw is a KosmeoError: the message as before, a code and the error's values
  const caught = (build: () => unknown): any => {
    try {
      build();
      return null;
    } catch (error) {
      return error;
    }
  };
  const make = (preset: string, more: (o: any) => void = () => {}, n = 4, e = edges) => () => {
    const options = new Options();
    options.preset = preset;
    more(options);
    return new Layout(n, e, options);
  };
  const kosmeoError = (e: any, code: string): boolean =>
    e instanceof Error && e.name === "KosmeoError" && e.code === code && typeof e.detail === "object";
  const unknown = caught(make("tree", (o) => (o.treeDirection = "up")));
  expect(
    "an unknown name throws a KosmeoError with its code, message and values",
    kosmeoError(unknown, "UnknownName") &&
      /unknown tree_direction "up"/.test(unknown.message) &&
      unknown.detail.option === "tree_direction" &&
      unknown.detail.name === "up",
  );
  const n = 1000;
  const ring = new Uint32Array(2 * n).map((_, i) => (i % 2 === 0 ? i / 2 : ((i - 1) / 2 + 1) % n));
  const large = caught(make("springs", (o) => (o.detail = "full"), n, ring));
  expect(
    "TooLarge carries { layout, limit, nodeCount }",
    kosmeoError(large, "TooLarge") && JSON.stringify(large.detail) === '{"layout":"springs","limit":999,"nodeCount":1000}',
  );
  const crowds = [2, 3].flatMap((dimensions) =>
    ["classic", "kosmeo", "stress", "multilevel", "springs", "focus", "layered", "tree", "radial", "balloon", "grouped", "circle"].map(
      (preset) => [`${preset} in ${dimensions}D`, caught(make(preset, (o) => (o.dimensions = dimensions), 2 ** 32 - 1))] as const,
    ),
  );
  const crashed = crowds.filter(([, e]) => !kosmeoError(e, "TooLarge")).map(([what, e]) => `${what}: ${e}`);
  expect(`4,294,967,295 nodes are TooLarge on every preset ${crashed.join("; ")}`, crashed.length === 0);
  const crowd = caught(make("tree", () => {}, 3_000_001));
  expect("a tree takes 3,000,000 nodes", kosmeoError(crowd, "TooLarge") && crowd.detail.limit === 3_000_000);
  const wrong = caught(make("tree", (o) => (o.leafStacking = 3)));
  expect('a value of the wrong type is "InvalidOption" with its option', kosmeoError(wrong, "InvalidOption") && wrong.detail.option === "leafStacking");
  const bloom = caught(make("bloom"));
  // the whole list, every name in order: the core test holds it to Preset::ALL, and an entry lists every preset, drawn there or not
  const names = "classic, kosmeo, stress, multilevel, springs, focus, layered, tree, radial, balloon, grouped, circle, and in 3D orbit, stack, cone, onion, bubble, islands, ball";
  expect("an unknown preset says its name and lists every name", bloom.detail?.name === "bloom" && bloom.message.endsWith(`unknown preset "bloom"; the names are ${names}`));
  const tight = caught(make("tight"));
  expect("the removed tight names its replacement", kosmeoError(tight, "UnknownPreset") && /use kosmeo with compactness 1/.test(tight.message));
  for (const name of ["spectral", "compact", "smooth"]) {
    const gone = caught(make(name));
    expect(`the removed ${name} points to its recipe`, kosmeoError(gone, "UnknownPreset") && gone.message.includes(`recipes/${name}.json`));
  }
  const planar = new Options();
  planar.start = "planar";
  const started = new Layout(4, edges, planar);
  while (!started.step(1000)) {}
  expect('start takes "planar"', started.result().positions.length === 8);
  const start = caught(make("kosmeo", (o) => (o.start = "nope")));
  expect("an unknown start is refused by name", kosmeoError(start, "UnknownName") && start.detail.option === "start");
  const main = caught(make("focus", (o) => (o.mainNode = 19)));
  expect("mainNode past the last node is refused", kosmeoError(main, "OptionOutOfRange") && main.detail.option === "main_node");
  const weight = caught(make("focus", (o) => (o.ringWeight = -3)));
  expect("a negative ringWeight is refused", kosmeoError(weight, "OptionOutOfRange") && weight.detail.option === "ring_weight");
  // A NaN size panicked the engine at its first step before 0.4.1: refused at create now, as is an infinite or negative one
  for (const bad of [Number.NaN, Infinity, -1]) {
    const sized = caught(make("kosmeo", (o) => (o.size = [bad, 1, 1, 1])));
    expect(`a size of ${bad} is refused at create`, kosmeoError(sized, "OptionOutOfRange") && sized.detail.option === "size");
    const captioned = caught(make("stress", (o) => (o.captions = [0, 0, 4, bad, 0, 0, 0, 0])));
    expect(`a caption height of ${bad} is refused at create`, kosmeoError(captioned, "OptionOutOfRange") && captioned.detail.option === "caption");
  }
  // One wrong type per field kind: the entry refuses it at the setter instead of letting the glue coerce it
  for (const [option, value, expected] of [
    ["edgeLength", "3", "number"],
    ["seed", "3", "integer 0..4294967295"],
    ["size", "x", "Float32Array | number[]"],
    ["nodeType", [0, "a"], "Uint32Array | number[]"],
    ["treeDirection", 2, "string"],
    ["measures", "no", "boolean"],
    ["types", [1, 2], "string[]"],
    ["seed", -1, "integer 0..4294967295"],
    ["seed", 1.5, "integer 0..4294967295"],
    ["mainNode", 2 ** 32, "integer 0..4294967295"],
  ] as const) {
    const refused = caught(make("tree", (o) => (o[option] = value)));
    expect(
      `${option} = ${JSON.stringify(value)} is InvalidOption expecting ${expected}`,
      kosmeoError(refused, "InvalidOption") && refused.detail.option === option && refused.detail.expected === expected,
    );
  }
  // Only runLayout reaches the GPU
  const gpu = caught(make("classic", (o) => (o.device = "gpu")));
  expect('device "gpu" on a Layout is Unsupported', kosmeoError(gpu, "Unsupported") && gpu.detail.option === "device" && gpu.detail.layout === "classic");
  const tpu = caught(make("classic", (o) => (o.device = "tpu")));
  expect("an unknown device is refused by name", kosmeoError(tpu, "UnknownName") && tpu.detail.option === "device" && tpu.detail.name === "tpu");
  for (const [device, reason] of [[undefined, "unsupported"], ["auto", "unsupported"], ["cpu", "asked"]] as const) {
    const run = make("classic", (o) => (o.device = device))() as any;
    while (!run.step(1000)) {}
    const { chosen } = run.result();
    expect(`device ${device} on a Layout reports the CPU, ${reason}`, chosen.device === "cpu" && chosen.deviceReason === reason);
  }
  const nan = caught(make("tree", (o) => (o.edgeLength = Number.NaN)));
  expect("a NaN float is refused as out of range", kosmeoError(nan, "OptionOutOfRange") && nan.detail.option === "edge_length");
  expect("null and undefined still clear a field", caught(make("tree", (o) => ((o.seed = null), (o.size = undefined)))) === null);
  expect("an array from plain numbers still fits a typed field", caught(make("tree", (o) => (o.size = [1, 2, 3, 4]))) === null);
  if (typeof kosmeo.isKosmeoError === "function") {
    expect("isKosmeoError tells kosmeo's errors from others", kosmeo.isKosmeoError(unknown) && !kosmeo.isKosmeoError(new Error("x")));
    const bare = Object.assign(new Error("x"), { name: "KosmeoError", code: "InvalidOption" });
    expect("isKosmeoError needs a detail object", !kosmeo.isKosmeoError(bare) && !kosmeo.isKosmeoError({ ...bare, detail: null }));
  }
}

{
  // The work budget: "auto" or a positive whole number of units, reported in chosen.budget
  const caught = (build: () => unknown): any => {
    try {
      build();
      return null;
    } catch (error) {
      return error;
    }
  };
  const n = 400;
  const graph = new Uint32Array(4 * n).map((_, i) => {
    const v = Math.floor(i / 4);
    return [v, (v + 1) % n, v, (v * 7 + 3) % n][i % 4];
  });
  const draw = (preset: string, budget: unknown) => {
    const options = new Options();
    options.preset = preset;
    options.measures = false;
    options.budget = budget;
    const run = new Layout(n, graph, options);
    let last = 0;
    let rising = true;
    while (!run.step(500)) {
      const now = run.progress().fraction;
      rising &&= now >= last;
      last = now;
    }
    return { chosen: run.result().chosen, rising };
  };
  const auto = draw("classic", "auto").chosen.budget;
  expect(
    'budget "auto" reports { units, planned, auto: true, cut: false }',
    auto !== null && Object.keys(auto).join() === "units,planned,auto,cut" && auto.auto === true && auto.cut === false && auto.units > 0,
  );
  const cut = draw("classic", 50000);
  expect(
    "a numeric budget that cuts reports cut true, fewer units and a rising fraction",
    cut.chosen.budget.cut === true && cut.chosen.budget.auto === false && cut.chosen.budget.units < auto.units && cut.rising,
  );
  expect("unset is auto", draw("classic", undefined).chosen.budget.auto === true);
  expect("a tree reports no budget", draw("tree", "auto").chosen.budget === null);
  const make = (preset: string, budget: unknown) => () => {
    const options = new Options();
    options.preset = preset;
    options.budget = budget;
    return new Layout(4, edges, options);
  };
  for (const value of [0, -1, 1.5, Number.NaN, Number.POSITIVE_INFINITY]) {
    const refused = caught(make("classic", value));
    expect(`budget ${value} is OptionOutOfRange`, refused?.code === "OptionOutOfRange" && refused.detail.option === "budget");
  }
  for (const value of ["soon", true, { units: 3 }]) {
    const refused = caught(make("classic", value));
    expect(`budget ${JSON.stringify(value)} is InvalidOption`, refused?.code === "InvalidOption" && refused.detail.option === "budget");
  }
  const tree = caught(make("tree", 100));
  expect("a numeric budget on tree is Unsupported", tree?.code === "Unsupported" && tree.detail.option === "budget" && tree.detail.layout === "tree");
}

{
  // A path of three by classic is near straight and evenly long; the angles are measured in 2D only
  const path = new Uint32Array([0, 1, 1, 2]);
  for (const dimensions of [2, 3]) {
    const layout = new Layout(3, path, Object.assign(new Options(), { preset: "classic", dimensions }));
    while (!layout.step(1000)) {}
    const { angularResolution, spread } = layout.result();
    expect(`angularResolution in ${dimensions}D is ${angularResolution}`, dimensions === 2 ? angularResolution > 0.5 && angularResolution <= 1 : angularResolution === 0);
    expect(`spread in ${dimensions}D is ${spread}`, spread >= 0 && spread < 0.5);
  }
  // The crossings of a result whose budget ran out are an estimate, and it says so
  const wheel = new Uint32Array(800).map((_, i) => (i % 2 === 0 ? i / 2 : (i * 7) % 400));
  for (const [resultBudget, partial] of [[undefined, false], [1000, true]] as const) {
    const layout = new Layout(400, wheel, Object.assign(new Options(), { preset: "classic", resultBudget }));
    while (!layout.step(1000)) {}
    expect(`partial with a result budget of ${resultBudget} is ${partial}`, layout.result().partial === partial);
  }
}

{
  // kosmeo, stress and springs in 3D anneal their own energy in space
  const ring = new Uint32Array(60).map((_, i) => (i % 2 === 0 ? i / 2 : (i / 2 + 0.5) % 30));
  for (const preset of ["kosmeo", "stress", "springs"]) {
    const layout = new Layout(30, ring, Object.assign(new Options(), { preset, dimensions: 3 }));
    while (!layout.step(1000)) {}
    const result = layout.result();
    expect(`${preset} lays out in 3D without overlaps`, result.positions.length === 90 && result.clash === 0 && result.chosen.start.name === "pivot" && result.drawnAs === preset);
  }
}

{
  // place: "new" keeps every node with a previous position still; classic in 2D only, and only with previous
  const caught = (build: () => unknown): any => {
    try {
      build();
      return null;
    } catch (error) {
      return error;
    }
  };
  const ring = new Uint32Array(60).map((_, i) => (i % 2 === 0 ? i / 2 : (i / 2 + 0.5) % 30));
  const first = new Layout(30, ring, Object.assign(new Options(), { preset: "classic" }));
  while (!first.step(1000)) {}
  const kept = first.result().positions;
  const grown = new Uint32Array([...ring, ...[30, 31, 32, 33].flatMap((v) => [0, v])]);
  const previous = new Float32Array(68).fill(Number.NaN);
  previous.set(kept);
  const make = (preset: string, more: (o: any) => void = () => {}) => () => {
    const options = new Options();
    options.preset = preset;
    options.previous = previous;
    options.anchor = 0;
    options.place = "new";
    more(options);
    return new Layout(34, grown, options);
  };
  const run = make("classic")();
  while (!run.step(1000)) {}
  const result = run.result();
  const still = result.positions.slice(0, 60).every((x: number, i: number) => Object.is(x, kept[i]));
  expect('place "new" with previous keeps every placed node bit for bit', still);
  expect('chosen.place reports "new"', result.chosen.place === "new");
  expect('chosen.place reports "all" by default', first.result().chosen.place === "all");
  const without = caught(make("classic", (o) => ((o.previous = undefined), (o.anchor = undefined))));
  expect('place "new" without previous is OptionOutOfRange', without?.code === "OptionOutOfRange" && without.detail.option === "place");
  const tree = caught(make("tree"));
  expect('place "new" on tree is Unsupported', tree?.code === "Unsupported" && tree.detail.option === "place" && tree.detail.layout === "tree");
  // With hide: kept nodes, visible and hidden, stay bit for bit, and chosen.hide says why
  const hidden = make("classic", (o) => {
    o.types = ["A", "B"];
    o.nodeType = new Uint32Array(34).map((_, v) => v % 3 === 0 ? 1 : 0);
    o.hide = { node: "B" };
  })();
  while (!hidden.step(1000)) {}
  const shown = hidden.result();
  expect(
    'place "new" with hide keeps every placed node, visible and hidden, bit for bit',
    shown.positions.slice(0, 60).every((x: number, i: number) => Object.is(x, kept[i])),
  );
  expect(
    'place "new" with hide reports why in chosen.hide and the hidden type',
    shown.chosen.hide?.reason === "hide: new nodes placed, the others kept (place: new)" && shown.chosen.place === "new" && shown.hidden?.type === "B",
  );
  const unknown = caught(make("classic", (o) => (o.place = "every")));
  expect("an unknown place is UnknownName", unknown?.code === "UnknownName" && unknown.detail.option === "place" && unknown.detail.name === "every");
}

{
  // previous and pinned on stress (2D and 3D) and 2D multilevel: pinned nodes bit for bit, the others move
  const ring = new Uint32Array(60).map((_, i) => (i % 2 === 0 ? i / 2 : (i / 2 + 0.5) % 30));
  for (const [preset, dimensions] of [["stress", 2], ["stress", 3], ["multilevel", 2]] as const) {
    const cold = new Layout(30, ring, Object.assign(new Options(), { preset, dimensions }));
    while (!cold.step(1000)) {}
    const previous = cold.result().positions.map((x: number) => x + 100);
    const pinned = new Uint8Array(30).map((_, v) => (v % 3 === 0 ? 1 : 0));
    const held = new Layout(30, ring, Object.assign(new Options(), { preset, dimensions, previous, pinned }));
    while (!held.step(1000)) {}
    const after = held.result().positions;
    let kept = true;
    let moved = false;
    for (let i = 0; i < after.length; i++) {
      if (pinned[Math.floor(i / dimensions)]) kept &&= Object.is(after[i], previous[i]);
      else moved ||= after[i] !== previous[i];
    }
    expect(`${preset} in ${dimensions}D keeps its pinned nodes bit for bit and moves the others`, kept && moved);
  }
  let refused: any = null;
  try {
    new Layout(30, ring, Object.assign(new Options(), { preset: "stress", dials: { node: 1 }, previous: new Float32Array(60), pinned: new Uint8Array(30) }));
  } catch (error) {
    refused = error;
  }
  expect("stress with another term weight refuses previous with Unsupported", refused?.code === "Unsupported" && refused.detail.option === "previous");
}

{
  // classic's force options: today's values by default, chosen.gravity reported, wrong values refused
  const caught = (build: () => unknown): any => {
    try {
      build();
      return null;
    } catch (error) {
      return error;
    }
  };
  const ring = new Uint32Array(80).map((_, i) => (i % 2 === 0 ? i / 2 : (i / 2 + 0.5) % 40));
  // The ring plus chords from node 0 to every 4th node: on the bare ring every mass is the mean, so hubs can't move it
  const hubbed = new Uint32Array([...ring, ...Array.from({ length: 9 }, (_, k) => [0, 4 * (k + 1)]).flat()]);
  const make = (preset: string, more: (o: any) => void = () => {}, edges = ring) => () => {
    const options = new Options();
    options.preset = preset;
    more(options);
    return new Layout(40, edges, options);
  };
  const draw = (more: (o: any) => void = () => {}, edges = ring) => {
    const run = make("classic", more, edges)();
    while (!run.step(1000)) {}
    return run.result();
  };
  const plain = draw();
  const same = (a: Float32Array, b: Float32Array) => a.length === b.length && a.every((x, i) => Object.is(x, b[i]));
  expect("chosen.gravity is { value: 0.05, auto: true } by default", plain.chosen.gravity?.value === 0.05 && plain.chosen.gravity?.auto === true);
  expect("a number pins gravity", draw((o) => (o.gravity = 0.2)).chosen.gravity?.auto === false);
  expect(
    "the defaults set by hand are the default layout",
    same(
      draw((o) => Object.assign(o, { hubs: "neutral", clusterSeparation: 0, gravity: "auto", gravityGrows: true, edgeWeightPower: 1, pack: 1, theta: 0.9 })).positions,
      plain.positions,
    ),
  );
  expect("edgeWeights all 1 are the unweighted layout", same(draw((o) => (o.edgeWeights = new Float32Array(40).fill(1))).positions, plain.positions));
  const hubPlain = draw(() => {}, hubbed).positions;
  for (const hubs of ["outside", "centre"]) {
    expect(`hubs ${hubs} changes the layout of a graph with a hub`, !same(draw((o) => (o.hubs = hubs), hubbed).positions, hubPlain));
  }
  const tree = make("tree")();
  while (!tree.step(1000)) {}
  expect("chosen.gravity is null off classic", tree.result().chosen.gravity === null);
  const weighted = caught(make("kosmeo", (o) => (o.edgeWeights = new Float32Array(40).fill(1))));
  expect("edgeWeights on an energy preset are Unsupported", weighted?.code === "Unsupported" && weighted.detail.option === "edge_weights" && weighted.detail.layout === "kosmeo");
  const short = caught(make("classic", (o) => (o.edgeWeights = new Float32Array(3))));
  expect("edgeWeights of the wrong length are LengthMismatch", short?.code === "LengthMismatch" && short.detail.what === "edge_weights");
  for (const [option, value, name] of [
    ["edgeWeights", new Float32Array(40).fill(-1), "edge_weights"],
    ["edgeWeightPower", -1, "edge_weight_power"],
    ["clusterSeparation", 1.5, "cluster_separation"],
    ["gravity", -0.5, "gravity"],
    ["gravity", Number.POSITIVE_INFINITY, "gravity"],
    ["pack", Number.NaN, "pack"],
    ["theta", -0.1, "theta"],
  ] as const) {
    const refused = caught(make("classic", (o) => (o[option] = value)));
    expect(`${option} ${value} is OptionOutOfRange`, refused?.code === "OptionOutOfRange" && refused.detail.option === name);
  }
  const long = (preset: string, more: (o: any) => void = () => {}) => {
    const run = make(preset, (o) => {
      o.edgeLengths = Float32Array.from({ length: 40 }, (_, e) => 1 + 2 * (e % 2));
      more(o);
    })();
    while (!run.step(1000)) {}
    return run.result();
  };
  expect("edgeLengths are taken by stress", !same(long("stress").positions, long("stress", (o) => (o.edgeLengths = null)).positions));
  expect("equal edgeLengths are the layout without them", same(long("stress", (o) => (o.edgeLengths = new Array(40).fill(3))).positions, long("stress", (o) => (o.edgeLengths = null)).positions));
  const exact = long("kosmeo", (o) => (o.exactBelow = 20)).chosen;
  expect("edgeLengths keep kosmeo on the exact engine, and chosen says so", exact.engine === "energy");
  const lengths = caught(make("classic", (o) => (o.edgeLengths = new Float32Array(40).fill(1))));
  expect("edgeLengths on classic are Unsupported", lengths?.code === "Unsupported" && lengths.detail.option === "edge_lengths" && lengths.detail.layout === "classic");
  const flat = caught(make("stress", (o) => (o.edgeLengths = new Float32Array(40))));
  expect("edgeLengths of 0 are OptionOutOfRange", flat?.code === "OptionOutOfRange" && flat.detail.option === "edge_lengths");
  const hubs = caught(make("classic", (o) => (o.hubs = "middle")));
  expect("an unknown hubs is UnknownName", hubs?.code === "UnknownName" && hubs.detail.option === "hubs" && hubs.detail.name === "middle");
  for (const value of ["strong", true, [0.1]]) {
    const refused = caught(make("classic", (o) => (o.gravity = value)));
    expect(`gravity ${JSON.stringify(value)} is InvalidOption`, refused?.code === "InvalidOption" && refused.detail.option === "gravity");
  }
}

{
  // Progress: from 0 to exactly 1 once step says done, never falling
  const options = new Options();
  options.preset = "kosmeo";
  const run = new Layout(4, edges, options);
  let last = run.progress();
  let ok =
    typeof last.fraction === "number" &&
    last.fraction < 1 &&
    typeof last.iterations === "number" &&
    (last.expectedIterations === null || typeof last.expectedIterations === "number") &&
    last.level === 0 &&
    last.levels === 1;
  for (let done = false; !done; ) {
    done = run.step(300);
    const now = run.progress();
    ok &&= now.fraction >= last.fraction && done === (now.fraction === 1);
    last = now;
  }
  expect("progress() climbs to exactly 1 when step says done", ok && last.iterations === last.expectedIterations);
}

{
  const draw = (preset: string, more: (o: any) => void = () => {}) => {
    const options = new Options();
    options.preset = preset;
    more(options);
    const run = new Layout(4, edges, options);
    while (!run.step(1000)) {}
    return run.result();
  };
  const grouped = draw("grouped", (o) => (o.group = new Uint32Array([19, 19, 3, 3])));
  expect(
    "grouped gives each node's group, the index of its box",
    grouped.group instanceof Uint32Array && grouped.group.join() === "1,1,0,0",
  );
  expect("group is null for the other presets", draw("tree").group === null);
  expect("mainNode sets the focus node", draw("focus", (o) => (o.mainNode = 3)).chosen.focus.node === 3);
  expect("mainNode sets the tree's root", draw("tree", (o) => (o.mainNode = 3)).positions.length === 8);
}

{
  // A tree far wider than tall is banded by default and says why; subtreeRows false keeps one row
  const broom: number[] = [];
  for (let k = 1; k <= 10; k++) {
    broom.push(0, k);
    for (let j = 0; j < 3; j++) broom.push(k, 11 + 3 * (k - 1) + j);
  }
  const wide = (rows?: boolean) => {
    const o = new Options();
    o.preset = "tree";
    o.leafStacking = false;
    if (rows !== undefined) o.subtreeRows = rows;
    const run = new Layout(41, new Uint32Array(broom), o);
    while (!run.step(1000)) {}
    return run.result().chosen.subtreeRows;
  };
  const banded = wide();
  expect('a tree past 4:1 is banded, reason "wide"', banded !== null && banded.reason === "wide" && banded.bandWidth > 0);
  expect("subtreeRows false keeps one row", wide(false) === null);
}

{
  // Every recipe's options pass straight into Options, and the recipe lays out
  const folder = "recipes";
  for (const file of readdirSync(folder).filter((f) => f.endsWith(".json"))) {
    const recipe = JSON.parse(readFileSync(join(folder, file), "utf8"));
    let ok = false;
    try {
      const options = Object.assign(new Options(), { preset: recipe.preset, ...recipe.options });
      const run = new Layout(4, edges, options);
      while (!run.step(1000)) {}
      ok = run.result().positions.length === 8;
    } catch (e) {
      console.error(file, e);
    }
    expect(`the ${recipe.name} recipe's options are taken as they are`, ok);
  }
}

{
  // A sweep: accepted option sets on every preset, to the end and result(), never throw; a refusal comes at create
  const presets = [
    "classic", "kosmeo", "stress", "multilevel", "springs", "focus", "layered",
    "tree", "radial", "balloon", "grouped", "circle", "orbit", "stack", "cone", "onion", "bubble", "islands", "ball",
  ];
  const sets: Record<string, unknown>[] = [
    {},
    { frameWidth: 319, frameHeight: 188, pushCap: 0.5 },
    { project: false, measures: false },
    { clearOverlaps: true, size: "size" },
    { clearOverlaps: true, size: "size", frameWidth: 319, frameHeight: 188 },
    { clearOverlaps: true, size: "size", dimensions: 3 },
    { resultBudget: 3 },
    { compactness: 1, edgeLength: 19 },
    { types: ["A", "B"], nodeType: "nodes", edgeType: "edges", hide: "auto" },
    { types: ["A", "B"], edgeType: "edges", hide: { edge: "B" } },
    { mainNode: 0, focusRings: "pagerank", ringWeight: 0, groupWeight: 88 },
    { dimensions: 3 },
    { previous: "previous", pinned: "pinned", anchor: 0 },
    { previous: "previous", pinned: "pinned" },
    { leafStacking: true, subtreeRows: true, circleLift: true, treeStyle: "tidy" },
    { layering: "breadth" },
    { maxIterations: 1, motion: "smooth" },
    { detail: "full", exactBelow: 3 },
    { budget: 300 },
    { hubs: "outside", clusterSeparation: 1, gravity: 0, gravityGrows: false, pack: null, theta: 0 },
    { edgeWeights: "edgeWeights", edgeWeightPower: 2, pack: 3, gravity: "auto" },
    { edgeLengths: "edgeLengths" },
  ];
  const graphs: [string, number, Uint32Array][] = [
    ["four nodes", 4, edges],
    ["one node", 1, new Uint32Array()],
    ["no edges", 19, new Uint32Array()],
  ];
  let ran = 0;
  let refused = 0;
  const problems: string[] = [];
  for (const preset of presets) {
    for (const set of sets) {
      for (const [name, count, pairs] of graphs) {
        const options = new Options();
        options.preset = preset;
        const fill: Record<string, unknown> = {
          nodes: new Uint32Array(count).map((_, v) => v % 2),
          edges: new Uint32Array(pairs.length / 2).map((_, e) => e % 2),
          previous: new Float32Array(2 * count).map((_, i) => (i * 19) % 88),
          size: new Float32Array(count).fill(50),
          pinned: new Uint8Array(count).map((_, v) => (v === 0 ? 1 : 0)),
          edgeWeights: new Float32Array(pairs.length / 2).fill(2),
          edgeLengths: new Float32Array(pairs.length / 2).map((_, e) => 1 + e),
        };
        for (const [key, value] of Object.entries(set)) options[key] = typeof value === "string" && value in fill ? fill[value] : value;
        let run;
        try {
          run = new Layout(count, pairs, options);
        } catch (error) {
          if (!(error instanceof Error && error.name === "KosmeoError")) problems.push(`${preset} ${JSON.stringify(set)} ${name}: ${error}`);
          refused++;
          continue;
        }
        try {
          let last = run.progress().fraction;
          let done = false;
          for (let calls = 0; !done && calls < 100000; calls++) {
            done = run.step(88);
            const now = run.progress().fraction;
            if (now < last || done !== (now === 1)) problems.push(`${preset} ${JSON.stringify(set)} ${name}: progress ${last} then ${now}`);
            last = now;
          }
          const result = run.result();
          if (!done || !Array.from(result.positions).every(Number.isFinite)) problems.push(`${preset} ${JSON.stringify(set)} ${name}: not done or not finite`);
          ran++;
        } catch (error) {
          problems.push(`${preset} ${JSON.stringify(set)} ${name}: threw after create: ${error}`);
        }
      }
    }
  }
  if (problems.length) console.error(problems.slice(0, 10).join("\n"));
  expect(`the sweep runs ${ran} accepted option sets to the end without a throw (${refused} refused at create)`, problems.length === 0 && ran > 300);
}

{
  // tuning and restarts: echoed only when set, out of range refused, restarts off the annealing refused
  const caught = (build: () => unknown): any => {
    try {
      build();
      return null;
    } catch (error) {
      return error;
    }
  };
  const ring = new Uint32Array(60).map((_, i) => (i % 2 === 0 ? i / 2 : (i / 2 + 0.5) % 30));
  const make = (preset: string, more: (o: any) => void = () => {}) => () => {
    const options = new Options();
    options.preset = preset;
    more(options);
    return new Layout(30, ring, options);
  };
  const finished = (build: () => any) => {
    const run = build();
    while (!run.step(1000)) {}
    return run.result();
  };
  const plain = finished(make("classic"));
  expect("chosen has no tuning or restarts by default", !("tuning" in plain.chosen) && !("restarts" in plain.chosen));
  // crossingWork: the work per move of an "auto" energy run that counts crossings in 2D, absent elsewhere
  const counted = finished(make("kosmeo"));
  expect("an auto energy run reports chosen.crossingWork", Number.isInteger(counted.chosen.crossingWork) && counted.chosen.crossingWork >= 0);
  const uncounted = [plain, finished(make("stress")), finished(make("kosmeo", (o) => (o.dimensions = 3)))];
  expect("chosen has no crossingWork off the counting runs (classic, stress, kosmeo in 3D)", uncounted.every((r) => !("crossingWork" in r.chosen)));
  const tuned = finished(make("classic", (o) => (o.tuning = { dragHops: 2, placeReach: 2 })));
  expect("chosen.tuning reports the keys set away from their default", JSON.stringify(tuned.chosen.tuning) === '{"dragHops":2}');
  expect("a drag-only key leaves the layout's bytes alone", tuned.positions.every((x: number, i: number) => Object.is(x, plain.positions[i])));
  const off = caught(make("classic", (o) => (o.tuning = { dragHops: 1.5 })));
  expect("a tuning value off its range is OptionOutOfRange with the key", off?.code === "OptionOutOfRange" && off.detail.option === "dragHops");
  const unknown = caught(make("classic", (o) => (o.tuning = { nope: 1 })));
  expect("an unknown tuning key is OptionOutOfRange (tuning)", unknown?.code === "OptionOutOfRange" && unknown.detail.option === "tuning");
  const kept = finished(make("kosmeo", (o) => (o.restarts = 2)));
  expect("chosen.restarts reports the runs and the one kept", kept.chosen.restarts?.runs === 2 && [0, 1].includes(kept.chosen.restarts.kept));
  const refused = caught(make("classic", (o) => (o.restarts = 2)));
  expect("restarts on classic is Unsupported", refused?.code === "Unsupported" && refused.detail.option === "restarts");
}

if (failures.length) {
  console.error(`FAIL: ${failures.length} check(s)`);
  process.exit(1);
}
console.log(`ok: ${entry} has the 0.2.0 option surface`);
