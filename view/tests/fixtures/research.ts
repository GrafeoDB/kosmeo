import type { GraphData, GraphEdge, GraphNode } from "../../src/graph/data.js";

// The kit's test graph, shared by the unit tests and the demo, so the screenshots and the unit tests agree: 48 nodes
// (Person, Paper, Topic, Lab, Journal), six relationship types, a few long captions and one isolated node. Roles the
// tests lean on: the hub is the first node (p01, a Person, source of e0); w01 is e0's target; j02 is not next to the
// hub; p08 is a drag node with its neighbour w07 and, four or more hops away, p16 and p17; Lab joins upper nodes, so it
// is the type a 2.5D view lowers; t08 has no relationships.

const node = (id: string, label: string, name: string, properties: Record<string, unknown> = {}): GraphNode => ({
  id,
  labels: [label],
  properties: { [label === "Paper" ? "title" : "name"]: name, ...properties },
});

const NODES: GraphNode[] = [
  node("p01", "Person", "Ines Moreau", { role: "professor", since: 2009 }),
  node("p02", "Person", "Tomas Varga", { role: "postdoc", since: 2019 }),
  node("p03", "Person", "Lena Okafor", { role: "student", since: 2022 }),
  node("p04", "Person", "Rafael Lindqvist", { role: "professor", since: 2005 }),
  node("p05", "Person", "Mei Tanaka", { role: "student", since: 2021 }),
  node("p06", "Person", "Jonas Brandt", { role: "engineer", since: 2016 }),
  node("p07", "Person", "Amara Diallo", { role: "postdoc", since: 2020 }),
  node("p08", "Person", "Pavel Novak", { role: "professor", since: 2011 }),
  node("p09", "Person", "Sofia Reyes", { role: "student", since: 2023 }),
  node("p10", "Person", "Kwame Mensah", { role: "postdoc", since: 2018 }),
  node("p11", "Person", "Hannah Weiss", { role: "engineer", since: 2014 }),
  node("p12", "Person", "Arjun Rao", { role: "student", since: 2022 }),
  node("p13", "Person", "Elena Petrova", { role: "professor", since: 2003 }),
  node("p14", "Person", "Noah Fischer", { role: "student", since: 2021 }),
  node("p15", "Person", "Yara Haddad", { role: "postdoc", since: 2017 }),
  node("p16", "Person", "Oskar Nilsson", { role: "student", since: 2024 }),
  node("p17", "Person", "Iris Kaplan", { role: "engineer", since: 2015 }),
  node("w01", "Paper", "Stress layouts for large graphs", { year: 2018 }),
  node("w02", "Paper", "A multilevel method for force-directed drawing with guaranteed convergence", { year: 2020 }),
  node("w03", "Paper", "Labels that stay put", { year: 2021 }),
  node("w04", "Paper", "Spectral seeds", { year: 2016 }),
  node("w05", "Paper", "Edge bundling without the hairball: a study of readability on dense networks", { year: 2019 }),
  node("w06", "Paper", "Communities at a glance", { year: 2022 }),
  node("w07", "Paper", "Dragging nodes through a running layout", { year: 2023 }),
  node("w08", "Paper", "Packing components", { year: 2017 }),
  node("w09", "Paper", "Crossings and how to count them", { year: 2015 }),
  node("w10", "Paper", "Layered drawings of citation networks", { year: 2020 }),
  node("w11", "Paper", "Readable graphs on small screens", { year: 2024 }),
  node("w12", "Paper", "The cost of a frame", { year: 2021 }),
  node("w13", "Paper", "Incremental layout for streaming graphs", { year: 2023 }),
  node("w14", "Paper", "Colour for categories", { year: 2018 }),
  node("t01", "Topic", "Graph layout"),
  node("t02", "Topic", "Spectral methods"),
  node("t03", "Topic", "Force-directed drawing"),
  node("t04", "Topic", "Community detection"),
  node("t05", "Topic", "Label placement"),
  node("t06", "Topic", "Edge bundling"),
  node("t07", "Topic", "Network visualisation"),
  node("t08", "Topic", "Hypergraph drawing"),
  node("l01", "Lab", "Harbour Systems Lab", { city: "Rotterdam" }),
  node("l02", "Lab", "Meridian Lab", { city: "Lisbon" }),
  node("l03", "Lab", "North Graphics Group", { city: "Tromsø" }),
  node("l04", "Lab", "Lattice Lab", { city: "Kraków" }),
  node("l05", "Lab", "Delta Vis Lab", { city: "Ghent" }),
  node("j01", "Journal", "Graph Drawing Letters"),
  node("j02", "Journal", "Visual Computing Review"),
  node("j03", "Journal", "Network Science Notes"),
  node("j04", "Journal", "Applied Layout Quarterly"),
];

