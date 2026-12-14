import type { GraphData, GraphEdge, GraphNode } from "../../src/graph/data.js";

// Located nodes as a Grafeo result holds them: `point()` values under `location`

type Place = [longitude: number, latitude: number];

const EUROPE: Record<string, Place> = {
  Amsterdam: [4.9041, 52.3676],
  Athens: [23.7275, 37.9838],
  Barcelona: [2.1734, 41.3851],
  Berlin: [13.405, 52.52],
  Brussels: [4.3517, 50.8503],
  Copenhagen: [12.5683, 55.6761],
  Helsinki: [24.9384, 60.1699],
  Lisbon: [-9.1393, 38.7223],
  London: [-0.1276, 51.5072],
  Madrid: [-3.7038, 40.4168],
  Oslo: [10.7522, 59.9139],
  Paris: [2.3522, 48.8566],
  Prague: [14.4378, 50.0755],
  Rome: [12.4964, 41.9028],
  Vienna: [16.3738, 48.2082],
  Warsaw: [21.0122, 52.2297],
};
const ELSEWHERE: Record<string, Place> = {
  Auckland: [174.7633, -36.8485],
  "Buenos Aires": [-58.3816, -34.6037],
  "Cape Town": [18.4241, -33.9249],
  Honolulu: [-157.8583, 21.3069],
  "New York": [-74.006, 40.7128],
  Suva: [178.4419, -18.1416],
  Tokyo: [139.6503, 35.6762],
};
const LINES = [
  ["Amsterdam", "Brussels"],
  ["Amsterdam", "Berlin"],
  ["Brussels", "Paris"],
  ["Brussels", "London"],
  ["Paris", "London"],
  ["Paris", "Barcelona"],
  ["Barcelona", "Madrid"],
  ["Madrid", "Lisbon"],
  ["Berlin", "Copenhagen"],
  ["Berlin", "Prague"],
  ["Berlin", "Warsaw"],
  ["Copenhagen", "Oslo"],
  ["Prague", "Vienna"],
  ["Vienna", "Rome"],
  ["Rome", "Athens"],
  ["Warsaw", "Helsinki"],
];
const FLIGHTS = [
  ["London", "New York"],
  ["New York", "Buenos Aires"],
  ["Paris", "Cape Town"],
  ["Paris", "Tokyo"],
  ["Tokyo", "Honolulu"],
  ["Honolulu", "Suva"],
  ["Suva", "Auckland"],
];
const PEOPLE = { Alix: ["Amsterdam", "Paris"], Gus: ["Berlin"], Mia: ["Paris"], Jules: ["Barcelona", "Madrid"], Vincent: ["Amsterdam"], Butch: ["Prague"] };

const city = ([name, [longitude, latitude]]: [string, Place]): GraphNode => ({
  id: name,
  labels: ["City"],
  properties: { name, location: { $point: { crs: "wgs-84", longitude, latitude } } },
});
const link = (type: string, source: string, target: string): GraphEdge => ({ id: `${source}-${type}-${target}`, type, source, target, properties: {} });

/** European cities and their railway lines: every node has a location. */
export function citiesGraph(): GraphData {
  return { nodes: Object.entries(EUROPE).map(city), edges: LINES.map(([a, b]) => link("RAIL", a, b)) };
}

/** The cities, with people who have no location and the cities they know. */
export function peopleInCities(): GraphData {
  const { nodes, edges } = citiesGraph();
  const people = Object.keys(PEOPLE).map((name): GraphNode => ({ id: name, labels: ["Person"], properties: { name } }));
  return {
    nodes: [...nodes, ...people],
    edges: [
      ...edges,
      ...Object.entries(PEOPLE).flatMap(([name, cities]) => cities.map((at) => link("LIVES_IN", name, at))),
      link("KNOWS", "Alix", "Gus"),
      link("KNOWS", "Mia", "Vincent"),
    ],
  };
}

/** Cities around the Earth, with flights, one of them across the 180th meridian. */
export function worldGraph(): GraphData {
  const { nodes, edges } = citiesGraph();
  return { nodes: [...nodes, ...Object.entries(ELSEWHERE).map(city)], edges: [...edges, ...FLIGHTS.map(([a, b]) => link("FLIGHT", a, b))] };
}

/** Cafés in Amsterdam, three of them at one address. */
export function cafesGraph(): GraphData {
  const places: Place[] = [
    [4.8952, 52.3702],
    [4.8952, 52.3702],
    [4.8952, 52.3702],
    [4.8838, 52.3752],
    [4.9, 52.3731],
    [4.8936, 52.3579],
    [4.9123, 52.3667],
  ];
  const nodes = places.map(([longitude, latitude], i): GraphNode => {
    const name = `Café ${i + 1}`;
    return { id: name, labels: ["Café"], properties: { name, location: { $point: { crs: "wgs-84", longitude, latitude } } } };
  });
  return { nodes, edges: nodes.slice(1).map((node) => link("NEAR", "Café 1", node.id)) };
}
