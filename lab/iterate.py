# Lay out the sample and the test set with one or more variants, side by side with the presets that aren't this
# energy (classic: grafeo-ui's ForceAtlas2; stress: Graphviz neato; multilevel: Graphviz sfdp); writes lab2.json
# for layout-lab.html.
#   python iterate.py "defaults=" "more-siblings=sibling=30,fan=1" [--steps 1000] [--graphs sample,grid]
#                     [--preview DIR]
# A variant is NAME=key=value,key=value. Keys: a term's raw weight (cross=10720), its dial from 0 to 1 (dial.cross=0.8),
# compactness=0..1, shape=circle|square|triangle|rect:<aspect> and preset=<energy.PRESETS name>; what's left out keeps its default (energy.WEIGHTS,
# energy.COMPACTNESS, energy.DEFAULT_SHAPE).
# --preview DIR (or LAB_PREVIEW): also copy lab2.json there, for a page served from that folder.
import json, math, os, pickle, random, shutil, subprocess, sys, time
from multiprocessing import Pool
import numpy as np, networkx as nx
import energy as en, modes as md, project as pj, space

# The presets, in the order the page shows them (energy.PRESETS plus the three that aren't this energy)
ORDER = ['classic', 'kosmeo', 'tight', 'spectral', 'compact', 'smooth', 'stress', 'multilevel']
HERE = os.path.dirname(os.path.abspath(__file__)) + '/'
OUT = HERE + 'lab2.json'


def graphs():
    d = json.load(open(HERE + 'sample.json'))
    S = nx.Graph(); S.add_nodes_from((n['key'], {'type': n['label']}) for n in d['nodes'])
    for a, b, t in d['edges']: S.add_edge(a, b, type=t)
    out = {'sample': (S, {n['key']: n['name'] for n in d['nodes']})}
    def named(G):
        G = nx.convert_node_labels_to_integers(G)
        G = nx.relabel_nodes(G, {i: f'n{i}' for i in G.nodes})
        return G, {k: f'Node {k[1:]}' for k in G.nodes}
    out['grid'] = named(nx.grid_2d_graph(5, 6))
    out['tree'] = named(nx.random_labeled_tree(30, seed=2))
    C = nx.random_partition_graph([8, 8, 8, 8], 0.35, 0.02, seed=5)
    for i, part in enumerate(C.graph['partition']):
        for k in part: C.nodes[k]['type'] = f'Group {"ABCD"[i]}'
    out['clustered'] = named(C)
    out['sparse'] = named(nx.gnm_random_graph(36, 60, seed=4))
    F = nx.florentine_families_graph(); out['florentine'] = (F, {k: k for k in F.nodes})
    K = nx.karate_club_graph(); nx.set_node_attributes(K, {k: v for k, v in K.nodes(data='club')}, 'type')
    K = nx.relabel_nodes(K, {i: f'm{i}' for i in K.nodes})
    out['karate'] = (K, {k: f'Member {k[1:]}' for k in K.nodes})
    return out


def at_scale(pos, edges=None):
    """Drawn at its own size, its corner at the margin; with edges, first scaled to a mean edge length of L (for
    layouts in other units, such as Graphviz's)."""
    P = np.array(list(pos.values()), float)
    if edges:
        ix = {k: i for i, k in enumerate(pos)}
        P = P * (en.L / np.mean([np.hypot(*(P[ix[a]] - P[ix[b]])) for a, b in edges]))
    P = P - P.min(0) + 36
    return {k: (float(p[0]), float(p[1])) for k, p in zip(pos, P)}


def box_of(pos):
    P = np.array(list(pos.values())); lo, hi = P.min(0), P.max(0)
    return (float(lo[0]), float(lo[1]), float(hi[0]), float(hi[1]))


def fit_aspect(pos, frame):
    """Into the frame keeping the aspect, centred: what the page draws."""
    x0, y0, x1, y1 = frame
    P = np.array(list(pos.values()), float); lo, hi = P.min(0), P.max(0); span = np.where(hi - lo == 0, 1, hi - lo)
    s = min((x1 - x0) / span[0], (y1 - y0) / span[1])
    off = np.array([x0 + (x1 - x0 - span[0] * s) / 2, y0 + (y1 - y0 - span[1] * s) / 2])
    return {k: tuple(map(float, off + (np.array(p) - lo) * s)) for k, p in pos.items()}


