"""What both adapters share: node sizes, edge weights and edge types read from named attributes, then one call to the
engine."""

from ._kosmeo import layout as _layout  # ty: ignore[import-not-found]


def sizes(nodes, attribute, read, kind="node", option="size"):
    """Each node's radius (or each edge's weight) from `attribute`, read by `read(item, attribute)`; every one must
    have it."""
    out = []
    for item in nodes:
        value = read(item, attribute)
        if value is None:
            raise ValueError(
                f"{kind} {item!r} has no {attribute!r}; give every {kind} one, or leave `{option}` out"
            )
        out.append(float(value))
    return out


def kinds(values):
    """Edge types as indices, numbered in order of first appearance."""
    index = {}
    return [index.setdefault(value, len(index)) for value in values]


def run(count, edges, size, edge_types, options, edge_weights=None):
    """The engine's positions for `count` nodes and index `edges`, as `(x, y)` tuples."""
    result = _layout(
        count, edges, size=size, edge_types=edge_types, edge_weights=edge_weights, **options
    )
    return [tuple(p) for p in result["positions"]]
