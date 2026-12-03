# kosmeo

Graph layout for node-link views: one call lays out your graph, given as flat arrays, with a named preset and options that override it, in 2D or 3D. Written in Rust, for the browser (WebAssembly), Python and native use.

## Install

```bash
cargo add kosmeo          # Rust
npm install kosmeo        # browser, WebAssembly
uv pip install kosmeo     # Python
```

## Example

=== "Rust"

    ```rust
    use kosmeo::{GraphInput, LayoutOptions, Preset};

    let graph = GraphInput::new(3, vec![[0, 1], [1, 2]]);
    let result = kosmeo::layout(&graph, &LayoutOptions::preset(Preset::Spectral))?;
    let [x, y] = [result.positions[0], result.positions[1]];
    ```

=== "JavaScript (WASM)"

    ```js
    import init, { Layout, Options } from "kosmeo";
    await init();
    const options = new Options();
    options.preset = "spectral";
    const run = new Layout(3, new Uint32Array([0, 1, 1, 2]), options);
    while (!run.step(100)) postMessage(run.positions());
    ```

=== "Python"

    ```python
    import kosmeo

    result = kosmeo.layout(3, [[0, 1], [1, 2]], preset="spectral")
    ```

## Highlights

- **Deterministic:** the same input and seed give the same positions; native, WASM and Python produce byte-identical layouts.
- **Steppable:** `step(n)` for animated layouts and caller-side time caps; no engine reads a clock.
- **Three engines:** energy (weighted terms: crossings, clearances, angles, siblings, centre, shape), multilevel force (Barnes-Hut) and layered, each a Cargo feature.
- **Modes:** 2D; 3D on `classic` and `multilevel`; a node or edge type hidden on a lower layer (2.5D).

See the [quickstart](quickstart.md) for all three bindings, and [presets & engines](presets.md) for the presets and layouts.
