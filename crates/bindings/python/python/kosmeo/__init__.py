"""kosmeo: graph layout for node-link views, from Rust.

`kosmeo.layout(node_count, edges, ...)` lays out a graph given as indices. `kosmeo.networkx.layout(graph, ...)` and
`kosmeo.igraph.layout(graph, ...)` take those libraries' graphs directly and return positions in their own form
(install with `kosmeo[networkx]` or `kosmeo[igraph]`).
"""

from . import igraph, networkx
from ._kosmeo import ALIASES_3D, PRESETS, layout, layout_name, preset_dials  # ty: ignore[import-not-found]

__all__ = ["ALIASES_3D", "PRESETS", "igraph", "layout", "layout_name", "networkx", "preset_dials"]
