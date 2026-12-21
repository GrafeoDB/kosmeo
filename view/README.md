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
- **`print`'s shapes**: under `print` the 8 category slots draw as a circle, square, triangle and diamond, each in two shades, so no two categories look alike in greyscale. A label style's `shape` wins over the preset's; the legend's swatches and the details card show the shape, and 3D keeps its spheres.
- **A preset picker**: `PresetPicker` is a labelled list of the kit's five presets and an app's own, each with its category colours (in `print`'s shapes). It is controlled and never shown by the kit on its own: `<PresetPicker value={preset} onChange={setPreset} presets={{ grafeo: grafeoPreset }} />`, with the same preset given to `ThemeProvider`. Its label and the presets' names are in the kit's texts (`notes.presetLabel`, `notes.presetName`), for an app that translates them.
- **The select under it**: `Select`, which `PresetPicker` is built on, is exported for an app's own forms: `options` (each a `value`, a `label` and an optional `detail`, a muted line under its name in the list), `value`, `onChange`, `placeholder`, `size` and `disabled`. Inside a UI SDK `Field` it needs no `label`: the field's label names it and its description describes it; elsewhere give `label` or `aria-label`.

```tsx
import { Field, FieldLabel } from "@ui-sdk/react/field";
import { Select } from "kosmeo-view";

const roles = [{ value: "reader", label: "Reader", detail: "Reads the databases it is given" }];

<Field>
  <FieldLabel>Role</FieldLabel>
  <Select options={roles} value={role} onChange={setRole} placeholder="Pick a role" />
</Field>;
```

## Paths between selected nodes

Select nodes one by one (a click, then Shift+click, Ctrl+click (Cmd+click on macOS) or Shift+Enter) and the view lights the shortest path through them in selection order and fades the rest. Each selected node gets a badge ("start" on the first, its leg's hops on the others), the note gives the hops, and P and Shift+P walk the path. A box or lasso selection draws no path. `directed` follows relationships from source to target only; the default counts a hop either way. The path draws in 2D, 2.5D and 3D from one search, so a selection lights the same nodes and relationships in each; `GraphView3D` takes `selectedIds`, `onSelectMany`, `directed` and `onFindPath` as `GraphView` does. Box and lasso select stay 2D.

The path is found in the graph the view holds. `onFindPath` lets the app ask its database for the full path instead: the note then offers "Find in the database", and the view calls it only when that is pressed.

```tsx
import { GraphView, mergeGraph, type FindPathRequest } from "kosmeo-view";

const [graph, setGraph] = useState({ nodes, edges });
const [selected, setSelected] = useState<string[]>([]);

async function onFindPath({ ids, directed, signal }: FindPathRequest) {
  // The app's own query: one leg per consecutive pair of ids, its nodes and edges, or null where the two are not connected
  const legs = await shortestPaths(ids, { directed, signal });
  setGraph((now) => legs.reduce<typeof now>((merged, leg) => (leg ? mergeGraph(merged, leg) : merged), now));
  return { legs };
}

<GraphView {...graph} selectedIds={selected} onSelect={(id) => setSelected(id ? [id] : [])} onSelectMany={(ids) => setSelected(ids)} onFindPath={onFindPath} />;
```

The request's `signal` aborts when the selection changes, the graph drops a selected node, or the view unmounts. A rejected promise shows in the note.

## Selecting several nodes

With `onSelectMany`, the 2D view shows a Box select and a Lasso select toggle on the stage. Box select makes a drag on the stage draw a rectangle (Shift+drag does it without the toggle); Lasso select makes it draw a free path, and selects the nodes inside it by the even-odd rule. Escape cancels a lasso under way. Without a drag, a click selects one node and Shift+click, Ctrl+click (Cmd+click on macOS) or Shift+Enter adds one or takes it out.

```tsx
const [selected, setSelected] = useState<string[]>([]);
const [relationships, setRelationships] = useState<(string | [string, string])[]>([]);

<GraphView
  nodes={nodes}
  edges={edges}
  selectedIds={selected}
  onSelect={(id) => setSelected(id ? [id] : [])}
  onSelectMany={(ids, by, edges) => {
    setSelected(ids);
    setRelationships(edges);
  }}
/>;
```

- **What it reports**: the selected ids; `by`, which is "click" for nodes picked one by one, "box" or "lasso"; and the relationships drawn between them (both ends selected, neither hidden), each as its `id`, or `[source, target]` for an edge given without one.
- **The mode**: `selectionMode` (`"click"`, `"box"` or `"lasso"`) with `onSelectionModeChange` puts the toggles under the app's control; left undefined, the view keeps its own.
- **An app's own lasso**: `nodesInPolygon(positions, polygon)` gives the ids inside a path of points, by the same rule.

## A card for a node

`NodePopover` is a small card for a clicked node, at the point `onContextMenu` gives (or, with `sheet`, along the bottom, as on a phone): its labels, up to 6 properties and the actions an app gives, each shown only when its handler is given.

```tsx
<NodePopover
  node={node}
  anchor={point}
  pinned={pinned.has(node.id)}
  onFocusNode={(id) => showNeighbours(id)}
  onPin={(id) => pin(id)}
  onUnpin={() => unpin(node.id)}
  onRemove={(id) => removeFromView(id)}
  returnFocus={() => api.focusTarget()}
  onClose={() => setNode(null)}
/>
```

- **The actions**: `onExpand` ("Expand neighbours"), `onFocusNode` ("Show neighbours only"), `onOpenProperties` ("Properties"), `onPin` ("Pin", while not `pinned`), `onUnpin` ("Unpin", while `pinned`) and `onRemove` ("Remove from view", from the view and not the database). `onFocusNode`, `onPin` and `onRemove` are called with the node's id.
- **Its texts**: the buttons read the kit's texts (`notes.popoverExpand` and the rest), which its `notes` sets for an app that translates them.

## Search

`highlight` keeps the nodes whose name, a label or a property value contains the text lit and dims the rest. The camera frames the matches each time they change, zooming in up to 4 times past the fit for a few close ones (at once under reduced motion); a pan or zoom after that is left alone until the matches change.

```tsx
const [matches, setMatches] = useState<string[]>([]);
const [at, setAt] = useState<number | undefined>();

<GraphView nodes={nodes} edges={edges} highlight={text} highlightIndex={at} onHighlightMatches={setMatches} />;
// A "next match" button: onClick={() => setAt((now) => (now ?? -1) + 1)}
```

- **The matches**: `onHighlightMatches` gives their ids in the order of `nodes`, without hidden ones, each time they change.
- **One at a time**: `highlightIndex` picks a match by its place among them (past either end it wraps); the view centres it and says its name and place to a screen reader (`notes.highlightMatch`, "Ines Moreau, 2 of 5").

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

- **Where it reads**: `locationOf` takes the first property that is a point as Grafeo writes it, `{ "$point": { "crs": "wgs-84", "longitude": 4.9041, "latitude": 52.3676 } }` (Grafeo 0.6.4 marks this tag experimental, so its names may change in a later 0.6.x; the kit reads it in `pointOf` alone). It reads what Grafeo reads as a point and nothing else: `$point` as the object's only key, holding one system's coordinates, with a `crs` name in any case or an `srid` (4326, 4979, 7203, 9157). For one property of several, pass `(node) => pointOf(node.properties.home)`; for an app's own fields, return `{ crs: "wgs-84", longitude, latitude }`, or null for a node without a location. A longitude outside -180 to 180 or a latitude outside -90 to 90 counts as no location. It is read with a new result, and when the prop comes or goes.
- **The map** is Equal Earth, which keeps areas, with its outline and a grid that gets finer as you zoom in. It is centred on the nodes when they lie within half the Earth, also across the 180th meridian, and on Greenwich otherwise: then a relationship across the 180th meridian runs across the whole map, and the globe shows it short.
- **The globe** starts above most of the nodes. Relationships go over the ground, heights are to scale, and a node on the far side is faint and takes no pointer; Home and End, or turning the view, bring it to the front.
- **Located nodes stay where they are**: a drag on one moves the map. Nodes at one place open into a small spiral around it, and `PropertyList` and the details cards show the exact coordinates, as `pointText(point)` writes them (`52.3676, 4.9041`) for an app's own parts.
- **The layout** of the other nodes is the view's `layout` where it holds located nodes still: `classic`, `multilevel` and `stress`, in 2D and 3D. Any other layout draws them with `classic`, and a note says so (`notes.locatedLayout`); `hide` and `viewBox` are not read. `GraphStage` offers no 2.5D and no hide menu while located nodes are drawn.
- **An app's own plane or space**: points with `crs: "cartesian"` or `"cartesian-3d"` are drawn at their x, y and z, without a map. In a graph with both kinds, the kind most nodes have is drawn and a note says how many nodes are in the other (`notes.elsewhere`).

## Types on a lower layer

`hide` on `GraphView` draws types on a lower layer, faint under the rest (2.5D); on `GraphView3D` they go behind. `"auto"` lets kosmeo pick one type, and a choice names one or several of each kind:

```tsx
<GraphView nodes={nodes} edges={edges} layout="classic" hide={{ node: ["City", "Place"], edge: "NEAR" }} />
```

`onHideResult` says which types were hidden. The legend marks each one, and with `onHideChange` it can bring one back on its own.

## Captions and the fit

`showLabels` with `onShowLabelsChange` puts a Labels switch in the view's tools, in 2D and in 3D, with the captions on by default; in 2D, with them off, only the hovered, selected and cursor node keep their caption. In 3D, `showEdges` with `onShowEdgesChange` adds an Edges switch. The API `onReady` hands out has `fit()`, in both, which frames every node shown as the Fit button does: eased, or at once under reduced motion.

```tsx
const [labels, setLabels] = useState(true);
const api = useRef<GraphViewApi | null>(null);

<GraphView nodes={nodes} edges={edges} showLabels={labels} onShowLabelsChange={setLabels} onReady={(view) => (api.current = view)} />;
// A "Fit" shortcut: api.current?.fit()
```

## Keyboard

The canvas is one Tab stop, in 2D and in 3D, with the same keys. Each step rings the node, shows its name and says it to a screen reader.

A press on the graph out of a text field or an editor (anything `isEditableTarget` counts, CodeMirror's editor among them) takes focus to the canvas, so an app's one-key shortcuts stop typing there. Focus from a press shows no ring and no cursor until a key the canvas takes; out of anything else the view moves no focus itself. For an app's own shortcuts, `isEditableTarget(event.target)` says whether the key belongs to a field, a menu or a dialog.

| Key                 | Does                                                                         |
| ------------------- | ---------------------------------------------------------------------------- |
| Arrow keys          | Step to the nearest node that way; the first one starts on the selected node |
| Home, End           | Go to the first and the last node                                            |
| Enter               | Select the node                                                              |
| Shift+Enter         | Add the node to the selection, or take it out (with `onSelectMany`)          |
| Escape              | Clear the cursor                                                             |
| R, Shift+R          | 2D: step through the node's relationships                                    |
| P, Shift+P          | Step along a lit path                                                        |
| Shift with an arrow | 3D: turn the view                                                            |
| +, -, 0             | 3D: zoom and fit                                                             |

In 3D the node under the mouse says its name too, at any size and with the captions off.

## How a layout ran

`meter` on `GraphView` and `GraphView3D` adds one line at the stage's foot, such as `classic · GPU · 412 ms`: the preset that drew the graph, the device, and the time from the call to the graph on screen. It ends in "stopped early" when a limit cut the run short. `notes.meter` writes the line in an app's own words, and `drawing().run` from `onReady` has the same facts without it, with the reason for the device.

## Positions in a viewBox

With `layout="given"` and a `viewBox`, the graph draws in an app's own coordinates, as an SVG with that `viewBox` does. The box shrinks, its aspect kept, where a float or a caption needs the room. `viewBoxFrame(stage, viewBox, floats, captions)` gives the scale and the corner the view will use, for an app that draws its own first frame under it.

## A page without a graph

`kosmeo-view/parts` holds what a page needs when it shows no graph: graph data and names, point values (`pointOf`, `pointText`, `locationOf`), `ThemeProvider` and the presets, `CategoryProvider` and the label colours and styles, `LabelChip`, `PropertyList`, and the page parts (`Button`, `Tooltip`, `Select`, `Menu`, `AnchoredCard`, `ViewNote`). It loads no graphology, Sigma or three.js; the root exports the same names.

```ts
import { CategoryProvider, LabelChip, ThemeProvider } from "kosmeo-view/parts";
import "kosmeo-view/style.css";
```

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

## The engine in an app's build

The views lay out with the `kosmeo` package npm installs beside them, in a web worker that imports it by name. The app's bundler builds that worker from `new Worker(new URL(..., import.meta.url))`, so the worker and the page share one `kosmeo_bg.wasm`, always of the same version.

- **Vite** (its dev server included) and **webpack 5** build it with nothing to configure.
- **Without a bundler** (an import map), browsers don't apply the import map inside a worker, so the views lay out on the page's main thread instead, in slices of a few milliseconds.

kosmeo's plain-JavaScript build (about 2.5 MB) is for a page that refuses WebAssembly, under a Content Security Policy without `'wasm-unsafe-eval'` or in a browser without it. It is in an app's build only when the app imports it, once, anywhere:

```ts
import "kosmeo-view/js-engine";
```

A page that runs WebAssembly never fetches it. Without the import, a page that refuses WebAssembly gets a note that names the import: in 2D over the graph drawn on a circle, in 3D in place of the graph.

kosmeo-view versions move in step with kosmeo: kosmeo-view 0.4 draws what kosmeo 0.4 returns.

## Licence

Apache-2.0, as kosmeo.
