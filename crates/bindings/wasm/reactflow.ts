// `kosmeo/reactflow`: React Flow's nodes and edges in, the nodes with `position` set out, for the slot React Flow's
// layouting guide gives Dagre and ELK. No dependency and no React: the package ships it as reactflow.js, this file
// with its types stripped, beside reactflow.d.ts.
import { layoutBoxes } from "./boxes.js";

interface FlowNode {
  id: string;
  measured?: { width?: number; height?: number };
}
interface FlowEdge {
  source: string;
  target: string;
}

/**
 * `nodes` with `position` set to each one's top-left corner, laid out with `edges`. A node's size is its
 * `measured.width` and `measured.height`; a node not measured yet is drawn at the default radius. `options` go to the
 * engine's Options, but `engine`, an entry module to run (`kosmeo` unless given) or Options' own engine name.
 */
export async function layoutReactFlow<N extends FlowNode>(
  nodes: N[],
  edges: FlowEdge[],
  options: Record<string, unknown> = {},
): Promise<(N & { position: { x: number; y: number } })[]> {
  const index = new Map(nodes.map((n, i) => [n.id, i]));
  const pairs: number[] = [];
  for (const { source, target } of edges) {
    const s = index.get(source);
    const t = index.get(target);
    if (s === undefined || t === undefined) throw new RangeError(`edge ${source} to ${target} names a node not in \`nodes\``);
    pairs.push(s, t);
  }
  const radius = (options.tuning as { defaultRadius?: number } | undefined)?.defaultRadius ?? 7;
  const boxes = nodes.map(({ measured }) =>
    measured?.width && measured?.height
      ? { width: measured.width, height: measured.height }
      : { width: 2 * radius, height: 2 * radius },
  );
  const centres = await layoutBoxes(boxes, pairs, options);
  return nodes.map((node, i) => {
    const { width, height } = boxes[i];
    return { ...node, position: { x: centres[2 * i] - width / 2, y: centres[2 * i + 1] - height / 2 } };
  });
}
