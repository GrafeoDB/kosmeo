"""Lay out a networkx graph and get a networkx `pos` dict back (install with `kosmeo[networkx]`).

```python
import networkx as nx
import kosmeo

G = nx.karate_club_graph()
pos = kosmeo.networkx.layout(G, preset="classic")
nx.draw(G, pos)
```
"""

from . import _adapt


def layout(graph, *, size=None, edge_type=None, **options):
    """Lays out `graph` (any networkx graph: directed, multi, any node keys) and returns `{node: (x, y)}`.

    `size` names a node attribute holding each node's radius (every node must have it); `edge_type` names an edge
    attribute whose values become edge types. Every other keyword goes to `kosmeo.layout` (`preset`, `seed`,
    `edge_length`, `frame`, `on_progress`, ...).
    """
    nodes = list(graph.nodes)
    index = {node: i for i, node in enumerate(nodes)}
    edges = [(index[a], index[b]) for a, b in graph.edges()]
    radii = None
    if size is not None:
        radii = _adapt.sizes(nodes, size, lambda node, key: graph.nodes[node].get(key))
    types = None
    if edge_type is not None:
        types = _adapt.kinds(value for _, _, value in graph.edges(data=edge_type))
    positions = _adapt.run(len(nodes), edges, radii, types, options)
    return dict(zip(nodes, positions))
