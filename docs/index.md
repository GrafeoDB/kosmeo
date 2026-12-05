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
<div><strong>Tunable</strong>Every layout is a preset: predefined options on the same call. Override any of them for the exact look.</div>
</div>

## Gallery

Each tile is a preset with its default options, on a graph it suits, drawn by kosmeo; the same images open the README. The presets are starting points, not separate algorithms to learn: every one runs through the same call, and any option set on top changes the look. See [presets & engines](presets.md) and the [options](api.md#options-worth-knowing).

<div class="kosmeo-gallery">
<a class="kosmeo-tile" href="presets.md#force-directed-and-energy-presets"><img class="kosmeo-only-dark" src="assets/gallery/kosmeo-dark.svg" alt="kosmeo: home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/kosmeo-light.svg" alt="kosmeo: home sample" loading="lazy"><span><code>kosmeo</code> home sample</span></a>
<a class="kosmeo-tile" href="presets.md#force-directed-and-energy-presets"><img class="kosmeo-only-dark" src="assets/gallery/classic-dark.svg" alt="classic: home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/classic-light.svg" alt="classic: home sample" loading="lazy"><span><code>classic</code> home sample</span></a>
<a class="kosmeo-tile" href="presets.md#force-directed-and-energy-presets"><img class="kosmeo-only-dark" src="assets/gallery/stress-dark.svg" alt="stress: home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/stress-light.svg" alt="stress: home sample" loading="lazy"><span><code>stress</code> home sample</span></a>
<a class="kosmeo-tile" href="presets.md#force-directed-and-energy-presets"><img class="kosmeo-only-dark" src="assets/gallery/springs-dark.svg" alt="springs: home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/springs-light.svg" alt="springs: home sample" loading="lazy"><span><code>springs</code> home sample</span></a>
<a class="kosmeo-tile" href="presets.md#force-directed-and-energy-presets"><img class="kosmeo-only-dark" src="assets/gallery/multilevel-dark.svg" alt="multilevel: clustered, 1,000 nodes" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/multilevel-light.svg" alt="multilevel: clustered, 1,000 nodes" loading="lazy"><span><code>multilevel</code> clustered, 1,000 nodes</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/layered-dark.svg" alt="layered: home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/layered-light.svg" alt="layered: home sample" loading="lazy"><span><code>layered</code> home sample</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/tree-dark.svg" alt="tree: grafeo's folders, 380 nodes" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/tree-light.svg" alt="tree: grafeo's folders, 380 nodes" loading="lazy"><span><code>tree</code> grafeo's folders, 380 nodes</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/radial-dark.svg" alt="radial: grafeo's folders" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/radial-light.svg" alt="radial: grafeo's folders" loading="lazy"><span><code>radial</code> grafeo's folders</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/balloon-dark.svg" alt="balloon: grafeo's folders" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/balloon-light.svg" alt="balloon: grafeo's folders" loading="lazy"><span><code>balloon</code> grafeo's folders</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/circle-dark.svg" alt="circle: home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/circle-light.svg" alt="circle: home sample" loading="lazy"><span><code>circle</code> home sample</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/focus-dark.svg" alt="focus: home sample, around Richard" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/focus-light.svg" alt="focus: home sample, around Richard" loading="lazy"><span><code>focus</code> home sample, around Richard</span></a>
<a class="kosmeo-tile" href="presets.md#structured-layouts"><img class="kosmeo-only-dark" src="assets/gallery/grouped-dark.svg" alt="grouped: home sample, a region per type" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/grouped-light.svg" alt="grouped: home sample, a region per type" loading="lazy"><span><code>grouped</code> home sample, a region per type</span></a>
<a class="kosmeo-tile" href="api.md#options-worth-knowing"><img class="kosmeo-only-dark" src="assets/gallery/hide-dark.svg" alt="hide: one type on a lower layer (2.5D)" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/hide-light.svg" alt="hide: one type on a lower layer (2.5D)" loading="lazy"><span><code>hide</code> one type on a lower layer (2.5D)</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/kosmeo-3d-dark.svg" alt="kosmeo in 3D: home sample, the same energy in space" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/kosmeo-3d-light.svg" alt="kosmeo in 3D: home sample, the same energy in space" loading="lazy"><span><code>kosmeo</code> in 3D: home sample, the same energy in space</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/classic-3d-dark.svg" alt="classic in 3D: clustered, 1,000 nodes" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/classic-3d-light.svg" alt="classic in 3D: clustered, 1,000 nodes" loading="lazy"><span><code>classic</code> in 3D: clustered, 1,000 nodes</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/ball-dark.svg" alt="ball (circle in 3D): home sample" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/ball-light.svg" alt="ball (circle in 3D): home sample" loading="lazy"><span><code>ball</code> (<code>circle</code> in 3D): home sample</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/cone-dark.svg" alt="cone (tree in 3D): grafeo's folders" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/cone-light.svg" alt="cone (tree in 3D): grafeo's folders" loading="lazy"><span><code>cone</code> (<code>tree</code> in 3D): grafeo's folders</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/stack-dark.svg" alt="stack (layered in 3D): grafeo's folders" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/stack-light.svg" alt="stack (layered in 3D): grafeo's folders" loading="lazy"><span><code>stack</code> (<code>layered</code> in 3D): grafeo's folders</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/onion-dark.svg" alt="onion (radial in 3D): grafeo's folders" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/onion-light.svg" alt="onion (radial in 3D): grafeo's folders" loading="lazy"><span><code>onion</code> (<code>radial</code> in 3D): grafeo's folders</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/bubble-dark.svg" alt="bubble (balloon in 3D): grafeo's folders" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/bubble-light.svg" alt="bubble (balloon in 3D): grafeo's folders" loading="lazy"><span><code>bubble</code> (<code>balloon</code> in 3D): grafeo's folders</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/orbit-dark.svg" alt="orbit (focus in 3D): home sample, around Richard" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/orbit-light.svg" alt="orbit (focus in 3D): home sample, around Richard" loading="lazy"><span><code>orbit</code> (<code>focus</code> in 3D): home sample, around Richard</span></a>
<a class="kosmeo-tile" href="presets.md#3d"><img class="kosmeo-only-dark" src="assets/gallery/islands-dark.svg" alt="islands (grouped in 3D): clustered, a ball per type" loading="lazy"><img class="kosmeo-only-light" src="assets/gallery/islands-light.svg" alt="islands (grouped in 3D): clustered, a ball per type" loading="lazy"><span><code>islands</code> (<code>grouped</code> in 3D): clustered, a ball per type</span></a>
</div>

## Install

```bash
cargo add kosmeo          # Rust
npm install kosmeo        # browser and Node, WebAssembly
uv add kosmeo             # Python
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

See the [quickstart](quickstart.md) for all three bindings, and [presets & engines](presets.md) for every preset and layout.
