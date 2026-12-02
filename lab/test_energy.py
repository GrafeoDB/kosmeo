# Checks for the dials, the shape gauges and the target area. Run: python test_energy.py
import math
import numpy as np
import networkx as nx
import energy as en

SHAPES = ['circle', 'square', 'triangle', 'rect:1.55']


def test_dials():
    w = en.dialled({'cross': 100.0}, {'cross': 0.5})
    assert w['cross'] == 100
    assert math.isclose(en.dialled({'cross': 100.0}, {'cross': 1})['cross'], 1000)
    assert math.isclose(en.dialled({'cross': 100.0}, {'cross': 1e-9})['cross'], 10, rel_tol=1e-6)
    assert en.dialled({'cross': 100.0}, {'cross': 0})['cross'] == 0
    assert en.dialled({'cross': 100.0}, {'cross': 1}, {'cross': 7})['cross'] == 7   # raw weight wins
    for bad in ({'cross': 1.5}, {'nope': 0.5}):
        try: en.dialled({'cross': 100.0}, bad)
        except (KeyError, ValueError): pass
        else: raise AssertionError(bad)


def test_even_fill_has_its_own_area():
    # Points evenly spread over each unit-area shape fill an area of 1, and shape_area says so
    xs = np.linspace(-1.5, 1.5, 601)
    grid = np.stack(np.meshgrid(xs, xs), -1).reshape(-1, 2)
    for shape in SHAPES:
        g = en.gauge(shape)
        inside = grid[g(grid) <= 1]
        cell = (xs[1] - xs[0]) ** 2
        assert abs(len(inside) * cell - 1) < 0.02, (shape, len(inside) * cell)
        inside = inside - inside.mean(0)   # the triangle's centroid is the origin; the grid's mean is close to it
        assert abs(en.shape_area(inside, shape) - 1) < 0.02, (shape, en.shape_area(inside, shape))


def test_layout_lands_on_target_area():
    G = nx.cycle_graph(8)
    labels = {k: 'n' for k in G.nodes}
    for shape in ('circle', 'triangle'):
        for c in (0, 1):
            pos = en.layout(G, labels, steps_per_node=30, start='kk', shape=shape, compactness=c, project=False)
            P = np.array(list(pos.values()))
            want = en.target_area(en.Graph(G, labels), c, en.layout.floor)
            assert math.isclose(en.shape_area(P, shape), want, rel_tol=1e-6), (shape, c, en.shape_area(P, shape), want)


def test_target_grows_with_captions():
    G = nx.path_graph(3)
    short = en.Graph(G, {k: 'a' for k in G.nodes}); long = en.Graph(G, {k: 'a' * 30 for k in G.nodes})
    assert en.target_area(long, 0.3) > 2 * en.target_area(short, 0.3)
    assert math.isclose(en.target_area(short, 0), en.RANGE * en.target_area(short, 1))
    assert math.isclose(en.target_area(short, 1, floor=5.0), 5.0)


def test_the_floor_grows_until_clean_and_never_past_its_cap():
    G = nx.complete_graph(6); labels = {k: 'Tarantino' for k in G.nodes}; g = en.Graph(G, labels)
    en.layout(G, labels, steps_per_node=40, start='kk', compactness=1, project=False)
    assert en.min_area(g) <= en.layout.floor <= en.FLOOR_CAP * en.min_area(g) * (1 + 1e-9)
    P = np.array(list(en.layout(G, labels, steps_per_node=40, start='kk', compactness=1, project=False).values()))
    # Clean, or cleanable by the projection without tangling, or the floor hit its cap
    import project as pj
    Q = P.copy(); pj.project(g, Q)
    assert en.hard_overlaps(Q, g) == 0 or math.isclose(en.layout.floor, en.FLOOR_CAP * en.min_area(g))


def test_projection_clears_overlaps_edges_and_shape():
    import project as pj
    G = nx.Graph([(0, 1)]); G.add_nodes_from([2, 3])
    g = en.Graph(G, {k: 'Gus' for k in G.nodes})
    P = np.array([[0.0, 0.0], [200.0, 0.0], [100.0, 0.0], [102.0, 1.0]])   # 2 on edge 0-1, 3 overlapping 2
    stats = pj.project(g, P)
    m = en.measure(G, {k: tuple(P[k]) for k in G.nodes}, {k: 'Gus' for k in G.nodes})
    assert m['clash'] == 0 and m['node_edge'] == 0, (m, stats)
    fixed = np.array([True, True, False, False])
    P2 = np.array([[0.0, 0.0], [10.0, 0.0], [5.0, 5.0], [5000.0, 0.0]])
    c = P2.mean(0)
    pj.project(g, P2, shape='circle', area=1e6, fixed=fixed)
    assert (P2[:2] == [[0.0, 0.0], [10.0, 0.0]]).all()                      # fixed nodes never move
    assert math.isclose(en.gauge('circle')(P2[3] - c) / 1e3, 1)             # the far node is on the outline


if __name__ == '__main__':
    for name, f in list(globals().items()):
        if name.startswith('test_'): f(); print('ok', name)
