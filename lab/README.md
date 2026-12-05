# Layout lab

The Python prototype of the layout energy in the design note: the place where you try out terms and weights before they go into the engine. It lays out a sample graph and a test set with the presets (design section 10) and any variants, and writes the results for a page that shows them side by side, with placeholders for the planned layouts. Three presets aren't this energy and come from elsewhere: `classic` is grafeo-ui's ForceAtlas2 (networkx's implementation, grafeo-ui's settings), `stress` is Graphviz neato and `multilevel` is Graphviz sfdp.

## Files

- **`energy.py`**: the weighted 2D energy (every term a mean over its natural count), the planar start, the scale step, annealing and the measures.
- **`project.py`**: the hard projection after the optimisation: nodes outside the shape pushed onto its outline, then overlapping node boxes and nodes on edges they don't touch moved apart; and the report of missed goals.
- **`modes.py`**: hidden types (2.5D): the auto choice of a type to hide, the warm refinement of what stays visible and the derived edges; and depth for 3D with x, y fixed.
- **`space.py`**: free 3D: classical MDS in three dimensions turned to face the 2D layout, then x, y and z optimised together.
- **`iterate.py`**: the runner. Builds the test set, runs each variant on each graph in parallel and writes `lab2.json`.
- **`sample.json`**: the home sample graph (34 nodes, 67 edges).
- **`planar2.json`**: a hand-tuned two-phase layout of the sample, kept as a reference (not on the page).
- **`lab2.json`**: the latest results, read by the page.
- **`layout-lab.html`**: the page that draws `lab2.json`; serve it from the same folder.
- **`tokens.css`**: the page's design tokens, copied from the design repository's tokens build (regenerate there, don't edit here).
- **`fixtures.py`**: exports the sample and the energy's values on it for the Rust crates' parity tests.
- **`test_rust.py`**: checks that the Rust engine is deterministic and lands where the lab does.
- **`test_energy.py`**: checks for the dials, the shape gauges, the target area and the projection (`python test_energy.py`).
- **`test_graphs.py`**: checks the shared test graphs in `fixtures.py` against grafeo-ui's clustered vectors and the published gnm rules (`python test_graphs.py`).
- **`data/`**: real folder trees of the public grafeo repository, as edge and name lists, for the layout ladder (its `README.md` gives the source commit).

## Requirements

Python with `numpy`, `networkx` and `scipy`, and Graphviz (`neato`, `sfdp`) on `PATH`. The lab has no project file, so `uv` brings the packages in per run: put `uv run --with numpy --with networkx --with scipy` before each `python` command in this file, as in

```bash
uv run --with numpy --with networkx --with scipy python test_energy.py
```

## Running a round

```bash
python iterate.py "defaults=" "dense=compactness=1,dial.cross=0.8" "ball=shape=circle" --steps 1000 --graphs sample,grid
```

- A variant is `NAME=key=value,key=value`. A key is `preset` (`compact`, `smooth`, `kosmeo`, `tight`, `spectral`; later keys override it), a term's raw weight (`cross=10720`), its dial from 0 to 1 (`dial.cross=0.8`), `compactness` (0 to 1) or `shape` (`circle`, `square`, `triangle` or `rect:<width/height>`). What's left out keeps its default (`energy.WEIGHTS`, `energy.COMPACTNESS`, `energy.DEFAULT_SHAPE`); a raw weight wins over a dial. `"defaults="` runs the defaults.
- `--steps`: annealing steps per node (default 1000). Keep it, and the seed (7), the same between rounds that are compared.
- `--graphs`: a comma-separated subset of `sample`, `grid`, `tree`, `clustered`, `sparse`, `florentine` and `karate` (default all).
- `--preview DIR` (or `LAB_PREVIEW`): also copy `lab2.json` into `DIR`, for a page served from there.
- `--out FILE`: write the results there instead of `lab2.json`, for runs that shouldn't reach the page (sweeps).
- `--no-modes`: skip the 2.5D and 3D modes, for sweeps that only need the 2D measures.
- `--engine rust`: lay out with the Rust engine (the `kosmeo` package, built from `crates/bindings/python` with `maturin build --release` and installed); the planar start still comes from the lab. `python test_rust.py` checks it against the lab.

A round of two variants on all seven graphs runs as 14 parallel jobs plus the 2.5D and 3D modes of each result. Run it with unbuffered output (`python -u`) to follow progress; a pipe buffers until the end.

The planar start doesn't depend on the weights, so it's computed once per graph and cached in `start-<graph>.pkl`. Delete those files after changing the start.
