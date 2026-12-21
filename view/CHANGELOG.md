# Changelog

All notable changes to kosmeo-view, React views for kosmeo's graph layouts.

## [0.4.1] - 2026-12-21

Place-by-location release: nodes with a point property can be drawn on a map or a globe, and a 2D multi-selection takes a lasso and reports its relationships. Before upgrading: `highlight` now moves the camera to its matches, `onSelectMany`'s `by` can be "lasso", and a page that refuses WebAssembly lays out only with `import "kosmeo-view/js-engine"`. The kit asks for kosmeo `~0.4.1`, whose `kosmeo` layouts of graphs from 300 nodes are new.

### Added

- **Nodes can be drawn at their location**: `positionOf` on `GraphStage`, `GraphView` and `GraphView3D` puts them on an Equal Earth map in 2D and on a globe in 3D, with the other nodes laid out around them. `locationOf` and `pointOf` read Grafeo's point values, the `$point` tag that Grafeo 0.6.4 marks experimental, so its names may change in a later 0.6.x.
- **Points read as coordinates**: `PropertyList` and the details cards show a `$point` value as `52.3676, 4.9041` instead of JSON.
- **`DimensionSwitch` takes `dimensions`**: the settings it offers, all three by default. `GraphStage` offers 2D and 3D, and no hide menu, while located nodes are drawn.
- **Lasso select in 2D**: with `onSelectMany`, a Lasso select toggle beside Box select makes a drag draw a free path and selects the nodes inside it; `selectionMode="lasso"` sets it from the app. Escape cancels a path under way, and `nodesInPolygon` gives an app's own lasso the same rule.
- **A multi-selection reports its relationships**: `onSelectMany` gets a third argument, the relationships drawn between the selected nodes, each as its `id` or `[source, target]`, for a box, a lasso and nodes picked one by one.
- **Ctrl+click and Cmd+click add to a selection**: in 2D, as Shift+click does; Cmd+click on macOS, Ctrl+click elsewhere.
- **A search steps through its matches**: `highlightIndex` centres one match of `highlight` and says its name and place to a screen reader (`notes.highlightMatch`), and `onHighlightMatches` gives the matches' ids each time they change.
- **The layout around located nodes is the view's own**: `classic`, `multilevel` and `stress`, in 2D and 3D, lay out the other nodes with the located ones held still (`stress` and 2D `multilevel` through kosmeo 0.4.1's pins). Any other layout draws them with `classic`, and a note says so (`notes.locatedLayout`).
- **`pointText` is exported**: from the package root, beside `pointOf` and `locationOf`, so an app's own parts write a point as the details cards do (`52.3676, 4.9041`).
- **The path draws in 3D**: `GraphView3D` takes `selectedIds`, `onSelectMany`, `directed` and `onFindPath` as `GraphView` does, and Shift+click, Ctrl+click (Cmd+click on macOS) and Shift+Enter add a node. The path between nodes picked one by one is lit there with its badges, its note and P and Shift+P, and `GraphStage` draws it in place of its note.
- **`PresetPicker`**: a labelled list of the kit's five presets and an app's own (`presets`), each with its 8 category colours, built on UI SDK's select. It is controlled (`value`, `onChange`), and its label and the presets' names are `notes.presetLabel` and `notes.presetName`.
- **`Select` is exported**: the kit's styled select, which `PresetPicker` is built on, comes from the package root with `SelectProps` and `SelectOption`. Without `label` it takes its name from a UI SDK `Field` or `aria-label`, and it takes `disabled`, `id`, `aria-invalid`, `aria-describedby`, `autoFocus` and an option's `detail`, a muted line under its name in the list.
- **`print` draws four shapes**: its 8 category slots are a circle, square, triangle and diamond in two shades each, in 2D, in the legend's swatches and on the details card; 3D keeps its spheres. A label style's `shape` still wins, and the style popover offers Triangle.
- **`NodePopover` offers more actions**: `onFocusNode` ("Show neighbours only"), `onPin` ("Pin", on a node not pinned) and `onRemove` ("Remove from view"), each called with the node's id and shown only when given. Its buttons' texts are in the kit's texts (`notes.popoverExpand` and the rest), through its new `notes`.
- **The 2D view fits on request and turns its captions off**: `GraphViewApi.fit()` frames the shown nodes as the Fit button does, and `showLabels` with `onShowLabelsChange` work as in 3D, a Labels switch in the tools and the captions on by default. With them off, only the hovered, selected and cursor node keep their caption.
- **`kosmeo-view/parts` loads no graph library**: a new entry with the kit's parts for a page that shows no graph (data and names, point values, themes and presets, label colours and styles, `PropertyList`, the page primitives), without graphology, Sigma or three.js. The root exports the same names; a page on the root still loads graphology (about 105 KB unminified).

