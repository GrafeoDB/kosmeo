# Checks the graphs export_graphs.py writes for the README gallery and the site's live stage. Run: python test_export_graphs.py
import json
import os
import tempfile

import export_graphs as ex
import fixtures as fx
from test_graphs import UI


def written(out):
    ex.main(out)
    return {n: open(os.path.join(out, n), 'rb').read() for n in sorted(os.listdir(out))}


def test_the_three_graphs_are_written_twice_alike():
    with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
        first = written(a)
        assert sorted(first) == ['clustered-1000.json', 'folders.json', 'sample.json']
        assert first == written(b)


def test_clustered_is_the_shared_ladders_1k_graph():
    with tempfile.TemporaryDirectory() as out:
        g = json.loads(written(out)['clustered-1000.json'])
    labels, edges = fx.clustered(1000, 4000)
    pairs = [[a, b] for a, b, _ in edges]
    assert g['edges'] == [v for p in pairs for v in p]
    assert ' | '.join(f'{a}>{b} {t[0]}' for a, b, t in edges[:10]) == UI[(1000, 4000)][0]
    assert g['hash'] == f'{fx.edge_hash([(a, b) for a, b in pairs]):016x}'
    assert g['nodeType'] == labels and g['types'] == fx.LABELS


def test_sample_and_folders_sizes():
    with tempfile.TemporaryDirectory() as out:
        files = written(out)
    sample, folders = json.loads(files['sample.json']), json.loads(files['folders.json'])
    assert (len(sample['nodeType']), len(sample['edges']) // 2) == (34, 67)
    assert sample['labels'][sample['nodeType'].index(sample['types'].index('Person'))] == 'Richard'
    assert (len(folders['nodeType']), len(folders['edges']) // 2) == (380, 379)
    targets = set(folders['edges'][1::2])
    assert folders['root'] not in targets and len(targets) == 379  # one root, every other node has one parent


if __name__ == '__main__':
    for name, f in list(globals().items()):
        if name.startswith('test_'): f(); print('ok', name)
