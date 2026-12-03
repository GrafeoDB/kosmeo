"""Lay out an igraph graph and get an `igraph.Layout` back (install with `kosmeo[igraph]`).

```python
import igraph as ig
import kosmeo

g = ig.Graph.Famous("Zachary")
layout = kosmeo.igraph.layout(g, preset="classic")
ig.plot(g, layout=layout)
```
"""

from . import _adapt


def layout(graph, *, size=None, weight=None, edge_type=None, **options):
    """Lays out `graph` (an `igraph.Graph`) and returns an `igraph.Layout` in vertex order.

    `size` names a vertex attribute holding each vertex's radius (every vertex must have it); `edge_type` names an
    edge attribute whose values become edge types. `weight` (`classic` only) names an edge attribute holding each
    edge's weight (every edge must have it); unset, the edges are unweighted. Every other keyword goes to
    `kosmeo.layout` (`preset`, `seed`, `edge_length`, `frame`, `edge_weight_influence`, `on_progress`, ...).
    """
    import igraph

    count = graph.vcount()
    radii = None
    if size is not None:
        values = graph.vs[size] if size in graph.vs.attributes() else [None] * count
        radii = _adapt.sizes(range(count), size, lambda vertex, _: values[vertex])
    types = None
    if edge_type is not None:
        types = _adapt.kinds(graph.es[edge_type])
    weights = None
    if weight is not None:
        values = graph.es[weight] if weight in graph.es.attributes() else [None] * graph.ecount()
        weights = _adapt.sizes(
            range(graph.ecount()),
            weight,
            lambda edge, _: values[edge],
            kind="edge",
            option="weight",
        )
    positions = _adapt.run(count, graph.get_edgelist(), radii, types, options, weights)
    return igraph.Layout([list(p) for p in positions])
