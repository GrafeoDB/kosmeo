# The 2.5D and 3D modes on top of one 2D layout (the layout doc): 2.5D picks a background type and refines the
# foreground once, held by the stability term; 3D keeps x and y and optimises z alone.
import math
import numpy as np
import networkx as nx
import energy as en

# The foreground gets the room the background leaves: a mean move up to 1.5 L, held by stability rather than a tight cap
# stability 1.7 is 0.05 before normalising (x 34 nodes)
TWO_HALF = dict(stability=1.7, cap=1.5, steps_per_node=300, most_hidden=0.5, derived_per_node=10)
DEPTH = dict(delta=0.5, smooth=0.1, flat=0.01, iters=3000, rate=0.05)   # E_z's weights, lengths in L


def crossing_points(P, E):
    """Each crossing as (e, f, s, t): edges e and f cross at s along e and t along f."""
    out = []
    A, B = P[E[:, 0]], P[E[:, 1]]
    for e in range(len(E)):
        for f in range(e + 1, len(E)):
            if len({*E[e], *E[f]}) < 4: continue
            r, q = B[e] - A[e], B[f] - A[f]
            den = r[0] * q[1] - r[1] * q[0]
            if den == 0: continue
            w = A[f] - A[e]
            s = (w[0] * q[1] - w[1] * q[0]) / den; t = (w[0] * r[1] - w[1] * r[0]) / den
            if 0 < s < 1 and 0 < t < 1: out.append((e, f, s, t))
    return out


def count(P, E): return len(crossing_points(P, E))


def background(G, pos, node_type, edge_type):
    """Every candidate type scored (crossings it removes per edge it hides) and the pick, or None."""
    keys = list(G.nodes); ix = {k: i for i, k in enumerate(keys)}
    P = np.array([pos[k] for k in keys]); E = np.array([(ix[a], ix[b]) for a, b in G.edges]).reshape(-1, 2)
    total = count(P, E)
    cands = []
    for t in sorted(set(node_type.values()) - {None, ''}):
        V = {ix[k] for k, v in node_type.items() if v == t}
        if len(V) > TWO_HALF['most_hidden'] * len(keys): continue
        hid = np.array([a in V or b in V for a, b in E])
        # as Rust's eligible rule (kosmeo-core hide.rs): at most the share of edges too, and one edge left visible
        if not hid.any() or hid.all() or hid.sum() > TWO_HALF['most_hidden'] * len(E): continue
        cands.append(dict(kind='node', type=t, hidden_nodes=len(V), hidden_edges=int(hid.sum()),
                          score=(total - count(P, E[~hid])) / hid.sum()))
    for t in sorted(set(edge_type.values()) - {None, ''}):
        hid = np.array([edge_type[(keys[a], keys[b])] == t for a, b in E])
        if not hid.any() or hid.all() or hid.sum() > TWO_HALF['most_hidden'] * len(E): continue
        cands.append(dict(kind='edge', type=t, hidden_nodes=0, hidden_edges=int(hid.sum()),
                          score=(total - count(P, E[~hid])) / hid.sum()))
    for c in cands: c['score'] = round(float(c['score']), 2)
    cands.sort(key=lambda c: (-c['score'], c['hidden_nodes']))
    pick = cands[0] if cands and cands[0]['score'] > 0 else None
    return pick, cands, total


