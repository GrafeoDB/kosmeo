// `kosmeo/cytoscape`: a Cytoscape.js layout extension, registered with `cytoscape.use(kosmeo)` and run with
// `cy.layout({ name: "kosmeo", preset: "classic" }).run()`. No dependency: the package ships it as cytoscape.js, this
// file with its types stripped, beside cytoscape.d.ts. Cytoscape's own layout options (fit, padding, animate, ...)
// are handled by Cytoscape's `layoutPositions`; every other option goes to the engine.
import { layoutBoxes } from "./boxes.js";

// The parts of Cytoscape's API this uses
interface Node {
  id(): string;
  isParent(): boolean;
  layoutDimensions(options: unknown): { w: number; h: number };
}
interface Edge {
  source(): Node;
  target(): Node;
}
interface Collection {
  nodes(): { filter(fn: (n: Node) => boolean): Node[] & { layoutPositions(layout: unknown, options: unknown, fn: (n: Node) => unknown): void } };
  edges(): Edge[];
}

// Cytoscape's own, with its defaults as cytoscape.js-fcose has them; `error` is this extension's
const DEFAULTS = {
  fit: true,
  padding: 30,
  animate: false,
  animationDuration: 500,
  animationEasing: undefined,
  animateFilter: () => true,
  nodeDimensionsIncludeLabels: false,
  spacingFactor: undefined,
  transform: (_node: Node, position: unknown) => position,
  zoom: undefined,
  pan: undefined,
  ready: () => {},
  stop: () => {},
  error: undefined as ((error: unknown) => void) | undefined,
};
const OURS = new Set([...Object.keys(DEFAULTS), "name", "cy", "eles"]);

function KosmeoLayout(this: { options: Record<string, any> }, options: Record<string, unknown>) {
  this.options = { ...DEFAULTS, ...options };
}

KosmeoLayout.prototype.run = function run(this: { options: Record<string, any> }) {
  const layout = this;
  const options = this.options;
  const eles = options.eles as Collection;
  const nodes = eles.nodes().filter((n) => !n.isParent());
  const index = new Map(nodes.map((n, i) => [n.id(), i]));
  const edges: number[] = [];
  for (const edge of eles.edges()) {
    const s = index.get(edge.source().id());
    const t = index.get(edge.target().id());
    if (s !== undefined && t !== undefined) edges.push(s, t);
  }
  const boxes = nodes.map((n) => {
    const { w, h } = n.layoutDimensions(options);
    return { width: w, height: h };
  });
  const engine = Object.fromEntries(Object.entries(options).filter(([key]) => !OURS.has(key)));
  // A throw while the positions are applied goes to `error` as the engine's refusals do
  layoutBoxes(boxes, edges, engine)
    .then((centres) => nodes.layoutPositions(layout, options, (n) => {
      const i = index.get(n.id())!;
      return { x: centres[2 * i], y: centres[2 * i + 1] };
    }))
    .catch((error) => {
      if (options.error) options.error(error);
      else throw error;
    });
  return this;
};

/** Registers the `kosmeo` layout with `cytoscape`: `cytoscape.use(kosmeo)`. */
export default function register(cytoscape: (type: string, name: string, extension: unknown) => unknown): void {
  cytoscape("layout", "kosmeo", KosmeoLayout);
}