// [type, source, target]; ids are e0, e1, ... in this order
const LINKS: [string, string, string][] = [
  ["AUTHORED", "p01", "w01"],
  ["AUTHORED", "p01", "w02"],
  ["AUTHORED", "p01", "w03"],
  ["MEMBER_OF", "p01", "l01"],
  ["ADVISES", "p01", "p02"],
  ["ADVISES", "p01", "p03"],
  ["AUTHORED", "p02", "w01"],
  ["AUTHORED", "p03", "w03"],
  ["MEMBER_OF", "p02", "l01"],
  ["MEMBER_OF", "p03", "l01"],
  ["AUTHORED", "p04", "w04"],
  ["AUTHORED", "p04", "w09"],
  ["ADVISES", "p04", "p05"],
  ["MEMBER_OF", "p04", "l02"],
  ["MEMBER_OF", "p05", "l02"],
  ["AUTHORED", "p05", "w04"],
  ["AUTHORED", "p06", "w12"],
  ["AUTHORED", "p06", "w05"],
  ["MEMBER_OF", "p06", "l02"],
  ["AUTHORED", "p07", "w05"],
  ["AUTHORED", "p07", "w06"],
  ["MEMBER_OF", "p07", "l03"],
  ["AUTHORED", "p08", "w07"],
  ["AUTHORED", "p08", "w08"],
  ["ADVISES", "p08", "p09"],
  ["MEMBER_OF", "p08", "l03"],
  ["MEMBER_OF", "p09", "l03"],
  ["AUTHORED", "p09", "w08"],
  ["AUTHORED", "p10", "w10"],
  ["AUTHORED", "p10", "w06"],
  ["MEMBER_OF", "p10", "l04"],
  ["AUTHORED", "p11", "w12"],
  ["AUTHORED", "p11", "w14"],
  ["MEMBER_OF", "p11", "l04"],
  ["ADVISES", "p13", "p12"],
  ["ADVISES", "p13", "p14"],
  ["AUTHORED", "p13", "w09"],
  ["AUTHORED", "p13", "w11"],
  ["MEMBER_OF", "p13", "l05"],
  ["MEMBER_OF", "p12", "l05"],
  ["AUTHORED", "p12", "w11"],
  ["AUTHORED", "p14", "w13"],
  ["AUTHORED", "p15", "w14"],
  ["AUTHORED", "p15", "w02"],
  ["MEMBER_OF", "p15", "l04"],
  ["ADVISES", "p15", "p16"],
  ["AUTHORED", "p16", "w13"],
  ["MEMBER_OF", "p16", "l05"],
  ["AUTHORED", "p17", "w13"],
  ["MEMBER_OF", "p17", "l05"],
  ["CITES", "w02", "w01"],
  ["CITES", "w02", "w04"],
  ["CITES", "w03", "w09"],
  ["CITES", "w05", "w01"],
  ["CITES", "w06", "w04"],
  ["CITES", "w07", "w02"],
  ["CITES", "w08", "w09"],
  ["CITES", "w10", "w06"],
  ["CITES", "w11", "w03"],
  ["CITES", "w12", "w07"],
  ["CITES", "w13", "w10"],
  ["CITES", "w14", "w06"],
  ["ABOUT", "w01", "t01"],
  ["ABOUT", "w02", "t03"],
  ["ABOUT", "w03", "t05"],
  ["ABOUT", "w04", "t02"],
  ["ABOUT", "w05", "t06"],
  ["ABOUT", "w06", "t04"],
  ["ABOUT", "w07", "t03"],
  ["ABOUT", "w08", "t01"],
  ["ABOUT", "w09", "t01"],
  ["ABOUT", "w10", "t07"],
  ["ABOUT", "w11", "t07"],
  ["ABOUT", "w12", "t07"],
  ["ABOUT", "w13", "t01"],
  ["ABOUT", "w14", "t07"],
  ["PUBLISHED_IN", "w01", "j01"],
  ["PUBLISHED_IN", "w02", "j01"],
  ["PUBLISHED_IN", "w04", "j02"],
  ["PUBLISHED_IN", "w05", "j02"],
  ["PUBLISHED_IN", "w06", "j03"],
  ["PUBLISHED_IN", "w09", "j02"],
  ["PUBLISHED_IN", "w10", "j03"],
  ["PUBLISHED_IN", "w11", "j04"],
  ["PUBLISHED_IN", "w12", "j04"],
  ["PUBLISHED_IN", "w13", "j03"],
];

const EDGES: GraphEdge[] = LINKS.map(([type, source, target], i) => ({ id: `e${i}`, type, source, target, properties: {} }));

/** The research graph; each call gives fresh arrays, so a view takes it as a new graph. */
export function researchGraph(): GraphData {
  return { nodes: NODES.map((n) => ({ ...n, properties: { ...n.properties } })), edges: EDGES.map((e) => ({ ...e })) };
}

/** The research graph, one shared copy, for tests that rerender with the same arrays on purpose. */
export const research: GraphData = researchGraph();

/**
 * The research graph dated for the timeline: each paper, and each CITES and PUBLISHED_IN from it, has `published`, an
 * ISO 8601 date in the paper's `year`. `year` and `since` are numbers, so "auto" has the one candidate, `published`.
 */
export function researchDatedGraph(): GraphData {
  const graph = researchGraph();
  const dates = new Map<string, string>();
  graph.nodes.forEach((n, i) => {
    if (typeof n.properties.year !== "number") return;
    // A month and day from the node's place in the list, so dates within a year differ
    const date = `${n.properties.year}-${String((i % 12) + 1).padStart(2, "0")}-${String((i % 27) + 1).padStart(2, "0")}`;
    dates.set(n.id, date);
    n.properties.published = date;
  });
  for (const e of graph.edges) if ((e.type === "CITES" || e.type === "PUBLISHED_IN") && dates.has(e.source)) e.properties = { published: dates.get(e.source)! };
  return graph;
}
