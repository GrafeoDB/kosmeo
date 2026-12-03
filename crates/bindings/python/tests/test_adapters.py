"""The networkx and igraph adapters: each lays out the library's own graph and returns positions in its own form, the
same as `kosmeo.layout` on the same node order. Run: uv run --with networkx --with igraph --with pytest pytest tests"""

import math

import kosmeo
import pytest

nx = pytest.importorskip("networkx")
ig = pytest.importorskip("igraph")


def direct(nodes, edges, **options):
    return kosmeo.layout(len(nodes), edges, **options)["positions"]


def test_networkx_returns_a_pos_dict_matching_a_direct_layout():
    graph = nx.karate_club_graph()
    pos = kosmeo.networkx.layout(graph, preset="classic", seed=3)
    nodes = list(graph.nodes)
    index = {node: i for i, node in enumerate(nodes)}
    want = direct(nodes, [(index[a], index[b]) for a, b in graph.edges()], preset="classic", seed=3)
    assert list(pos) == nodes
    assert [pos[node] for node in nodes] == [tuple(p) for p in want]
    assert all(math.isfinite(x) and math.isfinite(y) for x, y in pos.values())


def test_networkx_takes_any_node_keys_directed_and_multigraphs():
    for graph in [nx.DiGraph(), nx.MultiGraph()]:
        graph.add_edges_from([("a", "b"), ("b", "c"), ("c", "a"), ("c", "d")])
        if graph.is_multigraph():
            graph.add_edge("a", "b")
        pos = kosmeo.networkx.layout(graph, preset="classic")
        assert set(pos) == {"a", "b", "c", "d"}
        assert pos == kosmeo.networkx.layout(graph, preset="classic"), (
            "the same call gives the same positions"
        )


def test_networkx_reads_sizes_and_edge_types_from_named_attributes():
    graph = nx.path_graph(6)
    for node in graph.nodes:
        graph.nodes[node]["radius"] = 3.0 + node
    for i, (a, b) in enumerate(graph.edges):
        graph.edges[a, b]["kind"] = "knows" if i % 2 else "likes"
    pos = kosmeo.networkx.layout(graph, preset="classic", size="radius", edge_type="kind")
    want = kosmeo.layout(
        6,
        list(graph.edges),
        preset="classic",
        size=[3.0 + node for node in graph.nodes],
        edge_types=[0, 1, 0, 1, 0],
    )["positions"]
    assert [pos[node] for node in graph.nodes] == [tuple(p) for p in want]
    del graph.nodes[4]["radius"]
    with pytest.raises(ValueError, match="node 4 has no 'radius'"):
        kosmeo.networkx.layout(graph, size="radius")


def test_igraph_returns_a_layout_matching_a_direct_layout():
    graph = ig.Graph.Famous("Zachary")
    layout = kosmeo.igraph.layout(graph, preset="classic", seed=3)
    assert isinstance(layout, ig.Layout)
    assert len(layout) == graph.vcount() and layout.dim == 2
    want = direct(range(graph.vcount()), graph.get_edgelist(), preset="classic", seed=3)
    assert [tuple(p) for p in layout] == [tuple(p) for p in want]


def test_igraph_reads_sizes_and_edge_types_from_named_attributes():
    graph = ig.Graph(edges=[(0, 1), (1, 2), (2, 3)])
    graph.vs["radius"] = [4.0, 5.0, 6.0, 7.0]
    graph.es["kind"] = ["x", "y", "x"]
    layout = kosmeo.igraph.layout(graph, preset="classic", size="radius", edge_type="kind")
    want = kosmeo.layout(
        4,
        [(0, 1), (1, 2), (2, 3)],
        preset="classic",
        size=[4.0, 5.0, 6.0, 7.0],
        edge_types=[0, 1, 0],
    )["positions"]
    assert [tuple(p) for p in layout] == [tuple(p) for p in want]


def test_both_adapters_read_edge_weights_from_a_named_attribute():
    graph = nx.path_graph(6)
    for i, (a, b) in enumerate(graph.edges):
        graph.edges[a, b]["w"] = 1.0 + i
    pos = kosmeo.networkx.layout(graph, preset="classic", weight="w")
    want = kosmeo.layout(
        6, list(graph.edges), preset="classic", edge_weights=[1.0, 2.0, 3.0, 4.0, 5.0]
    )
    assert [pos[node] for node in graph.nodes] == [tuple(p) for p in want["positions"]]
    del graph.edges[2, 3]["w"]
    with pytest.raises(ValueError, match="has no 'w'"):
        kosmeo.networkx.layout(graph, preset="classic", weight="w")
    g = ig.Graph(edges=list(graph.edges))
    g.es["w"] = [1.0, 2.0, 3.0, 4.0, 5.0]
    layout = kosmeo.igraph.layout(g, preset="classic", weight="w")
    assert [tuple(p) for p in layout] == [tuple(p) for p in want["positions"]]
    with pytest.raises(ValueError, match="edge 0 has no 'missing'") as missing:
        kosmeo.igraph.layout(g, preset="classic", weight="missing")
    assert vars(missing.value) == {"code": "InvalidOption", "detail": {"option": "weight"}}


def test_both_adapters_pass_edge_weights_and_edge_types_on_and_refuse_them_twice():
    graph = nx.path_graph(6)
    weights = [1.0, 2.0, 3.0, 4.0, 5.0]
    want = kosmeo.layout(6, list(graph.edges), preset="classic", edge_weights=weights)["positions"]
    pos = kosmeo.networkx.layout(graph, preset="classic", edge_weights=weights)
    assert [pos[node] for node in graph.nodes] == [tuple(p) for p in want]
    g = ig.Graph(edges=list(graph.edges))
    assert [tuple(p) for p in kosmeo.igraph.layout(g, preset="classic", edge_weights=weights)] == [
        tuple(p) for p in want
    ]
    g.es["w"] = weights
    g.es["kind"] = ["x"] * 5
    for i, (a, b) in enumerate(graph.edges):
        graph.edges[a, b].update(w=weights[i], kind="x")
    for given in [
        {"weight": "w", "edge_weights": weights},
        {"edge_type": "kind", "edge_types": [0] * 5},
    ]:
        for adapter, drawn in [(kosmeo.networkx.layout, graph), (kosmeo.igraph.layout, g)]:
            with pytest.raises(ValueError, match="not both") as twice:
                adapter(drawn, preset="classic", **given)
            assert vars(twice.value)["code"] == "InvalidOption"
    # An explicit None is no value given
    pos = kosmeo.networkx.layout(graph, preset="classic", weight="w", edge_weights=None)
    assert [pos[node] for node in graph.nodes] == [tuple(p) for p in want]
