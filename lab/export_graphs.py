# Writes the graphs the README gallery (scripts/gallery.mjs) and the site's live stage (docs/assets/stage.js) draw, so
# both show the same graphs: the home sample, the shared ladder's clustered 1,000-node graph and the grafeo folder tree.
# Run again after changing a source graph: python export_graphs.py
import json
import os
import sys

import fixtures as fx

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '..', 'docs', 'assets', 'graphs')


def graph(name, types, node_type, labels, pairs, root=None):
    """{name, types, nodeType, labels, edges (flat source,target pairs), root, hash (FNV-1a 64 of the pairs)}."""
    return {
        'name': name, 'types': types, 'nodeType': node_type, 'labels': labels,
        'edges': [v for p in pairs for v in p], 'root': root, 'hash': f'{fx.edge_hash(pairs):016x}',
    }


def sample():
    with open(os.path.join(HERE, 'sample.json'), encoding='utf-8') as f:
        d = json.load(f)
    ix = {n['key']: i for i, n in enumerate(d['nodes'])}
    types = sorted({n['label'] for n in d['nodes']})
    pairs = [(ix[a], ix[b]) for a, b, _ in d['edges']]
    return graph('sample', types, [types.index(n['label']) for n in d['nodes']], [n['name'] for n in d['nodes']], pairs)


def clustered():
    labels, edges = fx.clustered(1000, 4000)
    return graph('clustered-1000', fx.LABELS, labels, [], [(a, b) for a, b, _ in edges])


def folders():
    base = os.path.join(HERE, 'data', 'folders-grafeo')
    with open(base + '.names.txt', encoding='utf-8') as f:
        names = f.read().splitlines()
    with open(base + '.edges.txt', encoding='utf-8') as f:
        pairs = [tuple(map(int, line.split())) for line in f if line.strip()]
    targets = {b for _, b in pairs}
    root = next(i for i in range(len(names)) if i not in targets)
    depth = [0 if i == root else n.count('/') + 1 for i, n in enumerate(names)]
    types = [f'depth {d}' for d in range(max(depth) + 1)]
    return graph('folders', types, depth, [n.rsplit('/', 1)[-1] for n in names], pairs, root)


def main(out=OUT):
    os.makedirs(out, exist_ok=True)
    for g in (sample(), clustered(), folders()):
        with open(os.path.join(out, g['name'] + '.json'), 'w', encoding='utf-8', newline='\n') as f:
            f.write(json.dumps(g, separators=(',', ':'), ensure_ascii=False) + '\n')
    print('wrote', os.path.normpath(out))


if __name__ == '__main__':
    main(*sys.argv[1:])
