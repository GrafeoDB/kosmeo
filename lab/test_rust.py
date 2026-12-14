# Checks that the Rust engine (the kosmeo Python package) lands where the lab does, and is deterministic.
# Build and install the package first: maturin build --release in crates/bindings/python, then install the wheel.
# Run: python test_rust.py
import numpy as np
import energy as en
import iterate as it

STEPS = 300


def rust_layout(name, seed=7, **options):
    G, labels = it.graphs()[name]
    return it.rust_layout(G, labels, it.start_of(name, G, labels), dict(options), STEPS, seed)


def positions(out):
    return np.array(list(out['pos'].values()))


def test_rust_is_deterministic():
    # Each seed gives the same positions twice, and the seed is used: two seeds give two layouts
    for seed in (1, 7, 42):
        assert np.array_equal(positions(rust_layout('sample', seed)), positions(rust_layout('sample', seed))), seed
    assert not np.array_equal(positions(rust_layout('sample', 1)), positions(rust_layout('sample', 42)))


# The lab on the sample at STEPS with seeds 1 to 5: its area per node in L^2 and its crossings. Recorded, as a lab run
# is slow: en.layout(G, labels, steps_per_node=STEPS, start=it.start_of('sample', G, labels), seed=seed)
LAB_AREA = [4.66, 5.64, 6.20, 5.64, 6.82]
LAB_CROSSINGS = [10, 9, 7, 7, 11]


def test_rust_matches_the_lab_on_the_sample():
    # Over seeds: the room checks grow the area in steps of a tenth, so two runs of either differ by up to twice
    G, labels = it.graphs()['sample']
    g = en.Graph(G, labels)
    runs = [rust_layout('sample', seed) for seed in range(1, 10)]
    for run in runs:
        assert en.hard_overlaps(np.array([run['pos'][k] for k in g.keys]), g) == 0
        assert abs(run['measures']['area'] / run['target'] - 1) < 0.02
    area = np.median([run['target'] for run in runs])
    assert min(LAB_AREA) <= area <= max(LAB_AREA), area
    crossings = np.mean([en.measure(G, run['pos'], labels)['crossings'] for run in runs])
    assert crossings <= np.mean(LAB_CROSSINGS) + 1, crossings


if __name__ == '__main__':
    for name, f in list(globals().items()):
        if not name.startswith('test_'): continue
        f(); print('ok', name)