def graphviz(G, prog):
    keys = list(G.nodes)
    dot = 'graph { ' + ' '.join(f'n{i};' for i in range(len(keys))) + ' ' + ' '.join(f'n{keys.index(a)} -- n{keys.index(b)};' for a, b in G.edges) + ' }'
    out = subprocess.run([prog, '-Tplain'], input=dot, capture_output=True, text=True, check=True).stdout
    pos = {}
    for line in out.splitlines():
        p = line.split()
        if p and p[0] == 'node': pos[keys[int(p[1][1:])]] = (float(p[2]), -float(p[3]))
    return pos


def forceatlas2(G):
    """grafeo-ui's layout: ForceAtlas2 with graphology's inferred settings (scaling 10, gravity 0.05, strong gravity)
    from grafeo-ui's seed spiral, for its reduced-motion iteration count, max(50, min(300, 60000 / n)). networkx's
    ForceAtlas2 stands in for graphology's, so the look matches, not the exact positions."""
    keys = list(G.nodes); n = len(keys)
    spiral = {k: np.array([10 * math.sqrt(i) * math.cos(i * 2.39996), 10 * math.sqrt(i) * math.sin(i * 2.39996)]) for i, k in enumerate(keys)}
    pos = nx.forceatlas2_layout(G, pos=spiral, max_iter=int(max(50, min(300, 60000 / n))), scaling_ratio=10,
                                gravity=0.05, strong_gravity=True, seed=7)
    return {k: (float(p[0]), float(p[1])) for k, p in pos.items()}


def start_of(name, G, labels, centred=True):
    """The planned start for a graph, computed once: it does not depend on the weights."""
    path = HERE + f'start-{name}{"" if centred else "-plain"}.pkl'
    if os.path.exists(path): return pickle.load(open(path, 'rb'))
    g = en.Graph(G, labels)
    P = en.planar_start(g, en.frame_of(g.n), random.Random(7), centred=centred) if g.m else None
    pickle.dump(P, open(path, 'wb')); return P


def types(G):
    node_type = {k: G.nodes[k].get('type') for k in G.nodes}
    edge_type = {}
    for a, b, t in G.edges(data='type'): edge_type[(a, b)] = edge_type[(b, a)] = t
    return node_type, edge_type


def parse_variant(spec):
    """NAME=... options as layout keyword arguments: weights, dials, shape, compactness."""
    opts = {'weights': {}, 'dials': {}}
    for kv in filter(None, spec.split(',')):
        k, _, v = kv.partition('=')
        if k == 'preset':
            p = en.PRESETS[v]   # a preset first; later keys override it
            opts['weights'].update(p.get('weights', {})); opts['dials'].update(p.get('dials', {}))
            opts.update({o: p[o] for o in ('shape', 'compactness', 'start') if o in p})
        elif k == 'shape': en.gauge(v); opts['shape'] = v
        elif k == 'compactness':
            opts['compactness'] = float(v)
            if not 0 <= opts['compactness'] <= 1: raise ValueError(f'compactness {v} is outside 0..1')
        elif k == 'start': opts['start'] = v   # planar (centred, default), plain, spectral or spectral-norm
        elif k == 'steps': opts['steps'] = int(v)   # annealing steps per node for this variant (0: start, scale, projection)
        elif k == 'project': opts['project'] = v not in ('0', 'off', 'no')
        elif k == 'push': opts['push'] = v not in ('0', 'off', 'no')
        elif k.startswith('dial.'): opts['dials'][k[5:]] = float(v)
        else: opts['weights'][k] = float(v)
    en.dialled(en.WEIGHTS, opts['dials'], opts['weights'])   # unknown names and dials out of range fail here
    return opts


def mode_job(args):
    name, lname, pos, opts = args
    G, labels = graphs()[name]
    nt, et = types(G)
    t = time.time()
    half = md.two_half(G, labels, pos, nt, et, box_of(pos), opts.get('weights'), dials=opts.get('dials'),
                       shape=opts.get('shape', en.DEFAULT_SHAPE))
    try: free = space.space3d(G, labels, pos)
    except np.linalg.LinAlgError as e: free = {'error': f'free 3D failed: {e}'}   # kept as a result, so one failure loses nothing else
    return name, lname, {'two_half': half, 'depth': md.depth(G, pos), 'space': free, 'seconds': round(time.time() - t, 1)}


