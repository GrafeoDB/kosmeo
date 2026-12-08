// ?part=timeline: the timeline under the stage, over the dated research graph (U8)
//   &mode=cumulative      from the start up to the handle (default window)
//   &from=2017&to=2021    the range at the start, as years, the last not included (default everything dated)
//   &outside=hide         what the range leaves out is hidden (default faded)
//   &undated=hide         undated nodes and edges hidden too
//   &select=p01,p08       nodes selected one by one, so the path searches only what the range shows
import { useState } from "react";
import { GraphView, Timeline, type GraphShown } from "../src/index.ts";
import { researchDatedGraph } from "../tests/fixtures/research.ts";

const params = new URLSearchParams(location.search);
const graph = researchDatedGraph();
const mode = params.get("mode") === "cumulative" ? "cumulative" : "window";
const outside = params.get("outside") === "hide" ? "hide" : "fade";
const undated = params.get("undated") === "hide" ? "hide" : "show";
const year = (name: string) => (params.has(name) ? Date.UTC(Number(params.get(name)), 0, 1) : null);
const [from, to] = [year("from"), year("to")];
const defaultRange = from !== null && to !== null ? ([from, to] as const) : undefined;
const select = params.get("select")?.split(",") ?? [];

export function TimelinePart() {
  const [shown, setShown] = useState<GraphShown | null>(null);
  const [selected, setSelected] = useState<string[]>(select);
  return (
    <div className="demo-canvas timeline-demo">
      <div className="timeline-demo-stage">
        <GraphView
          nodes={graph.nodes}
          edges={graph.edges}
          shown={shown && { ...shown, outside }}
          selectedIds={selected}
          onSelect={(id) => setSelected(id ? [id] : [])}
          onSelectMany={(ids) => setSelected(ids)}
          onReady={(api) => {
            window.__gu = { ...window.__gu, graph: api?.graph, sigma: api?.sigma, settled: api?.settled };
          }}
        />
      </div>
      <Timeline nodes={graph.nodes} edges={graph.edges} mode={mode} undated={undated} defaultRange={defaultRange} onShownChange={setShown} />
    </div>
  );
}
