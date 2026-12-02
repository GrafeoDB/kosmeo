# 3D that uses the whole space: a ball, not a lifted disc. Starts from classical MDS in three dimensions on hop
# distances, turned to face the way the 2D layout does (so the front view starts out familiar), then x, y and z are
# optimised together. One energy, each term weighted:
#   stress   drawn 3D distance against hop distance, in the 2D layout's own unit u
#   node     node centres at least 0.4 u apart in 3D
#   depth    edges that cross as seen from the front at least delta apart in depth at the crossing (the doc's E_z)
#   anchor   x and y near the 2D layout (0: a free 3D layout; high: the doc's x,y fixed)
#   flat     z near the plane (0: as deep as wide)
#   centre   important nodes (PageRank) near the middle, the most important most
import numpy as np
import networkx as nx
import energy as en

WEIGHTS3 = dict(stress=1.0, node=4.0, depth=0.5, anchor=0.0, flat=0.0, centre=0.5)
DELTA3 = 0.5          # depth separation at a crossing, in u
ITERS, RATE = 1500, 0.02


def importance(G, keys, power=4):
    """PageRank over the top node's, to the power: 1 for the main node, falling off fast."""
    pr = nx.pagerank(G) if G.number_of_edges() else {k: 1 for k in keys}
    top = max(pr.values())
    return np.array([(pr[k] / top) ** power for k in keys])


def mds3(D):
    """Classical MDS of hop distances into three dimensions (unreachable pairs one hop past the farthest)."""
    n = len(D)
    if n < 4: return np.pad(np.eye(n), ((0, 0), (0, max(0, 3 - n))))[:, :3].astype(float)
    M = np.where((D == 0) & ~np.eye(n, dtype=bool), D.max() + 1, D).astype(float)
    J = np.eye(n) - 1 / n
    B = -0.5 * J @ (M ** 2) @ J
    vals, vecs = np.linalg.eigh(B)
    top = np.argsort(vals)[::-1][:3]
    return vecs[:, top] * np.sqrt(np.maximum(vals[top], 1e-9))


def space3d(G, labels, pos, weights=None):
    w = {**WEIGHTS3, **(weights or {})}
    keys = list(G.nodes); ix = {k: i for i, k in enumerate(keys)}; n = len(keys)
    E = np.array([(ix[a], ix[b]) for a, b in G.edges], int).reshape(-1, 2)
    g = en.Graph(G, labels)
    xy0 = np.array([pos[k] for k in keys], float)
    sc = en.Scene(g, xy0.copy(), {}); u = sc.regress()
    c0 = xy0.mean(0)
    # Work in units of u about the 2D centre
    A = (xy0 - c0) / u
    D = g.D; conn = D > 0
    X = mds3(D)
    # Turned (rotation or reflection) to face as the 2D layout does: orthogonal Procrustes on x,y
    flat2 = np.hstack([A, np.zeros((n, 1))])
    U, _, Vt = np.linalg.svd(X.T @ flat2); X = X @ (U @ Vt)
    Wst = np.where(conn, 1 / np.maximum(D, 1) ** 2, 0)
    imp = importance(G, keys)
    from modes import crossing_points
    X2 = None
    for it in range(ITERS):
        if it % 50 == 0: X2 = crossing_points(X[:, :2], E)
        grad = np.zeros_like(X)
        # Floored, so two nodes that meet don't divide by zero (it turned the whole layout to NaN)
        diff = X[:, None] - X[None]; dist = np.maximum(np.sqrt((diff ** 2).sum(-1)), 1e-6) + np.eye(n)
        # Stress in 3D
        grad += w["stress"] * ((2 * Wst * (dist - D) / dist)[..., None] * diff).sum(1)
        # Node clearance in 3D
        near = np.maximum(0, 1 - dist / 0.4); np.fill_diagonal(near, 0)
        grad += w["node"] * ((-2 * near / 0.4 / dist)[..., None] * diff).sum(1)
        # Crossing edges apart in depth
        for e, f, s, t in X2:
            (a, b), (c, d) = E[e], E[f]
            dz = (1 - s) * X[a, 2] + s * X[b, 2] - (1 - t) * X[c, 2] - t * X[d, 2]
            dd = DELTA3 * 1.2
            if abs(dz) >= dd: continue
            k = w['depth'] * -2 * (1 - abs(dz) / dd) / dd * np.sign(dz or 1)
            grad[a, 2] += k * (1 - s); grad[b, 2] += k * s; grad[c, 2] -= k * (1 - t); grad[d, 2] -= k * t
        grad[:, :2] += w['anchor'] * 2 * (X[:, :2] - A)
        grad[:, 2] += w['flat'] * 2 * X[:, 2]
        grad += w['centre'] * 2 * imp[:, None] * (X - X.mean(0))
        X -= RATE * grad
    # Measures: the front view's crossings and how many of them depth separates; how far x,y moved; how deep it goes
    front = crossing_points(X[:, :2], E)
    sep = sum(1 for e, f, s, t in front
              if abs((1 - s) * X[E[e, 0], 2] + s * X[E[e, 1], 2] - (1 - t) * X[E[f, 0], 2] - t * X[E[f, 1], 2]) >= DELTA3)
    iu = np.triu_indices(n, 1); ok = D[iu] > 0
    d3 = np.sqrt(((X[iu[0]] - X[iu[1]]) ** 2).sum(-1))[ok]
    main = int(np.argmax(imp))
    spread = np.sqrt(np.maximum(np.linalg.eigvalsh(np.cov((X - X.mean(0)).T)), 0))
    out = (X * u); out[:, :2] += c0
    return dict(pos3={k: [round(float(v), 1) for v in out[i]] for i, k in enumerate(keys)},
                crossings=len(front), separated=sep,
                stress=round(float((((d3 - D[iu][ok]) / D[iu][ok]) ** 2).mean()), 3),
                moved=round(float(np.hypot(*(X[:, :2] - A).T).mean()), 2),
                depth=round(float(X[:, 2].max() - X[:, 2].min()), 2),
                thickness=round(float(spread.min() / spread.max()), 2),
                main=keys[main], main_off=round(float(np.linalg.norm(X[main] - X.mean(0))), 2))
