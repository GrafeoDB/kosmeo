// ?part=cities: nodes drawn at their location (positionOf), as a Grafeo result with point values gives them
//   &graph=people         with people who have no location, laid out around the cities (default)
//   &graph=cities         cities only: every node has a location, so no layout runs
//   &graph=world          cities around the Earth, with a flight across the 180th meridian
//   &graph=cafes          one city, with three cafés at one address
//   &map=off              the same graph without positionOf
//   &view=3d              opens on the globe
import { useState } from "react";
import { GraphStage, locationOf, type Dimension } from "../src/index.ts";
import { cafesGraph, citiesGraph, peopleInCities, worldGraph } from "../tests/fixtures/cities.ts";

const params = new URLSearchParams(location.search);
const GRAPHS = { people: peopleInCities, cities: citiesGraph, world: worldGraph, cafes: cafesGraph };
const name = params.get("graph");
const graph = GRAPHS[name === "cities" || name === "world" || name === "cafes" ? name : "people"]();

export function CitiesPart() {
  const [dimension, setDimension] = useState<Dimension>(params.get("view") === "3d" ? "3d" : "2d");
  const [selected, setSelected] = useState<string | null>(null);
  const [mapped, setMapped] = useState(params.get("map") !== "off");
  const selection = { selectedId: selected, onSelect: setSelected };
  const tools = (
    <label>
      <input type="checkbox" checked={mapped} onChange={(event) => setMapped(event.target.checked)} /> On the map
    </label>
  );
  return (
    <div className="demo-canvas">
      <GraphStage
        nodes={graph.nodes}
        edges={graph.edges}
        dimension={dimension}
        onDimensionChange={setDimension}
        positionOf={mapped ? locationOf : undefined}
        view={{
          ...selection,
          tools,
          onReady: (api) => {
            window.__gu = { ...window.__gu, graph: api?.graph, sigma: api?.sigma, settled: api?.settled, screenOf: api?.screenOf };
          },
        }}
        view3d={{ ...selection, tools, onReady: (api) => void (window.__gu = { ...window.__gu, three: api }) }}
      />
    </div>
  );
}
