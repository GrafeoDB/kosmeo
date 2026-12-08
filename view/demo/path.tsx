// ?part=path: the candidate looks for the path between selected nodes (U7), side by side for the pick
//   &look=a|b|c        one look alone (the phone); without it, all three in a row
//   &to=<id>           the second selected node, after p01 (default p17: four hops away)
//   &to=t08            a node not connected in the loaded graph
//   &answer=none       the app's answer from its database: not connected at all
import { useEffect, useMemo, useRef, useState } from "react";
import { displayName, findPath, GraphView, type GraphViewApi, type PathResult } from "../src/index.ts";
import { researchGraph } from "../tests/fixtures/research.ts";

const params = new URLSearchParams(location.search);
const graph = researchGraph();
const FROM = "p01";
const to = params.get("to") ?? "p17";
const answer = params.get("answer");
const only = params.get("look");

const LOOKS = {
  a: "A. The path lit, the rest faded",
  b: "B. Rings by hops around the first",
  c: "C. Distance badges on the selected",
} as const;
type Look = keyof typeof LOOKS;

const nameOf = (id: string) => {
  const node = graph.nodes.find((n) => n.id === id);
  return node ? displayName(node) : id;
};

/** The path's edges: one between each consecutive pair, either way round. */
function pathEdges(path: readonly string[]): string[] {
  return path.slice(1).flatMap((id, i) => {
    const edge = graph.edges.find((e) => (e.source === path[i] && e.target === id) || (e.target === path[i] && e.source === id));
    return edge ? [edge.id] : [];
  });
}

/** What the view says about the path, the same words in every look. */
function status(result: PathResult): string {
  if (answer === "none") return `${nameOf(FROM)} and ${nameOf(to)} are not connected`;
  if (result.status !== "connected") return `${nameOf(FROM)} and ${nameOf(to)} are not connected in the loaded graph`;
  return `${result.hops} ${result.hops === 1 ? "hop" : "hops"} from ${nameOf(FROM)} to ${nameOf(to)}`;
}

function PathLook({ look }: { look: Look }) {
  const result = useMemo(() => findPath(graph, [FROM, to])!, []);
  const connected = result.status === "connected" && answer !== "none";
  const match = useMemo(() => (connected ? { nodes: result.path, edges: pathEdges(result.path) } : null), [connected, result]);
  const api = useRef<GraphViewApi | null>(null);
  const view = useRef<HTMLDivElement>(null);
  // Look C: a badge on each selected node, kept on it as the camera moves
  const [badges, setBadges] = useState<{ id: string; x: number; y: number; text: string }[]>([]);
  useEffect(() => {
    if (look !== "c") return;
    let frame = 0;
    const place = () => {
      const at = (id: string, text: string) => {
        // screenOf gives window pixels; the badges sit in the view's box
        const point = api.current?.screenOf(id);
        const box = view.current?.getBoundingClientRect();
        return point && box ? [{ id, x: point.x - box.left, y: point.y - box.top, text }] : [];
      };
      setBadges([...at(FROM, "start"), ...at(to, connected ? `${result.hops} hops` : "no path")]);
      frame = requestAnimationFrame(place);
    };
    frame = requestAnimationFrame(place);
    return () => cancelAnimationFrame(frame);
  }, [look, connected, result]);

  return (
    <section className="path-look" aria-label={LOOKS[look]}>
      <h2 className="path-look-name">{LOOKS[look]}</h2>
      <div className="path-look-view" ref={view}>
        <GraphView
          nodes={graph.nodes}
          edges={graph.edges}
          selectedIds={[FROM, to]}
          match={match}
          layout={look === "b" ? "focus" : "classic"}
          layoutOptions={look === "b" ? { focusRings: "hops", mainNode: graph.nodes.findIndex((n) => n.id === FROM) } : undefined}
          note={status(result)}
          onReady={(ready) => {
            api.current = ready;
          }}
        />
        {badges.map((badge) => (
          <span key={badge.id} className="path-badge" style={{ left: badge.x, top: badge.y }}>
            {badge.text}
          </span>
        ))}
      </div>
    </section>
  );
}

export function PathPart() {
  const looks = only && only in LOOKS ? [only as Look] : (Object.keys(LOOKS) as Look[]);
  return (
    <div className="demo-canvas path-looks">
      {looks.map((look) => (
        <PathLook key={look} look={look} />
      ))}
    </div>
  );
}
