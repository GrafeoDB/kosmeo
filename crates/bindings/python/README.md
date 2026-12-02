# kosmeo

Graph layout for node-link views, from Rust: one call, named presets, 2D and 3D. Python bindings of the
[kosmeo](https://github.com/GrafeoDB/kosmeo) crates.

```bash
uv pip install kosmeo
```

```python
import kosmeo

result = kosmeo.layout(3, [(0, 1), (1, 2)], preset="spectral")
positions = result["positions"]
```

## networkx and igraph

Install the extra for your library, then pass its graph directly. Positions come back in the library's own form.

```bash
uv pip install "kosmeo[networkx]"    # or "kosmeo[igraph]"
```

```python
import networkx as nx
import kosmeo

G = nx.karate_club_graph()
pos = kosmeo.networkx.layout(G, preset="classic")   # {node: (x, y)}, as nx.spring_layout returns
nx.draw(G, pos)
```

```python
import igraph as ig
import kosmeo

g = ig.Graph.Famous("Zachary")
layout = kosmeo.igraph.layout(g, preset="classic")  # an igraph.Layout
ig.plot(g, layout=layout)
```

`size="radius"` reads each node's radius from that attribute; `edge_type="kind"` turns an edge attribute into edge types. Every other keyword goes to `kosmeo.layout`.

## Presets

Without `preset`, the layout is `kosmeo`. `classic` has parameters similar to forceatlas2. A 3D name such as `ball` is an alias for its 2D preset (`circle`) in 3D. `kosmeo.PRESETS` lists every name.

`spectral` and `stress` lay out on their own; the planar-start presets (`kosmeo` and others) need `start=` positions until the planar start is ported, and the other engines raise `NotImplementedError` for now.

## License

Apache-2.0
