import type { GraphData, GraphEdge, GraphNode } from "../src/index.ts";

// The demo's generated graphs, each the same on every call, so a test sees one graph per URL

/** A small deterministic generator (mulberry32). */
function random(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const LABELS = ["Person", "Company", "City", "Product", "Event", "Topic", "Team", "Paper", "Venue", "Tag"];

/**
 * `nodes` nodes and `edges` edges in clusters: labels are skewed (the first ones the largest), and edges favour nearby
 * ids, so the layout finds clusters.
 */
export function largeGraph(nodes: number, edges: number): GraphData {
  const rand = random(nodes * 31 + edges);
  const out: GraphNode[] = [];
  for (let i = 0; i < nodes; i++) {
    const label = LABELS[Math.min(LABELS.length - 1, Math.floor(-Math.log(1 - rand()) * 2.2))];
    out.push({ id: `n${i}`, labels: [label], properties: { name: `${label} ${i}` } });
  }
  const rels: GraphEdge[] = [];
  for (let i = 0; i < edges && nodes > 0; i++) {
    const source = Math.floor(rand() * nodes);
    const near = rand() < 0.8;
    const target = near ? (source + 1 + Math.floor(rand() * 20)) % nodes : Math.floor(rand() * nodes);
    rels.push({ id: `r${i}`, type: near ? "LINKS" : "SEES", source: `n${source}`, target: `n${target}`, properties: {} });
  }
  return { nodes: out, edges: rels };
}

/**
 * Communities to find: a planted partition of about sqrt(nodes) groups of uneven size, `edges` distinct edges, 90%
 * inside a group. A node's label is its group's colour class ("Class 1" to "Class 8").
 */
export function communitiesGraph(nodes: number, edges: number): GraphData {
  const rand = random(nodes * 31 + edges + 5);
  const k = Math.max(2, Math.round(Math.sqrt(nodes)));
  const weights = Array.from({ length: k }, () => 1 + 5 * rand() ** 2);
  const total = weights.reduce((a, b) => a + b, 0);
  const sizes = weights.map((w) => Math.max(2, Math.floor((w / total) * nodes)));
  // What the rounding left over goes round the groups, one node each
  for (let g = 0, left = nodes - sizes.reduce((a, b) => a + b, 0); left > 0; g = (g + 1) % k, left--) sizes[g]++;
  const start = sizes.map((_, g) => sizes.slice(0, g).reduce((a, b) => a + b, 0));
  const group = new Int32Array(nodes);
  sizes.forEach((size, g) => group.fill(g, start[g], start[g] + size));
  const out: GraphNode[] = Array.from({ length: nodes }, (_, i) => ({
    id: `c${i}`,
    labels: [`Class ${(group[i] % 8) + 1}`],
    properties: { name: `${group[i] + 1}.${i - start[group[i]]}` },
  }));
  const rels: GraphEdge[] = [];
  const seen = new Set<number>();
  while (rels.length < Math.min(edges, (nodes * (nodes - 1)) / 2)) {
    const a = Math.floor(rand() * nodes);
    const g = group[a];
    const inside = rand() < 0.9;
    const b = inside ? start[g] + Math.floor(rand() * sizes[g]) : Math.floor(rand() * nodes);
    const pair = Math.min(a, b) * nodes + Math.max(a, b);
    if (a === b || seen.has(pair) || (!inside && group[b] === g)) continue;
    seen.add(pair);
    rels.push({ id: `c${rels.length}e`, type: inside ? "WITHIN" : "BETWEEN", source: `c${a}`, target: `c${b}`, properties: {} });
  }
  return { nodes: out, edges: rels };
}

/** A lab and the ten people tied to it, by full name: 11 nodes in a star, the first person tied four times. */
export function starGraph(): GraphData {
  const people: [name: string, types: string[]][] = [
    ["Ines Moreau", ["FOUNDED", "MEMBER_OF", "LEADS", "FUNDS"]],
    ["Rafael Lindqvist", ["FUNDS"]],
    ["Elena Petrova", ["FUNDS"]],
    ["Kwame Mensah", ["FUNDS"]],
    ["Tomas Varga", ["MEMBER_OF"]],
    ["Lena Okafor", ["MEMBER_OF"]],
    ["Mei Tanaka", ["MEMBER_OF"]],
    ["Jonas Brandt", ["MEMBER_OF"]],
    ["Amara Diallo", ["MEMBER_OF"]],
    ["Hannah Weiss", ["MEMBER_OF"]],
  ];
  const hub: GraphNode = { id: "star-hub", labels: ["Lab"], properties: { name: "Harbour Systems Lab" } };
  const nodes = [...people.map(([name], i) => ({ id: `star-${i + 1}`, labels: ["Person"], properties: { name } })), hub];
  const edges = people.flatMap(([, types], i) =>
    types.map((type, k) => ({ id: `star-${i + 1}-${k}`, type, source: `star-${i + 1}`, target: hub.id, properties: {} })),
  );
  return { nodes, edges };
}

/** One node and no relationships. */
export function oneGraph(): GraphData {
  return { nodes: [{ id: "one", labels: ["Lab"], properties: { name: "Meridian Lab" } }], edges: [] };
}

/**
 * Nodes placed in a 620 by 400 viewBox (y down, as in SVG), filling it to its corners as a drawing does, captions
 * included: "Anton Weber" at the bottom left, under where the legend sits, and "Bea Lund" at the top right, her
 * caption ending at the box's edge, under the app's tools, and "Dev Rao" at the bottom right, under the zoom buttons.
 */
export function boxGraph(): GraphData {
  const at: [id: string, name: string, label: string, x: number, y: number][] = [
    ["anton", "Anton Weber", "Person", 12, 388],
    ["bea", "Bea Lund", "Person", 550, 12],
    ["cora", "Cora Nash", "Person", 12, 12],
    ["dev", "Dev Rao", "Person", 556, 388],
    ["lab", "Northside Lab", "Lab", 310, 200],
    ["mid", "Graph Club", "Lab", 160, 290],
  ];
  const nodes = at.map(([id, name, label, x, y]) => ({ id, labels: [label], properties: { name }, position: { x, y } }));
  const edges = ["anton", "bea", "cora", "dev", "mid"].map((id) => ({ id: `${id}-lab`, type: "MEMBER_OF", source: id, target: "lab", properties: {} }));
  return { nodes, edges };
}
