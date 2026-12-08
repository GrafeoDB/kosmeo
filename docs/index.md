---
template: home.html
title: Fast, fully customisable graph layout in 2D, 2.5D and 3D
hide:
  - navigation
  - toc
---

<div class="kosmeo-facts">
<div><strong>Deterministic</strong>Same input, same seed, same bytes, in Rust, WebAssembly and Python.</div>
<div><strong>Fast</strong>Barnes-Hut forces on a multilevel hierarchy, with a work budget that is the same on every machine.</div>
<div><strong>Steppable</strong>Frames while it runs, abort and resume; no clock inside.</div>
<div><strong>Fully tunable</strong>Every layout is a preset: predefined options on the same call. Override any of them for the exact look.</div>
</div>

## Two parts

<div class="kosmeo-parts">
<section>
<p class="kosmeo-parts__tag">The layout</p>
<h3><code>kosmeo</code></h3>
<p>Graph in, positions out. Force-directed, energy and structured layouts (trees, layers, rings and groups) as twelve presets, in 2D, 2.5D and 3D, with the same positions in Rust, in the browser (WebAssembly) and in Python.</p>
<p><a href="quickstart/">Quickstart</a> · <a href="presets/">Presets &amp; engines</a> · <a href="api/">API</a></p>
</section>
<section>
<p class="kosmeo-parts__tag">The viewer</p>
<h3><code>kosmeo-view</code></h3>
<p>React components that lay a graph out with kosmeo and draw it, in 2D and 3D: pan, zoom, drag, a legend and keyboard use. Its version moves in step with kosmeo's.</p>
<p><a href="https://github.com/GrafeoDB/kosmeo/tree/main/view#readme">kosmeo-view on GitHub</a></p>
</section>
</div>

## Gallery

Each tile is a preset with its default options, on a graph it suits, drawn by kosmeo; the same images open the README. Six of the 24 are here; the [gallery](gallery.md) has all of them, with the options that drew each one.

<div class="kosmeo-gallery">
<a class="kosmeo-tile" href="gallery/#commanche-multilevel-3d-spectrum"><img class="kosmeo-only-dark" src="assets/gallery/commanche-multilevel-3d-spectrum-dark.svg" alt="multilevel · 3D · Comanche helicopter" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/commanche-multilevel-3d-spectrum-light.svg" alt="multilevel · 3D · Comanche helicopter" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#counties-multilevel-spectrum"><img class="kosmeo-only-dark" src="assets/gallery/counties-multilevel-spectrum-dark.svg" alt="multilevel · 2D · US county adjacency" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/counties-multilevel-spectrum-light.svg" alt="multilevel · 2D · US county adjacency" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#pied-piper-focus-spectrum"><img class="kosmeo-only-dark" src="assets/gallery/pied-piper-focus-spectrum-dark.svg" alt="focus · 2D · Pied Piper" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/pied-piper-focus-spectrum-light.svg" alt="focus · 2D · Pied Piper" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#flavor-bi-kosmeo-hide"><img class="kosmeo-only-dark" src="assets/gallery/flavor-bi-kosmeo-hide-dark.svg" alt="kosmeo (hide) · 2.5D · Ingredients and compounds" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/flavor-bi-kosmeo-hide-light.svg" alt="kosmeo (hide) · 2.5D · Ingredients and compounds" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#folders-cone"><img class="kosmeo-only-dark" src="assets/gallery/folders-cone-dark.svg" alt="tree (cone) · 3D · Folder tree" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/folders-cone-light.svg" alt="tree (cone) · 3D · Folder tree" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#reactome-balloon"><img class="kosmeo-only-dark" src="assets/gallery/reactome-balloon-dark.svg" alt="balloon · 2D · Human pathways (Reactome)" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/reactome-balloon-light.svg" alt="balloon · 2D · Human pathways (Reactome)" width="480" height="360" loading="lazy"></a>
</div>

<p class="kosmeo-more"><a href="gallery/">All 24 in the gallery</a></p>

## Install

```bash
cargo add kosmeo          # Rust
npm install kosmeo        # browser and Node, WebAssembly
uv add kosmeo             # Python
npm install kosmeo-view kosmeo react react-dom   # the React views
```

## Example

=== "Rust"

    ```rust
    use kosmeo::{GraphInput, LayoutOptions, Preset};

    let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
    let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Kosmeo))?;
    let [x, y] = [result.positions[0], result.positions[1]];
    ```

=== "JavaScript"

    ```js
    import init, { Options, runLayout } from "kosmeo";

    await init();
    const options = new Options();
    options.preset = "classic";
    const result = await runLayout(3, new Uint32Array([0, 1, 1, 2]), options, {
      onFrame: ({ positions }) => draw(positions),
    });
    draw(result.positions);
    result.free();
    options.free();
    ```

=== "Python"

    ```python
    import kosmeo

    result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="kosmeo")
    ```

=== "React"

    ```tsx
    import { GraphView } from "kosmeo-view";
    import "kosmeo-view/style.css"; // on JSR: injectStyles() from "@kosmeo/view/styles"

    const nodes = [
      { id: "a", labels: ["Person"], properties: { name: "Ada" } },
      { id: "b", labels: ["Person"], properties: { name: "Ben" } },
    ];
    const edges = [{ id: "ab", type: "KNOWS", source: "a", target: "b", properties: {} }];

    export function App() {
      // The view fills its container, which needs a height
      return <div style={{ height: 480 }}><GraphView nodes={nodes} edges={edges} /></div>;
    }
    ```

See the [quickstart](quickstart.md) for all three bindings, the view's [README](https://github.com/GrafeoDB/kosmeo/tree/main/view#readme) for its props, and [presets & engines](presets.md) for every preset and layout.
