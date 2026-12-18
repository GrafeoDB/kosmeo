# kosmeo-view

React views for [kosmeo](https://kosmeo.dev)'s graph layouts: the graph is laid out by the kosmeo engine and drawn by these views, in 2D, 2.5D and 3D, with pan, zoom, drag, a legend and keyboard use.

```sh
npm install kosmeo-view    # npm
npx jsr add @kosmeo/view   # JSR
```

It needs React 19 (`react` and `react-dom`); npm installs the kosmeo engine with it.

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

## Colours

The views draw in kosmeo's colours by default. `ThemeProvider` sets the theme (dark or light; `ThemeSwitch` keeps the reader's choice) and a `preset` for both sides: one of the kit's presets by name, or an app's own.

```tsx
import { ThemeProvider, ThemeSwitch } from "kosmeo-view";

<ThemeProvider preset="high-contrast">
  <ThemeSwitch />
  <GraphView nodes={nodes} edges={edges} />
</ThemeProvider>;
```

- **The presets**: `kosmeo` (the default), `neutral` (low-chroma greys with one accent, to sit inside another product), `high-contrast` (text at 7:1 and marks at 3:1 against the background, in both themes), `colour-blind` (category colours that stay apart under the common colour deficiencies) and `print` (black on white, categories told apart by shade).
- **An app's own**: an object with `light` and `dark` sides, each any of the palette's fields (`data` for the 8 category colours, `background`, `edge`, ...) and `tokens` for the DOM. What it leaves out is kosmeo's (`resolvePreset` gives the full preset).
- **Where it applies**: the canvases draw with the preset's palette, and its tokens are set as `--gu-*` custom properties on the kit's root, so nodes and legend swatches always agree. The page's own CSS is left alone.
- **Categories in an app's own parts**: under a `CategoryProvider`, the views and an app's tables or chips share one set of category colours. `useOptionalCategories()` reads it where a provider may be missing (null without one), and `useAssignFrom(data)` feeds a result's categories in before the part paints, so its chips have their colours with no view mounted.
- **Next**: a `PresetPicker` an app may place, and `print`'s node shapes per category (circle, square, triangle, diamond) in 2D and 3D.

## Paths between selected nodes

