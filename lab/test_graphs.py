# Checks the shared test graphs (the test-graphs note) in fixtures.py against grafeo-ui's clustered vectors and the
# published gnm rules. Run: python test_graphs.py
import fixtures as fx

UI = {  # grafeo-ui's largeResult vectors (node 22.20, 2026-11-30): first ten edges, self-loops, repeated pairs
    (1000, 4000): ('848>799 S | 860>863 L | 624>636 L | 105>440 S | 450>452 L | 286>292 L | 752>754 L | 371>264 S | 216>701 S | 88>107 L', 1, 248),
    (3000, 12000): ('2245>2264 L | 2558>2560 L | 1984>1990 L | 410>430 L | 2856>2865 L | 2446>2450 L | 2056>2071 L | 2852>2860 L | 439>2146 S | 2349>2621 S', 1, 732),
    (5000, 20000): ('1365>2864 S | 864>872 L | 2569>2574 L | 1075>1088 L | 3475>3476 L | 3036>3053 L | 3995>2503 S | 70>2917 S | 1890>1906 L | 3355>3363 L', 0, 1190),
    (9001, 36004): ('2454>7701 S | 943>948 L | 3589>3605 L | 4140>4145 L | 7728>7748 L | 4523>4525 L | 5964>1297 S | 5424>3707 S | 5683>5701 L | 2530>474 S', 1, 2206),
    (1000, 25000): ('278>295 L | 593>600 L | 729>748 L | 54>74 L | 371>384 L | 224>241 L | 165>222 S | 590>602 L | 467>486 L | 356>358 L', 6, 7398),
}


def test_clustered_matches_grafeo_ui():
    for size, (ten, loops, repeats) in UI.items():
        labels, edges = fx.clustered(*size)
        assert ' | '.join(f'{a}>{b} {t[0]}' for a, b, t in edges[:10]) == ten, size
        pairs = [(a, b) for a, b, _ in edges]
        assert (sum(a == b for a, b in pairs), len(pairs) - len(set(pairs))) == (loops, repeats), size


# Computed here and by the Rust crate (2026-12-01), confirmed by grafeo-ui (2026-12-03): first ten edges and hash per family
PUBLISHED = {
    (20000, 80000): (
        '14835-15867 | 7884-16094 | 12895-19351 | 13662-412 | 19402-4037 | 6426-12045 | 10686-449 | 16709-5987 | 344-18855 | 3748-18601',
        0xC6E1D521741BDF01,
        '12737>12741 L | 239>9173 S | 16211>3694 S | 15774>15780 L | 7168>559 S | 8464>8483 L | 16356>14880 S | 15907>8873 S | 13309>13326 L | 16396>16399 L',
        0x02130CEC8026BE49,
    ),
}


def test_20k_matches_its_published_vectors():
    for size, (gnm_ten, gnm_hash, clustered_ten, clustered_hash) in PUBLISHED.items():
        g = fx.gnm(*size)
        assert ' | '.join(f'{a}-{b}' for a, b in g[:10]) == gnm_ten and fx.edge_hash(g) == gnm_hash, size
        _, edges = fx.clustered(*size)
        assert ' | '.join(f'{a}>{b} {t[0]}' for a, b, t in edges[:10]) == clustered_ten, size
        assert fx.edge_hash(edges) == clustered_hash, size


def test_gnm_has_distinct_edges_and_no_loops():
    for nodes, edges in fx.LADDER:
        g = fx.gnm(nodes, edges)
        assert len(g) == edges and all(a != b for a, b in g)
        assert len({(min(a, b), max(a, b)) for a, b in g}) == edges


def test_fnv1a_matches_its_published_vectors():
    assert fx.fnv1a(b'') == 0xCBF29CE484222325 and fx.fnv1a(b'a') == 0xAF63DC4C8601EC8C


if __name__ == '__main__':
    for name, f in list(globals().items()):
        if name.startswith('test_'): f(); print('ok', name)
