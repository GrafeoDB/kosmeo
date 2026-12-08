# kosmeo-view

React views for [kosmeo](https://kosmeo.dev)'s graph layouts: the graph is laid out by the kosmeo engine and drawn by these views, in 2D, 2.5D and 3D, with pan, zoom, drag, a legend and keyboard use.

```sh
npm install kosmeo-view kosmeo react react-dom   # npm
npx jsr add @kosmeo/view                         # JSR
```

```tsx
import { GraphView } from "kosmeo-view";
import "kosmeo-view/style.css";

// Outside the component: the view lays out again whenever it gets new node or edge arrays
const nodes = [{ id: "a" }, { id: "b" }, { id: "c" }];
const edges = [
  { source: "a", target: "b" },
  { source: "b", target: "c" },
];

export function App() {
  // The view fills its container, which needs a height
  return (
    <div style={{ height: 480 }}>
      <GraphView nodes={nodes} edges={edges} />
    </div>
  );
}
```

Labels colour nodes by type and properties caption them: `{ id: "a", labels: ["Person"], properties: { name: "Ada" } }`. An edge may carry an `id`, a `type` and `properties` too. Without an `id` an edge is named by its ends and its place in the list, so give `id` when edges carry a selection or other state. `fromGraphology(graph)` builds both arrays from a graphology graph.

## Styles

The views need their stylesheet, loaded once per page.

- **npm**: import the file, with a bundler that handles CSS: `import "kosmeo-view/style.css";`.
- **JSR** serves modules only, so the stylesheet comes as one: call `injectStyles()` once, before the first view draws.

```ts
import { injectStyles } from "@kosmeo/view/styles";

// First in the page's head, so the page's own styles win; pass { nonce } when a Content Security Policy asks one
injectStyles();
```

`kosmeo-view/styles` is on npm too. Its `STYLES` holds the same CSS as a string, for a page that places it itself (a shadow root, a server-rendered head). A view whose container has no height shows a note saying so, and waits.

kosmeo-view versions move in step with kosmeo: kosmeo-view 0.3 draws what kosmeo 0.3 returns.

## Licence

Apache-2.0, as kosmeo.