Select nodes one by one (a click, then Shift+click or Shift+Enter) and the view lights the shortest path through them in selection order and fades the rest. Each selected node gets a badge ("start" on the first, its leg's hops on the others), the note gives the hops, and P and Shift+P walk the path. A box selection draws no path. `directed` follows relationships from source to target only; the default counts a hop either way. The path draws in 2D and 2.5D; in 3D the stage says it shows in the 2D view.

The path is found in the graph the view holds. `onFindPath` lets the app ask its database for the full path instead: the note then offers "Find in the database", and the view calls it only when that is pressed.

```tsx
import { GraphView, mergeGraph, type FindPathRequest } from "kosmeo-view";

const [graph, setGraph] = useState({ nodes, edges });
const [selected, setSelected] = useState<string[]>([]);

async function onFindPath({ ids, directed, signal }: FindPathRequest) {
  // The app's own query: one leg per consecutive pair of ids, its nodes and edges, or null where the two are not connected
  const legs = await shortestPaths(ids, { directed, signal });
  setGraph((now) => legs.reduce((merged, leg) => (leg ? mergeGraph(merged, leg) : merged), now));
  return { legs };
}

<GraphView {...graph} selectedIds={selected} onSelect={(id) => setSelected(id ? [id] : [])} onSelectMany={(ids) => setSelected(ids)} onFindPath={onFindPath} />;
```

The request's `signal` aborts when the selection changes, the graph drops a selected node, or the view unmounts. A rejected promise shows in the note.

## A timeline over a date property

`shown` on a view says which nodes and edges are in: id sets or tests, with `outside: "fade"` (the default) or `"hide"` for the rest. Nothing is laid out again, and the path between selected nodes searches only what is shown. `Timeline` is one thing that drives it: a histogram of a date property under the stage, a range with two handles over it, and Play, which steps the range a bin at a time.

```tsx
import { GraphView, Timeline, type GraphShown } from "kosmeo-view";

const [shown, setShown] = useState<GraphShown | null>(null);

<GraphView nodes={nodes} edges={edges} shown={shown} />
<Timeline nodes={nodes} edges={edges} onShownChange={setShown} />
```

- **The property**: `property="auto"` (the default) takes the one property whose values are at least 90% `Date`s or ISO 8601 dates; numbers never qualify, and `onPropertyChange` says which it took. A named `property` also reads numbers as epoch milliseconds, and `timeOf(item)` reads any value the app knows.
- **The range**: `mode="window"` (the default) keeps its width as it moves; `"cumulative"` runs from the start up to one handle. `range` with `onRangeChange` controls it, `defaultRange` only starts it. Bins are days, months or years, from the span of the dates.
- **Undated items** stay shown; `undated="hide"` hides them. An undated edge shows when both its ends do.
- **Keyboard**: the handles are sliders that say their dates. The arrow keys move the focused handle a bin, up to the other one, Home and End take it to its end, and Shift with an arrow moves the whole range. The count of shown nodes is a live region.

## Nodes at their location

`positionOf` on `GraphStage`, `GraphView` or `GraphView3D` says where a node is. Nodes with a location are drawn there, on a map in 2D and on a globe in 3D, and the other nodes are laid out around them:

```tsx
import { GraphStage, locationOf } from "kosmeo-view";

<GraphStage nodes={nodes} edges={edges} dimension={dimension} onDimensionChange={setDimension} positionOf={locationOf} />;
```

- **Where it reads**: `locationOf` takes the first property that is a point as Grafeo writes it, `{ "$point": { "crs": "wgs-84", "longitude": 4.9041, "latitude": 52.3676 } }`. For one property of several, pass `(node) => pointOf(node.properties.home)`; for an app's own fields, return `{ crs: "wgs-84", longitude, latitude }`, or null for a node without a location. A longitude outside -180 to 180 or a latitude outside -90 to 90 counts as no location. It is read with a new result, and when the prop comes or goes.
- **The map** is Equal Earth, which keeps areas, with its outline and a grid that gets finer as you zoom in. It is centred on the nodes when they lie within half the Earth, also across the 180th meridian, and on Greenwich otherwise: then a relationship across the 180th meridian runs across the whole map, and the globe shows it short.
- **The globe** starts above most of the nodes. Relationships go over the ground, heights are to scale, and a node on the far side is faint and takes no pointer; Home and End, or turning the view, bring it to the front.
- **Located nodes stay where they are**: a drag on one moves the map. Nodes at one place open into a small spiral around it, and `PropertyList` and the details cards show the exact coordinates.
- **The layout** of the other nodes is `classic`, whatever `layout` says, and `hide` and `viewBox` are not read.
- **An app's own plane or space**: points with `crs: "cartesian"` or `"cartesian-3d"` are drawn at their x, y and z, without a map. In a graph with both kinds, the kind most nodes have is drawn and a note says how many nodes are in the other (`notes.elsewhere`).

## Types on a lower layer

`hide` on `GraphView` draws types on a lower layer, faint under the rest (2.5D); on `GraphView3D` they go behind. `"auto"` lets kosmeo pick one type, and a choice names one or several of each kind:

```tsx
<GraphView nodes={nodes} edges={edges} layout="classic" hide={{ node: ["City", "Place"], edge: "NEAR" }} />
```

`onHideResult` says which types were hidden. The legend marks each one, and with `onHideChange` it can bring one back on its own.

## Keyboard

The canvas is one Tab stop, in 2D and in 3D, with the same keys. Each step rings the node, shows its name and says it to a screen reader.

| Key                 | Does                                                                         |
| ------------------- | ---------------------------------------------------------------------------- |
| Arrow keys          | Step to the nearest node that way; the first one starts on the selected node |
| Home, End           | Go to the first and the last node                                            |
| Enter               | Select the node                                                              |
| Escape              | Clear the cursor                                                             |
| R, Shift+R          | 2D: step through the node's relationships                                    |
| P, Shift+P          | 2D: step along a lit path                                                    |
| Shift with an arrow | 3D: turn the view                                                            |
| +, -, 0             | 3D: zoom and fit                                                             |

In 3D the node under the mouse says its name too, at any size and with the captions off.

## How a layout ran

`meter` on `GraphView` and `GraphView3D` adds one line at the stage's foot, such as `classic · GPU · 412 ms`: the preset that drew the graph, the device, and the time from the call to the graph on screen. It ends in "stopped early" when a limit cut the run short. `notes.meter` writes the line in an app's own words, and `drawing().run` from `onReady` has the same facts without it, with the reason for the device.

## Positions in a viewBox

With `layout="given"` and a `viewBox`, the graph draws in an app's own coordinates, as an SVG with that `viewBox` does. The box shrinks, its aspect kept, where a float or a caption needs the room. `viewBoxFrame(stage, viewBox, floats, captions)` gives the scale and the corner the view will use, for an app that draws its own first frame under it.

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

kosmeo-view versions move in step with kosmeo: kosmeo-view 0.4 draws what kosmeo 0.4 returns.

## Licence

Apache-2.0, as kosmeo.
