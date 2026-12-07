// shortcut: placeholder that draws plain SVG; the sigma-based view replaces it when the views move here from Grafeo's UI
import init, { Options, runLayout } from "kosmeo";
import { useEffect, useState } from "react";

export interface GraphViewProps {
  nodes: { id: string }[];
  edges: { source: string; target: string }[];
  /** The layout's seed; the same graph and seed give the same picture. */
  seed?: number;
}

/** Lays the graph out with kosmeo's `classic` and draws it as SVG, nodes as circles and edges as lines. */
export function GraphView({ nodes, edges, seed }: GraphViewProps) {
  // The positions with the nodes they were laid out for: until a new graph's own layout is in, nothing is drawn
  const [laid, setLaid] = useState<{ nodes: GraphViewProps["nodes"]; positions: Float32Array } | null>(null);

  useEffect(() => {
    let live = true;
    const index = new Map(nodes.map((node, i) => [node.id, i]));
    const pairs = new Uint32Array(edges.flatMap((edge) => [index.get(edge.source)!, index.get(edge.target)!]));
    (async () => {
      await init();
      const options = new Options();
      try {
        options.preset = "classic";
        if (seed !== undefined) options.seed = seed;
        const result = await runLayout(nodes.length, pairs, options, { frames: false });
        if (live) setLaid({ nodes, positions: result.positions.slice() });
        result.free();
      } finally {
        options.free();
      }
    })().catch(console.error);
    return () => {
      live = false;
    };
  }, [nodes, edges, seed]);

  if (laid?.nodes !== nodes || !nodes.length) return <svg data-testid="graph" />;
  const { positions } = laid;
  const at = new Map(nodes.map((node, i) => [node.id, i]));
  // y points up in layout units; SVG's points down
  const x = (i: number) => positions[2 * i];
  const y = (i: number) => -positions[2 * i + 1];
  const xs = nodes.map((_, i) => x(i));
  const ys = nodes.map((_, i) => y(i));
  const pad = 20;
  const left = Math.min(...xs) - pad;
  const top = Math.min(...ys) - pad;
  const box = `${left} ${top} ${Math.max(...xs) - left + pad} ${Math.max(...ys) - top + pad}`;
  return (
    <svg data-testid="graph" viewBox={box} width="100%" height="100%">
      {edges.map((edge, k) => {
        const a = at.get(edge.source)!;
        const b = at.get(edge.target)!;
        return <line key={k} data-testid="edge" x1={x(a)} y1={y(a)} x2={x(b)} y2={y(b)} stroke="currentColor" strokeOpacity={0.4} />;
      })}
      {nodes.map((node, i) => (
        <circle key={node.id} data-testid="node" cx={x(i)} cy={y(i)} r={6} fill="currentColor" />
      ))}
    </svg>
  );
}
