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
<a class="kosmeo-tile" href="gallery/#sample-kosmeo"><img class="kosmeo-only-dark" src="examples/sample/sample-kosmeo-dark.svg" alt="kosmeo · 2D · Pied Piper sample" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="examples/sample/sample-kosmeo-light.svg" alt="kosmeo · 2D · Pied Piper sample" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#dolphins-kosmeo-3d"><img class="kosmeo-only-dark" src="examples/dolphins/dolphins-kosmeo-3d-dark.svg" alt="kosmeo · 3D · Dolphins of Doubtful Sound" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="examples/dolphins/dolphins-kosmeo-3d-light.svg" alt="kosmeo · 3D · Dolphins of Doubtful Sound" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#polblogs-grouped-3d"><img class="kosmeo-only-dark" src="examples/polblogs/polblogs-grouped-3d-dark.svg" alt="grouped (islands) · 3D · Political blogs 2004" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="examples/polblogs/polblogs-grouped-3d-light.svg" alt="grouped (islands) · 3D · Political blogs 2004" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#cldr-kosmeo-hide-3d"><img class="kosmeo-only-dark" src="examples/cldr/cldr-kosmeo-hide-3d-dark.svg" alt="kosmeo (hide) · 3D · Languages of the world's territories" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="examples/cldr/cldr-kosmeo-hide-3d-light.svg" alt="kosmeo (hide) · 3D · Languages of the world's territories" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#jagmesh1-stress-3d-spectrum"><img class="kosmeo-only-dark" src="examples/jagmesh1/jagmesh1-stress-3d-spectrum-dark.svg" alt="stress · 3D · jagmesh1 mesh" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="examples/jagmesh1/jagmesh1-stress-3d-spectrum-light.svg" alt="stress · 3D · jagmesh1 mesh" width="480" height="360" loading="lazy"></a>
<a class="kosmeo-tile" href="gallery/#counties-multilevel-spectrum"><img class="kosmeo-only-dark" src="examples/counties/counties-multilevel-spectrum-dark.svg" alt="multilevel · 2D · US county adjacency" width="480" height="360" loading="lazy"><img class="kosmeo-only-light" src="examples/counties/counties-multilevel-spectrum-light.svg" alt="multilevel · 2D · US county adjacency" width="480" height="360" loading="lazy"></a>
</div>

<p class="kosmeo-more"><a href="gallery/">All 24 in the gallery</a></p>

## Install

```bash
uv add kosmeo             # Python
cargo add kosmeo          # Rust
npm install kosmeo        # browser and Node, WebAssembly
npm install kosmeo-view   # the React views, for React 19
```

## Example

=== "Python"

    ```python
    import kosmeo

    result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="kosmeo")
    ```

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

=== "React"

    ```tsx
    import { GraphView } from "kosmeo-view";
    import "kosmeo-view/style.css"; // on JSR: injectStyles() from "@kosmeo/view/styles"

    const nodes = [{ id: "a" }, { id: "b" }, { id: "c" }];
    const edges = [{ source: "a", target: "b" }, { source: "b", target: "c" }];
    // To colour by type and caption: { id: "a", labels: ["Person"], properties: { name: "Ada" } }

    export function App() {
      // The view fills its container, which needs a height
      return <div style={{ height: 480 }}><GraphView nodes={nodes} edges={edges} /></div>;
    }
    ```

See the [quickstart](quickstart.md) for all three bindings, the view's [README](https://github.com/GrafeoDB/kosmeo/tree/main/view#readme) for its props, and [presets & engines](presets.md) for every preset and layout.
