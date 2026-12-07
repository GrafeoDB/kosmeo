// Types `kosmeo/cytoscape` and `kosmeo/reactflow` against the libraries' own types: a layout call each as their docs
// write it, on Cytoscape's and React Flow's real types. Run after the engine build and npm ci:
// npx tsc -p scripts/adapter-types
import cytoscape from "cytoscape";
import type { Edge, Node } from "@xyflow/react";
import kosmeo, { type KosmeoLayoutOptions } from "kosmeo/cytoscape";
import { layoutReactFlow } from "kosmeo/reactflow";

cytoscape.use(kosmeo);
const cy = cytoscape({ headless: true });
// Annotated, as the docs show: it checks kosmeo's keys and passes Cytoscape's union of layout options
const options: KosmeoLayoutOptions = { name: "kosmeo", preset: "classic", animate: true, seed: 7 };
cy.layout(options).run();

declare const nodes: Node<{ label: string }>[];
declare const edges: Edge[];
const placed = await layoutReactFlow(nodes, edges, { preset: "layered" });
// A plain number[] where plain JS takes one, as the setters do
await layoutReactFlow(nodes, edges, { preset: "classic", size: nodes.map(() => 10) });
const label: string = placed[0].data.label;
const x: number = placed[0].position.x;
export { label, x };
