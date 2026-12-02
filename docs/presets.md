# Presets & engines

A layout with no preset named uses `kosmeo`. Every preset is a name you pass in the options; options you set override the preset's own values.

## Named presets

| Preset | What it does |
| --- | --- |
| `kosmeo` | The default energy layout: weighted terms for crossings, clearances, angles, siblings, centre and shape |
| `classic` | Parameters similar to ForceAtlas2 |
| `tight` | Energy preset tuned for tight drawings |
| `spectral` | Short edges; lays out on its own from a spectral start |
| `compact` | Energy preset tuned for compact drawings |
| `smooth` | Energy preset tuned for smooth drawings |
| `stress` | Similar to something like neato; stress pairs of edges plus 50 pivots above 1,000 nodes |
| `multilevel` | sfdp-like: coarsening by matching with Barnes-Hut forces |

## Planned layouts

`focus`, `layered`, `tree`, `radial`, `balloon`, `grouped` and `circle` are planned. In 3D they answer to their 3D names — `orbit`, `stack`, `cone`, `onion`, `bubble`, `islands` and `ball` — which are aliases for the 2D preset with `dimensions: 3`; either form works.

## Sizes

The energy presets (`kosmeo`, `tight`, `spectral`, `compact`, `smooth`) lay out in exact mode below 1,000 nodes; from 1,000 up the graph goes to the force engine with `classic`'s forces, so a `spectral` layout of 5,000 nodes is a `classic` one. The routed result says so in `drawn_reason`.

## Engines

Three engines sit behind the presets, each a Cargo feature:

- **Energy** (`kosmeo-energy`): annealing over the weighted terms; exact below 1,000 nodes on the energy presets.
- **Multilevel force** (`kosmeo-multilevel`): coarsening by matching, Barnes-Hut forces; finishes 1,000–9,001-node graphs in 0.2 to 1.8 s natively.
- **Layered** (`kosmeo-layered`): the layered engine.

## Determinism

The same input and seed give the same positions on every platform — native, WASM and Python produce byte-identical layouts, and CI compares native against WASM.