def rust_layout(G, labels, start, opts, steps, seed=7):
    """The same layout on the Rust engine (the kosmeo package): the lab's captions, edge types and options,
    `start` as positions (the planar start, which Rust doesn't build yet) or "spectral". Returns the positions by key
    and the engine's measures, target and floor (L^2 per node) and missed goals."""
    import kosmeo
    keys = list(G.nodes); ix = {k: i for i, k in enumerate(keys)}
    types = sorted({t for _, _, t in G.edges(data='type') if t is not None})
    out = kosmeo.layout(
        len(keys), [(ix[a], ix[b]) for a, b in G.edges], 'kosmeo', seed,
        captions=[(en.CHAR * len(labels[k]), en.CAP_H) for k in keys],
        edge_types=[types.index(t) if t in types else 0 for _, _, t in G.edges(data='type')],
        start=start if isinstance(start, str) else [tuple(map(float, p)) for p in start],
        dials=opts.get('dials') or None, term_weights=opts.get('weights') or None,
        compactness=opts.get('compactness', en.COMPACTNESS), steps_per_node=steps, project=opts.get('project', True))
    out['pos'] = {k: tuple(p) for k, p in zip(keys, out['positions'])}
    return out


def job(args):
    name, vname, opts, steps = args
    G, labels = graphs()[name]
    t = time.time()
    # What is saved holds every option the run took, the start and engine included, so a regeneration reruns it as is
    saved = {**opts, 'start': opts.get('start', 'planar'), 'engine': opts.get('engine', 'python')}
    opts = dict(opts); start = opts.pop('start', 'planar'); steps = int(opts.pop('steps', steps))
    if opts.pop('engine', 'python') == 'rust':
        P = 'spectral' if start.startswith('spectral') else start_of(name, G, labels, start != 'plain')
        out = rust_layout(G, labels, P, opts, steps)
        return name, vname, saved, steps, out['pos'], round(time.time() - t, 1), [], (out['target'], out['floor']), None, None
    if start.startswith('spectral'):
        # Spectral positions at the target area, so the scale steps only fine-tune
        g = en.Graph(G, labels); P = en.spectral_start(g, normalised=start == 'spectral-norm')
        P = P * math.sqrt(en.target_area(g, opts.get('compactness', en.COMPACTNESS)) / max(en.shape_area(P, opts.get('shape', en.DEFAULT_SHAPE)), 1e-9))
    else:
        P = start_of(name, G, labels, start != 'plain')
    pos = en.layout(G, labels, steps_per_node=steps, start=P, **opts)
    target = en.layout.target / len(pos) / en.L ** 2 if en.layout.target else None
    if target: target = (target, en.layout.floor / len(pos) / en.L ** 2)
    return name, vname, saved, steps, pos, round(time.time() - t, 1), en.layout.scales, target, en.layout.projection, en.layout.before


def order_layouts(lab, names):
    """The layouts of the graphs `names` in the page's order (ORDER first, the rest after, as they were); a graph the
    run didn't touch keeps its order, so its bytes stay the same."""
    for name in names:
        row = lab['graphs'][name]
        row['layouts'] = dict(sorted(row['layouts'].items(), key=lambda kv: ORDER.index(kv[0]) if kv[0] in ORDER else len(ORDER)))


