// ?part=path: the path between nodes selected one by one (U7), from p01 to a second node, lit with the rest faded and a
// badge on each selected node
//   &to=<id>        the second node (default p17, four hops away); &to=t08 has no path in the loaded graph
//   &via=<id>       a third node, between the two
//   &answer=none    onFindPath's answer: not connected at all; &answer=fail rejects; else each leg is found
//   &directed=1     follow relationships from source to target only
import { useState } from "react";
import { GraphView, type FindPathAnswer, type FindPathRequest } from "../src/index.ts";
import { researchGraph } from "../tests/fixtures/research.ts";

const params = new URLSearchParams(location.search);
const graph = researchGraph();
const FIRST = ["p01", ...(params.has("via") ? [params.get("via")!] : []), params.get("to") ?? "p17"];

/** The app's database, answering after a moment so the pending state shows; it merges nothing, the graph is all of it. */
function findPath(request: FindPathRequest): Promise<FindPathAnswer> {
  const answer = params.get("answer");
  window.__gu = { ...window.__gu, events: [...(window.__gu?.events ?? []), { findPath: request.ids, directed: request.directed }] };
  return new Promise((resolve, reject) =>
    setTimeout(() => {
      if (answer === "fail") reject(new Error("the database is offline"));
      else resolve({ legs: request.ids.slice(1).map(() => (answer === "none" ? null : { nodes: [], edges: [] })) });
    }, 300),
  );
}

export function PathPart() {
  const [selected, setSelected] = useState(FIRST);
  return (
    <div className="demo-canvas">
      <GraphView
        nodes={graph.nodes}
        edges={graph.edges}
        selectedIds={selected}
        onSelect={(id) => setSelected(id === null ? [] : [id])}
        onSelectMany={setSelected}
        directed={params.get("directed") === "1"}
        onFindPath={findPath}
        onReady={(api) => {
          window.__gu = { ...window.__gu, graph: api?.graph, sigma: api?.sigma, settled: api?.settled, screenOf: api?.screenOf };
        }}
      />
    </div>
  );
}
