"""Times one Python layout in a process of its own: `cell.py GRAPH SPEC OUT`, the positions to OUT.0.bin and on, the
rest to stdout as JSON. The same rules as js/cell.ts: the library's own graph object is built before the clock starts,
the first run is the cold one, then one warm run a seed, or with a budget the iterations that fill it."""

import array
import importlib.metadata
import json
import math
import random
import sys
import time

from core import one_core
from peak import peak_mb

# The calibration stops once a run is this close to the budget, or after this many tries
CLOSE, TRIES = 0.05, 6
# igraph's layouts that read an edge as parent to child
DIRECTED = ("sugiyama", "reingold_tilford", "reingold_tilford_circular")
# Between siblings and between layers where the caller sets it, as js/layouts.ts gives d3-hierarchy
GRID = (28, 55)


def rim(n):
    """The radius that puts `n` nodes on a circle with neighbours as far apart as siblings."""
    return GRID[0] / (2 * math.sin(math.pi / max(n, 2)))


def kosmeo(preset, **options):
    def load():
        import kosmeo as k

        def make(n, edges, dims, seed, _iterations, **given):
            return lambda: k.layout(
                n, edges, preset, seed, dimensions=dims, measures=False, **options, **given
            )["positions"]

        return make

    return load


def networkx(layout):
    def load():
        import networkx as nx

        def make(n, edges, dims, seed, iterations):
            graph = nx.empty_graph(n)
            graph.add_edges_from(edges)
            run = {
                "spring": lambda: nx.spring_layout(
                    graph, dim=dims, seed=seed, iterations=iterations or 50
                ),
                "forceatlas2": lambda: nx.forceatlas2_layout(
                    graph, dim=dims, seed=seed, max_iter=iterations or 100
                ),
                "kamada-kawai": lambda: nx.kamada_kawai_layout(graph, dim=dims),
                "circular": lambda: nx.circular_layout(graph, scale=rim(n)),
            }[layout]
            return lambda: [p for _, p in sorted(run().items())]

        return make

    return load


def igraph(layout):
    def load():
        import igraph as ig

        def make(n, edges, dims, seed, iterations):
            graph = ig.Graph(n, edges, directed=layout in DIRECTED)
            ig.set_random_number_generator(random.Random(seed))
            given = (
                {"dim": dims} if layout in ("drl", "fruchterman_reingold", "kamada_kawai") else {}
            )
            if iterations:
                given["niter"] = iterations
            if layout == "sugiyama":
                given |= {"hgap": GRID[0], "vgap": GRID[1]}

            def run():
                # Sugiyama adds the long edges' bends after the nodes
                at = graph.layout(layout, **given).coords[:n]
                # The caller scales a tree on a grid of 1 by 1, one with rings 1 apart and a circle of radius 1
                if layout == "reingold_tilford":
                    return [(x * GRID[0], y * GRID[1]) for x, y in at]
                if layout in ("circle", "reingold_tilford_circular"):
                    scale = rim(n) if layout == "circle" else GRID[1]
                    return [(x * scale, y * scale) for x, y in at]
                return at

            return run

        return make

    return load


def s_gd2(sparse):
    def load():
        import numpy as np
        import s_gd2 as sgd

        def make(n, edges, _dims, seed, _iterations):
            a, b = np.array(edges, dtype=np.int32).T
            if sparse:
                return lambda: sgd.layout_sparse(a, b, min(200, n), random_seed=seed)
            return lambda: sgd.layout(a, b, random_seed=seed)

        return make

    return load


def egraph(solver):
    def load():
        import egraph as eg
        import numpy as np

        def make(n, edges, dims, seed, iterations):
            # Both directions of every edge, in CSR form
            both = np.array(edges, dtype=np.uint32)
            both = np.concatenate([both, both[:, ::-1]])
            both = both[np.lexsort((both[:, 1], both[:, 0]))]
            starts = np.searchsorted(both[:, 0], np.arange(n + 1)).astype(np.uint32)
            graph = eg.Graph.from_csr(starts, both[:, 1].copy())
            target = eg.TargetKind.Layout3d if dims == 3 else eg.TargetKind.Layout2d
            given = {
                "target": target,
                "seed": seed,
                **({"iterations": iterations} if iterations else {}),
            }
            build = {
                "full SGD": eg.SgdSolver.full,
                "sparse SGD": eg.SgdSolver.ortmann_sparse_stress,
                "ForceAtlas2": eg.ForceAtlas2Solver,
            }[solver]

            def run():
                layout = eg.PivotMds(
                    graph, num_pivots=min(50, n), seed=seed, target=target
                ).generate()
                build(graph, **given).run(layout)
                return layout.coords()

            return run

        return make

    return load