def main():
    argv = sys.argv[1:]
    steps = 1000; only = None; variants = []
    preview = os.environ.get('LAB_PREVIEW'); out = OUT; modes = True; engine = 'python'
    while argv:
        a = argv.pop(0)
        if a == '--steps': steps = int(argv.pop(0))
        elif a == '--graphs': only = argv.pop(0).split(',')
        elif a == '--preview': preview = argv.pop(0)
        elif a == '--out': out = argv.pop(0)
        elif a == '--no-modes': modes = False
        elif a == '--engine':
            engine = argv.pop(0)
            if engine not in ('python', 'rust'): sys.exit(f'--engine {engine}: python or rust')
        elif a.startswith('--'): sys.exit(f'unknown option {a}')
        else:
            vname, _, spec = a.partition('=')
            try: variants.append((vname, parse_variant(spec)))
            except (KeyError, ValueError) as e: sys.exit(f'variant {vname}: {e}')
    # The Rust engine has no shape, push or normalised spectral start: refuse them rather than run without them
    if engine == 'rust':
        for vname, w in variants:
            lacking = [o for o in ('shape', 'push') if w.get(o)] + (['start=spectral-norm'] if w.get('start') == 'spectral-norm' else [])
            if lacking: sys.exit(f"variant {vname}: --engine rust doesn't take {', '.join(lacking)}")
    gs = graphs(); only = only or list(gs)
    lab = json.load(open(out)) if os.path.exists(out) else {'weights': en.WEIGHTS, 'graphs': {}}
    lab['weights'] = en.WEIGHTS
    for name in only:
        G, labels = gs[name]
        frame = en.frame_of(G.number_of_nodes())
        row = lab['graphs'].setdefault(name, {'layouts': {}})
        row.update(nodes=[{'key': k, 'name': labels[k]} for k in G.nodes], edges=[list(e) for e in G.edges], frame=frame)
        def add(vname, pos, own=False, **info):
            pos = at_scale(pos, None if own else list(G.edges))
            row['layouts'][vname] = {'pos': pos, 'measure': en.measure(G, pos, labels), **info}
        # Every stored layout measured again, so measures added since compare across all of them
        for l in row['layouts'].values():
            kept = {k: l['measure'][k] for k in ('seconds', 'target', 'floor') if k in l.get('measure', {})}
            l['measure'] = en.measure(G, l['pos'], labels, l.get('options', {}).get('shape', en.DEFAULT_SHAPE)) | kept
        if 'classic' not in row['layouts']:
            add('classic', forceatlas2(G), note="grafeo-ui's ForceAtlas2 (inferred settings, its seed spiral, its reduced-motion iterations)")
        if 'stress' not in row['layouts']: add('stress', graphviz(G, 'neato'), note='Graphviz neato')
        if 'multilevel' not in row['layouts']: add('multilevel', graphviz(G, 'sfdp'), note='Graphviz sfdp')
        for vname, _ in variants: row['layouts'].pop(vname, None)
    jobs = [(name, vname, {**w, 'engine': engine}, steps) for name in only for vname, w in variants]
    with Pool(min(len(jobs), 15) or 1) as pool:
        for name, vname, opts, st, pos, secs, scales, target, projection, before in pool.imap_unordered(job, jobs):
            G, labels = gs[name]
            pos = at_scale(pos)
            m = en.measure(G, pos, labels, opts.get('shape', en.DEFAULT_SHAPE)); m['seconds'] = secs
            if isinstance(target, tuple): target, m['floor'] = target[0], round(target[1], 2)
            if target: m['target'] = round(target, 2)
            shape = opts.get('shape', en.DEFAULT_SHAPE); P = np.array(list(pos.values()))
            outside = int((en.gauge(shape)(P - P.mean(0)) / math.sqrt(target * len(P)) / en.L > 1.05).sum()) if target else 0
            lab['graphs'][name]['layouts'][vname] = {'pos': pos, 'measure': m, 'options': opts, 'steps': st, 'scales': scales,
                                                     'projection': projection, 'before': before, 'missed': pj.missed(m, outside),
                                                     'weights': en.dialled(en.WEIGHTS, opts['dials'], opts['weights']),
                                                     'changed': {**opts['weights'], **{f'dial.{k}': v for k, v in opts['dials'].items()},
                                                                 **{k: opts[k] for k in ('shape', 'compactness') if k in opts}}}
            print(f'{name:10} {vname:16}', {k: (float(v) if isinstance(v, np.floating) else v) for k, v in m.items()}, flush=True)
    order_layouts(lab, only)
    json.dump(lab, open(out, 'w'), default=float)   # the layouts are saved before the modes run
    # The 2.5D and 3D modes of every layout that has none yet
    mjobs = [(name, lname, l['pos'], l.get('options', {})) for name in only for lname, l in lab['graphs'][name]['layouts'].items() if modes and 'modes' not in l]
    with Pool(min(len(mjobs), 15) or 1) as pool:
        for name, lname, m in pool.imap_unordered(mode_job, mjobs):
            lab['graphs'][name]['layouts'][lname]['modes'] = m
            h, z = m['two_half'], m['depth']
            print(f'{name:10} {lname:16} 2.5D', (h['pick'] or {}).get('type'), h.get('crossings_fg_before'), '->', h.get('crossings_fg'),
                  'move', h.get('mean_move'), '| 3D', z['separated'], 'of', z['crossings'], 'separated, least', z['least'], '| free 3D', {k: v for k, v in m['space'].items() if k != 'pos3'}, f"({m['seconds']} s)", flush=True)
    json.dump(lab, open(out, 'w'), default=float)
    if preview: shutil.copy(out, os.path.join(preview, 'lab2.json'))


if __name__ == '__main__':
    main()
