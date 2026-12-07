# kosmeo-view

React views for [kosmeo](https://kosmeo.dev)'s graph layouts: the graph is laid out by the kosmeo engine and drawn by these views.

> Early: 0.3.0 is the first release. The views move here from Grafeo's UI during 0.3.0; until then the package holds a placeholder `GraphView`.

```sh
npm install kosmeo-view kosmeo react react-dom
```

```tsx
import { GraphView } from "kosmeo-view";

<GraphView
  nodes={[{ id: "a" }, { id: "b" }, { id: "c" }]}
  edges={[
    { source: "a", target: "b" },
    { source: "b", target: "c" },
  ]}
  seed={7}
/>;
```

kosmeo-view versions move in step with kosmeo: kosmeo-view 0.3 draws what kosmeo 0.3 returns.

## Licence

Apache-2.0, as kosmeo.
