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
            raise refused(
                f"{kind} {item!r} has no {attribute!r}; give every {kind} one, or leave `{option}` out",
                option,
            )
        out.append(float(value))
    return out


def kinds(values):
    """Edge types as indices, numbered in order of first appearance."""
    index = {}
    return [index.setdefault(value, len(index)) for value in values]


def refused(message, option):
    """A `ValueError` with the `code` and `detail` the engine's own errors carry."""
    error = ValueError(message)
    vars(error).update(code="InvalidOption", detail={"option": option})
    return error


def run(count, edges, size, edge_types, options, edge_weights=None):
    """The engine's positions for `count` nodes and index `edges`, as `(x, y)` tuples. `edge_types` and
    `edge_weights` may come in `options` instead of from an attribute, not both."""
    adapted = {"size": size, "edge_types": edge_types, "edge_weights": edge_weights}
    # An option given as None is not given, as in kosmeo.layout, so it never hides an attribute's values
    given = {key: value for key, value in options.items() if value is not None}
    for key, own in [("edge_types", "edge_type"), ("edge_weights", "weight")]:
        if key in given and adapted[key] is not None:
            raise refused(f"give `{key}` or `{own}`, not both", key)
    result = _layout(count, edges, **(adapted | given))
    return [tuple(p) for p in result["positions"]]
