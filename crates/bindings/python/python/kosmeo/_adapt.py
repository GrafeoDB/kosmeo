"""What both adapters share: node sizes and edge types read from named attributes, then one call to the engine."""

from ._kosmeo import layout as _layout  # ty: ignore[import-not-found]


def sizes(nodes, attribute, read):
    """Each node's radius from `attribute`, read by `read(node, attribute)`; every node must have it."""
    out = []
    for node in nodes:
        value = read(node, attribute)
        if value is None:
            raise ValueError(
                f"node {node!r} has no {attribute!r}; give every node one, or leave `size` out"
            )
        out.append(float(value))
    return out


def kinds(values):
    """Edge types as indices, numbered in order of first appearance."""
    index = {}
    return [index.setdefault(value, len(index)) for value in values]


def run(count, edges, size, edge_types, options):
    """The engine's positions for `count` nodes and index `edges`, as `(x, y)` tuples."""
    result = _layout(count, edges, size=size, edge_types=edge_types, **options)
    return [tuple(p) for p in result["positions"]]
