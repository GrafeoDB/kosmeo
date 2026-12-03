# Checks that the Rust engine (the kosmeo Python package) lands where the lab does, and is deterministic.
# Build and install the package first: maturin build --release in crates/bindings/python, then install the wheel.
# Run: python test_rust.py
import numpy as np
import energy as en
import iterate as it

STEPS = 300


def rust_layout(name, **options):
    G, labels = it.graphs()[name]
    return it.rust_layout(G, labels, it.start_of(name, G, labels), dict(options), STEPS)


def test_rust_is_deterministic():
    a = rust_layout('sample')
    b = rust_layout('sample')
    assert np.array_equal(np.array(list(a['pos'].values())), np.array(list(b['pos'].values())))


def test_rust_matches_the_lab_on_the_sample():
    G, labels = it.graphs()['sample']
    g = en.Graph(G, labels)
    rust = rust_layout('sample')
    lab = en.layout(G, labels, steps_per_node=STEPS, start=it.start_of('sample', G, labels))
    lab_target = en.layout.target / g.n / en.L ** 2   # Rust reports its target per node in L^2 (edge_length 55 = en.L)
    for pos in (rust['pos'], lab):
        P = np.array([pos[k] for k in g.keys])
        assert en.hard_overlaps(P, g) == 0
    m_rust = en.measure(G, rust['pos'], labels)
    m_lab = en.measure(G, lab, labels)
    assert abs(m_rust['crossings'] - m_lab['crossings']) <= 3, (m_rust['crossings'], m_lab['crossings'])
    assert abs(rust['measures']['area'] / rust['target'] - 1) < 0.01
    assert abs(rust['target'] / lab_target - 1) < 0.01, (rust['target'], lab_target)


if __name__ == '__main__':
    for name, f in list(globals().items()):
        if name.startswith('test_'): f(); print('ok', name)