def grandalf():
    from grandalf.graphs import Edge, Graph, Vertex
    from grandalf.layouts import SugiyamaLayout

    class View:
        w = h = 14
        xy = (0.0, 0.0)

    def make(n, edges, _dims, _seed, _iterations):
        nodes = [Vertex(i) for i in range(n)]
        for node in nodes:
            node.view = View()
        graph = Graph(nodes, [Edge(nodes[a], nodes[b]) for a, b in edges])

        def run():
            # It lays out one component at a time: side by side, as its documentation leaves to the caller
            right = 0.0
            for component in graph.C:
                layout = SugiyamaLayout(component)
                layout.init_all()
                layout.draw()
                xs = [v.view.xy[0] for v in component.sV]
                shift = right - min(xs)
                for v in component.sV:
                    v.view.xy = (v.view.xy[0] + shift, v.view.xy[1])
                right += max(xs) - min(xs) + 28
            return [node.view.xy for node in nodes]

        return run

    return make


# Each library's layout, and what it needs the caller to know
LIBRARIES = {
    "kosmeo kosmeo": kosmeo("kosmeo"),
    "kosmeo classic": kosmeo("classic"),
    "kosmeo multilevel": kosmeo("multilevel"),
    "kosmeo stress": kosmeo("stress"),
    "kosmeo springs": kosmeo("springs"),
    "kosmeo layered": kosmeo("layered"),
    "kosmeo tree": kosmeo("tree"),
    "kosmeo plain tree": kosmeo("tree", tree_style="tidy", subtree_rows=False, leaf_stacking=False),
    "kosmeo radial": kosmeo("radial"),
    "kosmeo balloon": kosmeo("balloon"),
    "kosmeo circle": kosmeo("circle"),
    "kosmeo focus": kosmeo("focus"),
    "kosmeo grouped": kosmeo("grouped"),
    "NetworkX spring": networkx("spring"),
    "NetworkX ForceAtlas2": networkx("forceatlas2"),
    "NetworkX Kamada-Kawai": networkx("kamada-kawai"),
    "NetworkX circular": networkx("circular"),
    "igraph DrL": igraph("drl"),
    "igraph Fruchterman-Reingold": igraph("fruchterman_reingold"),
    "igraph Kamada-Kawai": igraph("kamada_kawai"),
    "igraph Sugiyama": igraph("sugiyama"),
    "igraph Reingold-Tilford": igraph("reingold_tilford"),
    "igraph Reingold-Tilford circular": igraph("reingold_tilford_circular"),
    "igraph circle": igraph("circle"),
    "s_gd2": s_gd2(False),
    "s_gd2 sparse": s_gd2(True),
    "egraph ForceAtlas2": egraph("ForceAtlas2"),
    "egraph full SGD": egraph("full SGD"),
    "egraph sparse SGD": egraph("sparse SGD"),
    "grandalf": grandalf,
}


def main():
    # Before the library is loaded: some count the cores then
    one_core()
    path, spec, out = sys.argv[1:]
    spec = json.loads(spec)
    with open(path, encoding="utf-8") as file:
        graph = json.load(file)
    n, ends = graph["nodes"], graph["edges"]
    edges = list(zip(ends[::2], ends[1::2], strict=True))
    # The one layout here that takes groups
    given = {"group": graph.get("groups")} if spec["library"] == "kosmeo grouped" else {}

    opened = time.perf_counter()
    make = LIBRARIES[spec["library"]]()
    load_ms = (time.perf_counter() - opened) * 1000

    def once(seed, iterations=None):
        run = make(n, edges, spec["dims"], seed, iterations, **given)
        clock = time.perf_counter()
        positions = run()
        return (time.perf_counter() - clock) * 1000, positions

    cold = iterations = None
    if (budget := spec.get("budgetMs")) is None:
        cold = once(1)
    else:
        iterations = 10
        for _ in range(TRIES):
            ms, _positions = once(1, iterations)
            if abs(ms / budget - 1) < CLOSE:
                break
            iterations = max(1, round(iterations * min(8, budget / max(ms, 0.01))))
    warm, spent = [], cold[0] if cold else 0
    for seed in range(1, spec["repeats"] + 1):
        if spent >= spec["enoughMs"]:
            break
        warm.append(once(seed, iterations))
        spent += warm[-1][0]
    drawn = [positions for _, positions in (warm or [cold])]
    for i, positions in enumerate(drawn):
        with open(f"{out}.{i}.bin", "wb") as file:
            array.array("f", [float(value) for node in positions for value in node]).tofile(file)
    result = {
        "loadMs": load_ms,
        "coldMs": cold and cold[0],
        "warmMs": [ms for ms, _ in warm],
        "iterations": iterations,
        "runs": len(drawn),
        "peakMb": peak_mb(),
    }
    print("\n" + json.dumps(result))


if __name__ == "__main__":
    if sys.argv[1] == "--versions":
        names = ("kosmeo", "networkx", "igraph", "s-gd2", "egraph", "grandalf", "numpy", "scipy")
        print(json.dumps({name: importlib.metadata.version(name) for name in names}))
    else:
        main()
