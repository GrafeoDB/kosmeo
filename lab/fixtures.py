# Export the lab's sample graph and the energy's values on it as plain-text fixtures for the Rust energy crate's
# parity tests (crates/kosmeo-energy/tests/fixtures/). Run again after changing the energy:
#   python fixtures.py
import os
import numpy as np
import energy as en
import iterate as it

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'crates', 'kosmeo-energy', 'tests', 'fixtures')


def main():
    G, labels = it.graphs()['sample']
    g = en.Graph(G, labels)
    P = np.array(it.start_of('sample', G, labels), float)
    sc = en.Scene(g, P.copy(), {})
    types = sorted({t for _, _, t in G.edges(data='type')})
    lines = ['# Exported by lab/fixtures.py from the lab sample graph; do not edit by hand', f'n {g.n}']
    lines += [f'caption {w:.17g} {en.CAP_H:.17g}' for w in g.W]
    ix = {k: i for i, k in enumerate(g.keys)}
    lines += [f'edge {ix[a]} {ix[b]} {types.index(t)}' for a, b, t in G.edges(data='type')]
    lines += [f'start {x:.17g} {y:.17g}' for x, y in P]
    c = {k: g.norm[t] for t, k in [('node', 'nodes'), ('cross', 'edges'), ('stress', 'pairs'), ('repel', 'all_pairs'), ('sibling', 'sibling'), ('centre', 'importance')]}
    lines.append('norm ' + ' '.join(f'{c[k]:.17g}' for k in ['nodes', 'edges', 'pairs', 'all_pairs', 'sibling', 'importance']))
    lines += [f'importance {x:.17g}' for x in g.imp]
    lines.append(f'scene {sc.unit:.17g} {sc.area:.17g}')
    lines += [f'local {sc.local(v):.17g}' for v in range(g.n)]
    os.makedirs(OUT, exist_ok=True)
    with open(os.path.join(OUT, 'sample.txt'), 'w', encoding='utf-8', newline='\n') as f:
        f.write('\n'.join(lines) + '\n')
    print(f'wrote {len(lines)} lines to {os.path.normpath(OUT)}')


# The shared test graphs (the test-graphs note): gnm on SplitMix64 and grafeo-ui's clustered largeResult. The Rust
# crate kosmeo-test-graphs implements the same; test_graphs.py checks both against the published vectors.
M64 = (1 << 64) - 1
M32 = (1 << 32) - 1
LADDER = [(1000, 4000), (3000, 12000), (5000, 20000), (9001, 36004), (20000, 80000), (1000, 25000)]
LABELS = ['Person', 'Company', 'City', 'Product', 'Event', 'Topic', 'Team', 'Paper', 'Venue', 'Tag']


def seed(nodes, edges):
    return (nodes * 31 + edges) & M32


def splitmix64(state):
    """Yields SplitMix64 outputs from `state`."""
    while True:
        state = (state + 0x9E3779B97F4A7C15) & M64
        z = state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        yield z ^ (z >> 31)


def gnm(nodes, edges):
    """`edges` distinct edges without loops, pairs drawn as below(nodes) twice (multiply-shift), in drawing order."""
    assert edges <= nodes * (nodes - 1) // 2
    draw = splitmix64(seed(nodes, edges))
    seen, out = set(), []
    while len(out) < edges:
        a, b = (next(draw) * nodes) >> 64, (next(draw) * nodes) >> 64
        if a != b and (min(a, b), max(a, b)) not in seen:
            seen.add((min(a, b), max(a, b)))
            out.append((a, b))
    return out


def mulberry32(state):
    """Yields grafeo-ui's mulberry32 floats in [0, 1)."""
    while True:
        state = (state + 0x6D2B79F5) & M32
        t = state
        t = ((t ^ (t >> 15)) * (t | 1)) & M32
        t = t ^ ((t + (((t ^ (t >> 7)) * (t | 61)) & M32)) & M32)
        yield (t ^ (t >> 14)) / 4294967296.0


def clustered(nodes, edges):
    """grafeo-ui's largeResult: (labels as indices into LABELS, [(source, target, 'LINKS' | 'SEES')])."""
    import math
    draw = mulberry32(seed(nodes, edges))
    labels = [min(9, math.floor(-math.log(1 - next(draw)) * 2.2)) for _ in range(nodes)]
    out = []
    for _ in range(edges if nodes else 0):
        source = math.floor(next(draw) * nodes)
        if next(draw) < 0.8:
            out.append((source, (source + 1 + math.floor(next(draw) * 20)) % nodes, 'LINKS'))
        else:
            out.append((source, math.floor(next(draw) * nodes), 'SEES'))
    return labels, out


def fnv1a(data):
    h = 0xCBF29CE484222325
    for byte in data:
        h = ((h ^ byte) * 0x100000001B3) & M64
    return h


def edge_hash(edges):
    """FNV-1a 64 over one `source,target` line per edge (each ended by a newline), or `source,target,TYPE`."""
    return fnv1a(''.join(','.join(map(str, e)) + chr(10) for e in edges).encode())


if __name__ == '__main__':
    main()