def two_half(G, labels, pos, node_type, edge_type, frame, weights=None, **opts):
    """opts: dials and shape, passed on to the layout."""
    pick, cands, total = background(G, pos, node_type, edge_type)
    if pick is None: return dict(pick=None, candidates=cands)
    if pick['kind'] == 'node':
        back = {k for k, v in node_type.items() if v == pick['type']}
        hidden = [e for e in G.edges if e[0] in back or e[1] in back]
    else:
        back = set()
        hidden = [e for e in G.edges if edge_type[e] == pick['type']]
    F = G.copy(); F.remove_nodes_from(back); F.remove_edges_from(hidden)
    fkeys = list(F.nodes)
    prev = np.array([pos[k] for k in fkeys], float)
    out = en.layout(F, labels, {**(weights or {}), 'stability': TWO_HALF['stability']}, steps_per_node=TWO_HALF['steps_per_node'], **opts,
                    start=prev.copy(), prev=prev, reach=0.6, frame=frame, cap=3.0)
    Q = np.array([out[k] for k in fkeys])
    # The mean move capped at TWO_HALF['cap'] L: pulled back towards the 2D places when over
    moved = np.hypot(*(Q - prev).T).mean() / en.L
    if moved > TWO_HALF['cap']: Q = prev + (Q - prev) * (TWO_HALF['cap'] / moved); moved = TWO_HALF['cap']
    refined = {k: tuple(map(float, q)) for k, q in zip(fkeys, Q)}
    # Background nodes at their foreground neighbours' centre, or where they were
    places = dict(refined)
    for k in back:
        fn = [refined[u] for u in G.neighbors(k) if u in refined]
        places[k] = tuple(map(float, np.mean(fn, 0))) if fn else pos[k]
    # Derived edges: two foreground nodes joined only through one background node
    derived = []
    for k in back:
        fn = sorted(u for u in G.neighbors(k) if u in refined)
        pairs = [(a, b) for i, a in enumerate(fn) for b in fn[i + 1:] if not G.has_edge(a, b)]
        derived += pairs[:TWO_HALF['derived_per_node']]
    ix = {k: i for i, k in enumerate(fkeys)}
    FE = np.array([(ix[a], ix[b]) for a, b in F.edges]).reshape(-1, 2)
    return dict(pick=pick, candidates=cands, background=sorted(back), hidden=[list(e) for e in hidden], derived=[list(p) for p in derived],
                pos=places, crossings_2d=total, crossings_fg_before=count(prev, FE), crossings_fg=count(Q, FE),
                mean_move=round(float(moved), 2))


def depth(G, pos):
    """z per node (in L) minimising E_z = sum phi_delta(|z_e(p) - z_f(p)|) + smooth sum (z_u - z_v)^2 + flat sum z^2."""
    keys = list(G.nodes); ix = {k: i for i, k in enumerate(keys)}
    P = np.array([pos[k] for k in keys]); E = np.array([(ix[a], ix[b]) for a, b in G.edges]).reshape(-1, 2)
    X = crossing_points(P, E)
    n = len(keys)
    # A fixed, tiny start, so equal depths split the same way every time
    z = np.array([((i * 2654435761) % 1000 / 1000 - 0.5) * 0.02 for i in range(n)])
    # Pushed apart to a little past delta: at delta exactly the push stops and smoothing would pull them back under
    d, ws, w0 = DEPTH['delta'] * 1.2, DEPTH['smooth'], DEPTH['flat']
    for _ in range(DEPTH['iters']):
        grad = 2 * w0 * z
        if len(E):
            diff = z[E[:, 0]] - z[E[:, 1]]
            np.add.at(grad, E[:, 0], 2 * ws * diff); np.add.at(grad, E[:, 1], -2 * ws * diff)
        for e, f, s, t in X:
            (a, b), (c, g) = E[e], E[f]
            dz = (1 - s) * z[a] + s * z[b] - (1 - t) * z[c] - t * z[g]
            if abs(dz) >= d: continue
            k = -2 * (1 - abs(dz) / d) / d * np.sign(dz or 1)
            grad[a] += k * (1 - s); grad[b] += k * s; grad[c] -= k * (1 - t); grad[g] -= k * t
        z -= DEPTH['rate'] * grad
    sep = [abs((1 - s) * z[E[e, 0]] + s * z[E[e, 1]] - (1 - t) * z[E[f, 0]] - t * z[E[f, 1]]) for e, f, s, t in X]
    return dict(z={k: round(float(z[i]), 3) for i, k in enumerate(keys)}, crossings=len(X),
                separated=int(sum(1 for v in sep if v >= DEPTH['delta'])), least=round(float(min(sep)), 2) if sep else None,
                deepest=round(float(np.abs(z).max()), 2) if n else 0)