### Changed

- **kosmeo's plain-JS build is opt-in**: an app whose pages may refuse WebAssembly adds `import "kosmeo-view/js-engine";` once; without it such a page shows a note that names the import instead of a layout. An app's build without it is about 5 MB smaller (Grafeo's Studio: 10.2 MB to 3.9 MB, with the fix for the second `kosmeo_bg.wasm`).
- **`highlight` moves the camera to its matches**: the view frames them each time they change, zooming in up to 4 times past the fit, at once under reduced motion. The camera stayed where it was before; a pan or zoom after the frame is kept until the matches change.
- **`onSelectMany`'s `by` can be "lasso"**: as can `selectionMode` and `onSelectionModeChange`'s mode. Code that handles only "box" and "click" needs a case for it.
- **A press on the graph takes focus out of a text field**: in 2D and 3D, a press on the stage while a text field, `select` or editor has focus (anything `isEditableTarget` counts, CodeMirror among them) moves focus to the graph, so an app's one-key shortcuts stop typing there. That focus shows no ring and no keyboard cursor until a key the graph takes; out of anything else a press moves focus as before.

### Deprecated

- **`notes.pathIn3d`**: unused now that the path draws in 3D. It stays in `ViewNotes` so an app's notes still type-check, and goes in 0.5.0.

### Fixed

- **An app's build holds one `kosmeo_bg.wasm`**: the views' worker imports the app's installed `kosmeo`, which the app's bundler builds into it, so it runs the main thread's version. The kit carried a copy of its own before, 1.2 MB more and possibly another version.
- **A dense graph is framed the same on every load**: the fit after a layout read the nodes' sizes shrunk by the density on some loads and whole on others, so the camera landed up to a pixel apart; it now always frames their whole sizes.
- **A diamond at the density's floor is as large as a circle there**: a graph shrunk to the 3 px floor drew diamonds smaller than its circles; diamonds and `print`'s triangles now take the circle's size.
- **Menus keep the active preset's colours**: `MenuPopup` opens in the body, away from the kit's root, and drew with `kosmeo`'s colours under another preset; it now carries the preset's tokens, and an app's own `style` still wins.
- **The tools' switches are styled by the kit**: the 3D Edges and Labels switches and the 2D Labels switch (`.gu-choice-item`) drew as native buttons without grafeo-ui; they now draw as segmented items in the kit's tokens, filled while pressed. A stylesheet loaded after the kit's, such as grafeo-ui's, still wins on the same selectors.

## [0.4.0] - 2026-12-14

2.5D and 3D release, with kosmeo 0.4.0: several types hide at once, and the 3D view names its nodes and takes the 2D view's keys. In 3D the arrow keys now step between nodes and Shift with an arrow turns the view. Apps that pass `hide` with `tree`, `radial` or another structured layout get the plain 2D layout instead of an error.

### Added

- **`HIDE_PRESETS` lists the layouts that take `hide`**: `kosmeo`, `classic`, `multilevel`, `stress` and `springs`, for an app to grey its own 2.5D control on the others.
- **`hide` takes several types**: `hide={{ node: ["City", "Place"], edge: "NEAR" }}` in 2.5D and 3D. The legend marks each type and brings one back on its own, and `onHideResult` also gives `hiddenTypes`.
- **3D nodes have names**: the node under the mouse says its name at any size, with the captions off too, and Escape hides it.
- **The 3D view works by keyboard**: arrows step to the nearest node that way, Home and End go to the first and last, Enter selects and Escape clears, with each node ringed, named and said to a screen reader.
- **`meter` says how a layout ran**: one line at the stage's foot with the preset, GPU or CPU, the time to the graph on screen, and "stopped early" where a limit cut it short. Off by default; `drawing().run` has the same facts.
- **Relationships take a length in 2D**: `layoutOptions={{ edgeLengths }}` gives one length per relationship in `edges`, with kosmeo's `stress`, `kosmeo` and `springs`; a relationship the view leaves out takes its length with it. Expanding a node places the new ones without lengths, which the next full layout follows again.
- **`viewBoxFrame`**: the scale and corner `GraphView` will use for a `viewBox`, for an app that draws its own first frame.

### Changed

- **Relationships through the hidden layer are solid and light**: thinner than the other relationships and at half their alpha, in `GraphView` and `GraphView3D`, instead of dashed.
- **`hide` is dropped on layouts that refuse it**: `GraphView` and `GraphView3D` lay those out without layers, each in its own dimensions; the view's own layouts (`circular`, `random`, `given`) keep the layers an app gives.
- **Arrow keys step between nodes in 3D**: they turned the view before; Shift with an arrow does that now.

### Fixed

- **Captions in a `viewBox` stay on the stage**: the box shrinks to 85 % at most to make room, and past that the captions give way.
- **The 3D fit keeps clear of the buttons**: the graph moves up where a node would land under Fly, Fit or the meter.
- **A selected node's relationships light up in 3D**: they are drawn in the highlight colour over the others, which covered them.
- **A selected 3D caption keeps clear of other nodes**: it goes right, left, below or above its node, to the first side that covers none.
- **Path captions stay apart above 1,000 nodes**: the captions of a lit path are placed clear of each other, as on smaller graphs.

## [0.3.3] - 2026-12-09

Patch release: a `viewBox` graph that arrives after the view mounted draws in full again. Apps on 0.3.2 with `layout="given"` and a `viewBox` should upgrade.

### Fixed

- **A `viewBox` graph handed to a mounted view draws in full**: with `layout="given"` and a `viewBox`, a result given to a view that mounted without one no longer draws every node on one point. In 0.3.2 the fit could measure the box before the graph was first drawn, and zoomed out hundreds of times.

## [0.3.2] - 2026-12-09

Patch release: captions hold up in crowded and narrow views, the legend counts what a filter leaves, and `high-contrast` is retuned. Apps on `high-contrast` see stronger data colours and edges; the other presets draw as in 0.3.1.

### Added

- **A 3D view without a height says so**: a `GraphView3D` whose container gives it no height shows the note the 2D view shows and warns once in the console, and floats no controls over the page until it has a height.

### Changed

- **`high-contrast` is visibly stronger than kosmeo**: its data colours reach at least 4.5:1 on the background and surface (lowest 3.02:1 before) and its edges and input borders 7:1 (lowest 4.51:1 before), in both themes. The data colours are kosmeo's stepped to 4.5:1, a few moved in hue (at most 19 degrees) to stay apart and clear of the brand.
- **The legend counts what a filter shows**: while a timeline range or a hide leaves nodes out, each entry it cuts into reads "6 of 14".
- **Captions keep off the edges in views of up to 300 nodes**: a caption goes right, left, above or below its node, and takes a side no edge crosses where it has one, so a chain's captions leave its line; one whose every side crosses an edge keeps the side it had. Past 300 nodes captions are placed as in 0.3.1.
- **Path nodes keep their captions**: nodes on a lit path are captioned first, where the density rule would drop them, and never under a path badge.
- **3D captions stay inside the stage**: a long caption that would leave it is dropped, and the caption of the node tapped or clicked always shows, beside or below its node, wrapped when wider than the stage.

### Fixed

- **A `viewBox` stays clear of the legend, the tools and a drawer**: with `layout="given"` and a `viewBox`, a box they would cover is moved and shrunk, its aspect kept, into the room they leave, so the whole box still shows with nothing cropped or stretched. A box already clear of them is framed as before, and fits again when a drawer opens or folds.
- **The graph keeps clear of the zoom buttons and Box select**: the fit and the captions keep clear of them as they do of the legend, in every layout and in a `viewBox`, so a node or caption at the stage's bottom right no longer sits under them.

## [0.3.1] - 2026-12-08

Patch release: two category hooks join the public entry, so an app's own parts share the views' category colours. The engine stays at `kosmeo` 0.3.0.

### Added

- **An app's own parts read and feed the views' categories**: `useOptionalCategories()` reads them where a `CategoryProvider` may be missing (null without one), and `useAssignFrom(data)` feeds a result's categories in before the part paints, so its chips have their colours with no view mounted.

## [0.3.0] - 2026-12-08

First release: the graph views of Grafeo's UI move here as `kosmeo-view`, published on npm and on JSR (`@kosmeo/view`) next to `kosmeo` 0.3.0, which they need at `~0.3.0`. The views lay a graph out with kosmeo and draw it in 2D, 2.5D and 3D, with pan, zoom, selection, a legend and keyboard use.

### Added

- **Graph views in 2D and 3D**: `GraphView` draws with Sigma and `GraphView3D` with three.js, and `GraphStage` switches between them with a dimension switch; the 2D view has a legend and zoom controls, the 3D view fly and fit controls. Each fills its container, which needs a height.
- **A plain graph draws**: `nodes` take `{ id }` and `edges` take `{ source, target }`; labels, an edge `type`, `properties` and an edge `id` are optional. An edge without an `id` gets `<source>-><target>#<index>`, so an app that keeps state on edges passes its own.
- **graphology graphs draw directly**: `fromGraphology(graph, { category })` builds the `nodes` and `edges` from a graphology graph (its ids, its attributes as properties, and the `category` attribute as what the views colour by), with the engine's arrays in the same order.
- **Colour presets**: `preset` on `ThemeProvider` takes `kosmeo` (the default), `neutral`, `high-contrast`, `colour-blind` or `print`, each with a light and a dark side, or an app's own `ViewPreset`; the canvases and the legend read the same preset.
- **A dragged node takes the layout with it**: dragging a node while kosmeo lays the graph out keeps the run going, with the nearby nodes following; the node is pinned where it is dropped (`onPin`), and `unpin(id)` on the view's api frees it (a pin given through `pinnedIds` is the app's to release).
- **The path between selected nodes**: nodes selected one by one show the hop distance and a shortest path, lit with the rest faded and a badge on each end; more than two give the path through them in selection order. `directed` counts edges one way, `onFindPath` lets an app look further than the loaded graph, and a screen reader announces the result. 2D only in this release; in 3D the view says so.
- **A timeline filters the view by date**: `Timeline` draws a histogram of a date property with a range brush and a play button, and its `onShownChange` feeds the view's `shown`, which fades the nodes and edges outside the range (or hides them, with `outside: "hide"`) without laying the graph out again. `property: "auto"` (the default) picks the property whose values are at least 90% dates (`Date` values or strict ISO 8601 strings); 2D and 2.5D only in this release.
- **Positions without a view**: `layoutPositions({ nodes, edges }, preset)` runs kosmeo's layout and resolves to the positions, and `kosmeo-view/headless` holds what runs without a DOM.
- **The styles on both registries**: npm has `kosmeo-view/style.css`; `kosmeo-view/styles` (and `@kosmeo/view/styles` on JSR) gives `injectStyles({ nonce })`, which adds them once per document.
- **A view without a height says so in 2D and 2.5D**: a `GraphView` whose container gives it no height shows "The view has no size: give its container a height." and warns once in the console, instead of waiting in silence.

---

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
