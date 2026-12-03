# API

The facade crate `kosmeo` re-exports the core types from `kosmeo-core` and adds the two entry points.

## Entry points

```rust
pub fn layout(input: &GraphInput, options: &LayoutOptions) -> Result<LayoutResult>
```

Checks the input and options, runs the layout to completion in steps of 1,000 and returns the result.

```rust
pub fn create_layout(input: &GraphInput, options: &LayoutOptions) -> Result<Box<dyn Engine>>
```

Starts a layout and hands back the engine, so the caller drives `step(n)` itself, for animated layouts and caller-side time caps. No engine reads a clock.

## Core types

| Type | Role |
| --- | --- |
| `GraphInput` | The graph: `GraphInput::new(node_count, edges)` with edges as `[[from, to], ...]` index pairs |
| `LayoutOptions` | `LayoutOptions::preset(Preset)` or `LayoutOptions::default()`; fields for seed, dimensions, compactness, frame, start, dials and more |
| `Preset` | The named presets: `Kosmeo`, `Classic`, `Tight`, `Spectral`, `Compact`, `Smooth`, `Stress`, `Multilevel`, `Layered`, `Tree`, `Radial`, `Balloon`, `Circle` (plus the planned `Springs`, `Focus` and `Grouped`) |
| `Engine` | The steppable layout: `step(n) -> Step`, `positions() -> &[f32]`, `result() -> LayoutResult` |
| `LayoutResult` | `positions` (a pair per node in 2D), `drawn_as`, `drawn_reason`, `chosen` (engine and routing), and the `measures` |
| `LayoutError` | `EdgeOutOfRange`, `LengthMismatch`, `DialOutOfRange`, `OptionOutOfRange`, `EngineNotEnabled`, `NotImplemented`, `Unsupported`, `TooLarge` |

## Options worth knowing

- **`preset`**: the named preset; the default is `kosmeo`.
- **`seed`**: deterministic, the same input and seed give the same positions.
- **`dimensions`**: `Two` or `Three` (`classic` and `multilevel` for now); a 3D preset name is the 2D preset with `dimensions: 3`.
- **`frame`** (WASM `frameWidth` and `frameHeight`): turns the layout's main axis onto the frame's long side and stretches it at most 1.09 towards the frame's aspect, so layouts fit the view as drawn.
- **`start`**: `Start::Pivot` starts large graphs from Pivot MDS refined by stress SGD; the planar-start presets take their start passed in as positions.
- **`previous`, `pinned`, `anchor`, `moveKind`**: a warm start for `classic`: pinned nodes keep their exact positions, new nodes start in rings around the anchor or beside their placed neighbours.

## WASM package

`new Layout(nodeCount, edges, options)` with an `Options` object (preset, seed, captions, size, edgeLength, compactness, motion, maxIterations, resultBudget). `run.step(n)` returns done-ness, `run.positions()` the flat positions, `run.result()` the projected positions, crossings, overlaps and missed goals. `backend()` reports `"wasm"` or `"js"`.

## Python package

`kosmeo.layout(node_count, edges, preset=..., seed=..., ...)` takes the same keyword arguments as the WASM options, for Python 3.13 to 3.15 (one abi3 wheel serves the whole range). Adapters: `kosmeo.networkx.layout(G)` and `kosmeo.igraph.layout(g)`.
