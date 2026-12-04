# kosmeo

Graph layout for node-link views, from Rust: one call, named presets, 2D and 3D. Python bindings of the
[kosmeo](https://github.com/GrafeoDB/kosmeo) crates.

```bash
uv pip install kosmeo
```

```python
import kosmeo

result = kosmeo.layout(3, [(0, 1), (1, 2)], preset="kosmeo")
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
pos = kosmeo.networkx.layout(G, preset="classic")  # {node: (x, y)}, as nx.spring_layout returns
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

Without `preset`, the layout is `kosmeo`. `classic` is the classic force-directed look. A 3D name such as `ball` is an alias for its 2D preset (`circle`) in 3D. `kosmeo.PRESETS` lists every name.

More looks, such as the former `spectral`, `compact` and `smooth` presets, are [recipes](https://github.com/GrafeoDB/kosmeo/tree/main/recipes): JSON files of a preset and its options. Their option names are the JavaScript ones; pass them in snake case (`treeStyle` is `tree_style`).

## License

Apache-2.0
