# One weighted layout energy, every criterion a term with its own weight, minimised by annealing that moves one node
# at a time and rescores only what touches it. The start is a planned drawing (a planar subgraph drawn crossing-free,
# the left-out edges added back), fitted into the frame. Lengths in units of the edge length L; clearances use one
# penalty, phi_d(x) = max(0, 1 - x/d)^2 (the layout doc's).
import math, random
import numpy as np
import networkx as nx

L = 55.0
R = 7.0                     # node radius
CAP_GAP, CAP_H, CHAR = 9.0, 12.0, 6.0   # caption: starts right of the centre, height, width per character
ALPHA = math.radians(25)    # least angle between two edges at a node
DELTA = dict(node=0.4, node_edge=0.3, edge_edge=0.15, label=0.12)   # clearances, in L

# Every term is a mean over its natural count (NORM_BY, Graph.norm), so a weight means the same on 15 nodes as on 1,000.
# The defaults are crossings-x4 (chosen 2026-11-30) converted by the sample's counts (34 nodes, 67 edges, 561 joined
# pairs, sibling weight 14.902, importance 3.9812), so the sample is laid out as before; the old weight is in each comment.
WEIGHTS = dict(
    cross=10720,       # 160 x 67: crossings per edge
    cross_angle=1340,  # 20 x 67: cos^2 of each crossing's angle (0 when square, 1 when grazing), per edge
    stress=561,        # 1 x 561: drawn distance against hop distance, per joined pair
    node=1020,         # 30 x 34: node boxes (node and caption) apart, per node
    node_edge=1020,    # 30 x 34: an edge clear of nodes it does not touch, per node
    edge_edge=804,     # 12 x 67: edges that neither meet nor cross kept apart, per edge
    label=680,         # 20 x 34: edges clear of captions, per node
    angle=272,         # 8 x 34: edges at a node at least ALPHA apart, per node
    fan=68,            # 2 x 34: edges at a node spread evenly (a leaf into its neighbour's widest gap), per node
    length=33.5,       # 0.5 x 67: edge length in L, per edge
    sibling=149.02,    # 10 x 14.902: nodes with the same neighbours by the same relationship type kept near each other,
                       # per unit of sibling weight (the sum of the Jaccard similarities)
    stability=6.8,     # 0.2 x 34: T, a node near where it was (2.5D refinement, incremental change); only with prev
    centre=7.9624,     # 2 x 3.9812: important nodes (PageRank) near the middle, per unit of importance
    shape=480,         # each node's squared gauge (shape of the target area), per node: nodes kept inside the shape.
                       # The old `compact` (0.3 x 34 on |p - c|^2 / L^2) at the sample's size: 10.2 x 2 x 23.4 L^2
    repel=0,           # all node pairs pushed apart, u / d (d at least 0.1 u), per node pair: the electrical half of the
                       # spring-electrical model; off by default (a raw weight sets it, as its default is 0)
)
# The default compactness (chosen 2026-11-30): keeps the sample at about the size it had when its layout was chosen
COMPACTNESS = 0.3

# Named presets (chosen 2026-11-30 from the lab page), as layout options; options given with a preset win over it.
# compact and smooth were picked from runs made before the centre term (so centre is off) at cross 40 and cross_angle
# 10 from the plain planar start (start='plain'); their compactness reproduces the area they had on the sample. The other chosen presets aren't this energy:
# default is grafeo-ui's current layout (ForceAtlas2 with its sample untangle), stress is Graphviz neato's model and
# multilevel force sfdp's; the lab shows the originals as baselines.
PRESETS = {
    'compact': dict(weights=dict(cross=2680, cross_angle=670, centre=0), compactness=0.67, start='plain'),
    'kosmeo': dict(compactness=0.5),
    'tight': dict(compactness=1.0),
    # The spectral start's short edges at the chart's sweet spot (chosen 2026-11-30): length dial 1, crossing dial 0.35
    'spectral': dict(dials=dict(length=1.0, cross=0.35), compactness=0.3, start='spectral'),
    'smooth': dict(weights=dict(cross=2680, cross_angle=670, angle=850, sibling=223.53, centre=0), compactness=0.41,
                   start='plain'),
}

# What each term is a mean over; see Graph.norm. The per-node and per-edge sums count a pair from each end, so a pair
# term's mean per node is twice its mean per pair; the converted weights carry that factor.
NORM_BY = dict(cross='edges', cross_angle='edges', edge_edge='edges', length='edges', stress='pairs',
               node='nodes', node_edge='nodes', label='nodes', angle='nodes', fan='nodes', stability='nodes',
               shape='nodes', sibling='sibling', centre='importance', repel='all_pairs')

# Dials: a number from 0 to 1 per term, mapped to its weight on a log scale around the default: 0.5 keeps the default,
# 0 and 1 give a tenth and ten times it, exactly 0 switches the term off. Raw weights win over dials.
def dialled(base, dials=None, weights=None):
    w = dict(base)
    for k, d in (dials or {}).items():
        if k not in base: raise KeyError(f'unknown dial {k!r}; known: {list(base)}')
        if not 0 <= d <= 1: raise ValueError(f'dial {k} is {d}; dials run from 0 to 1')
        w[k] = 0.0 if d == 0 else base[k] * 10 ** (2 * d - 1)
    for k in weights or {}:
        if k not in base: raise KeyError(f'unknown weight {k!r}; known: {list(base)}')
    w.update(weights or {})
    return w


# Shapes. A gauge measures a point against a shape of area 1 centred on the origin, so the shape's boundary is at
# gauge 1; against a shape of area A, the gauge is gauge1 / sqrt(A). Every one is homogeneous of degree 1, so nodes spread
# evenly over a shape have a mean squared gauge of A / 2 (for any such gauge in 2D): the layout's area is
# 2 * mean(gauge1^2), robust to one far node, and its nodes sit inside the shape of that area when evenly spread.
# y grows down (SVG), so the triangle's apex is up.
_TRI_NORMALS = np.array([(0.0, 1.0), (math.sqrt(3) / 2, -0.5), (-math.sqrt(3) / 2, -0.5)])
_TRI_INRADIUS = 1 / math.sqrt(3 * math.sqrt(3))
DEFAULT_SHAPE = 'rect:1.55'   # the home frame, 620 x 400

def gauge(shape):
    """The unit-area gauge of 'circle', 'square', 'triangle' or 'rect:<width/height>', on points in the last axis."""
    if shape == 'circle': return lambda p: np.hypot(p[..., 0], p[..., 1]) * math.sqrt(math.pi)
    if shape == 'square': return lambda p: 2 * np.maximum(np.abs(p[..., 0]), np.abs(p[..., 1]))
    if shape == 'triangle': return lambda p: (p @ _TRI_NORMALS.T).max(-1) / _TRI_INRADIUS
    if shape.startswith('rect:'):
        r = math.sqrt(float(shape[5:]))
        return lambda p: 2 * np.maximum(np.abs(p[..., 0]) / r, np.abs(p[..., 1]) * r)
    raise ValueError(f'unknown shape {shape!r}; known: circle, square, triangle, rect:<aspect>')

def shape_area(P, shape):
    """The area the layout fills, by its shape: 2 * mean squared unit gauge about its centre."""
    return float(2 * (gauge(shape)(P - P.mean(0)) ** 2).mean())

# How densely node boxes can be packed at the tightest: 1 is boxes tiled with their clearance and no room left over, a
# lower bound no real graph reaches. At 1, the sample at the default compactness gets 4.54 L^2 per node (4.63 when chosen).
PACKING = 1.0

def min_area(g):
    """The tightest area the graph's node boxes (node and caption) fit into, each with the node clearance around it."""
    gap = DELTA['node'] * L
    w = R + CAP_GAP + g.W; h = 2 * max(R, CAP_H / 2)
    return float(((w + gap) * (h + gap)).sum()) / PACKING

# Size (decided 2026-11-30, "grow until clean"): compactness 1 is the size floor, the smallest area at which annealing
# leaves no hard overlaps. The floor starts at the node boxes' estimate (min_area) and grows by FLOOR_STEP after every
# round that ends with hard overlaps, never shrinking, up to FLOOR_CAP times the estimate. Compactness 0 is RANGE times
# the floor, geometric in between; RANGE is calibrated so the sample at the default compactness keeps about the
# 4.66 L^2 per node its layout was chosen at. (Reading the floor off a finished arrangement, as the smallest scale
# without overlaps, failed: one near-degenerate pair decides it, and the size ran away or exploded.)
RANGE = 3.60
FLOOR_STEP = 1.1
FLOOR_CAP = 8.0   # decided 2026-11-30 (Karate needs about 7x)
# A run below compactness 1 first anneals this share of its steps at compactness 1, to learn the floor
FLOOR_PHASE = 0.3
# Room checks per run, spread evenly (coordinator ruling 2026-11-30): 1.1^24 = 9.8, enough to reach the 8x cap
FLOOR_CHECKS = 24

def target_area(g, compactness, floor=None):
    """The area to fill: the floor (min_area until a run has grown it) at compactness 1, RANGE times it at 0."""
    return (floor or min_area(g)) * RANGE ** (1 - compactness)

def phi(d, delta): return np.maximum(0.0, 1.0 - d / delta) ** 2


def hard_overlaps(P, g):
    """The overlaps requirement 1 forbids, as measure counts them: node boxes (node and caption) that clash, and nodes
    within R + 3 of an edge they don't touch. Captions crossed by edges are left out: scaling doesn't clear them."""
    x0, x1 = P[:, 0] - R, P[:, 0] + CAP_GAP + g.W
    iu = np.triu_indices(g.n, 1)
    ox = np.minimum(x1[iu[0]], x1[iu[1]]) - np.maximum(x0[iu[0]], x0[iu[1]])
    count = int(((ox > 0) & (np.abs(P[iu[0], 1] - P[iu[1], 1]) < 2 * max(R, CAP_H / 2))).sum())
    if g.m:
        import project as pj   # here, not at the top: project imports energy
        count += int(((pt_seg(P, P[g.E[:, 0]], P[g.E[:, 1]]) < pj.EDGE_CLEAR) & ~g.touch.T).sum())
    return count



# Geometry, one segment against many

def orient(p, q, r):
    return np.sign((q[..., 0] - p[..., 0]) * (r[..., 1] - p[..., 1]) - (q[..., 1] - p[..., 1]) * (r[..., 0] - p[..., 0]))

def cross_many(a, b, A, B):
    """Does segment ab properly cross each segment AB?"""
    return (orient(a, b, A) * orient(a, b, B) < 0) & (orient(A, B, a) * orient(A, B, b) < 0)

def pt_seg(Q, A, B):
    """Distances from points Q (k) to segments AB (m): k by m."""
    d = B - A; n = (d * d).sum(-1); n = np.where(n == 0, 1, n)
    t = np.clip(((Q[:, None] - A[None]) * d[None]).sum(-1) / n[None], 0, 1)
    c = A[None] + t[..., None] * d[None]
    return np.hypot(Q[:, None, 0] - c[..., 0], Q[:, None, 1] - c[..., 1])

def seg_many(a, b, A, B):
    """Distances from segment ab to each segment AB, 0 where they cross."""
    d = np.minimum(np.minimum(pt_seg(a[None], A, B)[0], pt_seg(b[None], A, B)[0]),
                   np.minimum(pt_seg(A, a[None], b[None])[:, 0], pt_seg(B, a[None], b[None])[:, 0]))
    return np.where(cross_many(a, b, A, B), 0.0, d)

def cos2(a, b, A, B):
    u = b - a; w = B - A
    return (w @ u) ** 2 / np.maximum((w * w).sum(-1) * (u @ u), 1e-9)


class Graph:
    """A graph ready for layout: index arrays, hop distances, caption widths."""
    def __init__(self, G, labels):
        self.keys = list(G.nodes); ix = {k: i for i, k in enumerate(self.keys)}
        self.n = n = len(self.keys)
        self.E = np.array([(ix[a], ix[b]) for a, b in G.edges], int).reshape(-1, 2)
        self.m = len(self.E)
        self.W = np.array([CHAR * len(labels[k]) for k in self.keys], float)
        self.D = np.zeros((n, n))
        H = nx.Graph(); H.add_nodes_from(range(n)); H.add_edges_from(map(tuple, self.E))
        for i, row in nx.all_pairs_shortest_path_length(H):
            for j, d in row.items(): self.D[i, j] = d
        self.nbrs = [list(H.neighbors(v)) for v in range(n)]
        self.inc = [np.where((self.E[:, 0] == v) | (self.E[:, 1] == v))[0] for v in range(n)]
        touch = np.zeros((self.m, n), bool); touch[np.arange(self.m), self.E[:, 0]] = True; touch[np.arange(self.m), self.E[:, 1]] = True
        self.touch = touch                                      # edge e has node u
        self.share = (touch.astype(int) @ touch.T.astype(int)) > 0  # edges e and f meet
        self.H = H
        # Importance: PageRank over the top node's, to the fourth power (1 for the main node, falling off fast)
        pr = nx.pagerank(H) if self.m else {v: 1 for v in range(n)}
        top = max(pr.values()) if pr else 1
        self.imp = np.array([(pr[v] / top) ** 4 for v in range(n)])
        # Siblings: the share of their (neighbour, relationship type) pairs two nodes have in common (Jaccard)
        typ = {}
        for a, b, d in G.edges(data=True): typ[(ix[a], ix[b])] = typ[(ix[b], ix[a])] = d.get('type', '')
        sig = [{(u, typ[(v, u)]) for u in self.nbrs[v]} for v in range(n)]
        self.sib = []
        for v in range(n):
            js = [(u, len(sig[v] & sig[u]) / len(sig[v] | sig[u])) for u in range(n) if u != v and sig[v] & sig[u]]
            self.sib.append((np.array([u for u, _ in js], int), np.array([j for _, j in js], float)))
        # The natural count of each term (NORM_BY), never below 1 so an empty term stays 0
        count = dict(nodes=n, edges=self.m, all_pairs=n * (n - 1) // 2, pairs=int((np.triu(self.D, 1) > 0).sum()),
                     sibling=sum(j.sum() for _, j in self.sib) / 2, importance=float(self.imp.sum()))
        self.norm = {k: max(count[by], 1) for k, by in NORM_BY.items()}


class Scene:
    def __init__(self, g, P, w, prev=None, shape=DEFAULT_SHAPE, compactness=None):
        """With compactness, the scale step sizes the layout (see rescale and grow_floor); without, the size is left alone and
        the shape is the layout's own."""
        self.g, self.P, self.w, self.prev = g, P, {**WEIGHTS, **w}, prev
        self.shape, self.gauge, self.compactness = shape, gauge(shape), compactness
        self.centre = P.mean(0)
        self.floor = min_area(g)
        # The floor belongs to compactness 1: learned in the floor phase (or a run at 1), then fixed
        self.frozen = False
        self.area = max(shape_area(P, shape), 1e-9)
        self.unit = self.regress()

    def grow_floor(self):
        """After a round: is there room? The projection, run on a copy, must clear every hard overlap while adding at most
        max(2, 10 % of the crossings) crossings; clearing overlaps by tangling the drawing doesn't count as room
        (decided 2026-11-30). Without room the floor grows by FLOOR_STEP, up to FLOOR_CAP times the estimate. Returns
        whether it grew."""
        if self.frozen or hard_overlaps(self.P, self.g) == 0: return False
        import project as pj
        copy = self.P.copy()
        done = pj.project(self.g, copy)
        added = done['crossings_after'] - done['crossings_before']
        if hard_overlaps(copy, self.g) == 0 and added <= max(2, 0.1 * done['crossings_before']): return False
        grown = min(self.floor * FLOOR_STEP, FLOOR_CAP * min_area(self.g))
        changed = grown > self.floor
        self.floor = grown
        return changed

    def regress(self):
        """The layout's own unit: the slope of drawn distance on hop distance (least squares through the origin, near
        pairs weighing most). Stress judges the shape against it, so stress leaves the size to the other terms."""
        D = self.g.D; iu = np.triu_indices(self.g.n, 1); hop = D[iu]; ok = hop > 0
        if not ok.any(): return L
        d = np.hypot(*(self.P[iu[0]] - self.P[iu[1]]).T)[ok]; w = 1 / hop[ok] ** 2
        return float((w * d * hop[ok]).sum() / (w * hop[ok] ** 2).sum())

    def rescale(self, lo=0.8, hi=1.25):
        """The scale step: the uniform scale about the centre that brings the layout's area to the target (the floor,
        times RANGE towards compactness 0), kept within lo..hi so the layout grows or shrinks slowly. A uniform scale adds
        no crossing and changes no angle, so size and arrangement don't fight."""
        P = self.P; c = P.mean(0)
        target = target_area(self.g, self.compactness, self.floor)
        s = float(np.clip(math.sqrt(target / max(shape_area(P, self.shape), 1e-9)), lo, hi))
        P[:] = c + (P - c) * s
        self.centre = c; self.unit = self.regress(); self.area = target
        return s

    def caps(self, idx):
        P, W = self.P, self.g.W
        a = P[idx] + (CAP_GAP, 0.0)
        return a, a + np.stack([W[idx], np.zeros(len(idx))], 1)

    def at_node(self, v):
        """The angle and fan terms at node v."""
        ns = self.g.nbrs[v]
        if len(ns) < 2: return 0.0, 0.0
        d = self.P[ns] - self.P[v]
        a = np.sort(np.arctan2(d[:, 1], d[:, 0]))
        gaps = np.diff(np.append(a, a[0] + 2 * np.pi))
        even = 2 * np.pi / len(ns)
        return float(phi(gaps, ALPHA).sum()), float(phi(gaps, even).sum())

    def local(self, v):
        """Every term that v's place changes, weighted and summed."""
        g, P, w = self.g, self.P, self.w
        E, n = g.E, g.n
        others = np.arange(n) != v
        t = dict.fromkeys(WEIGHTS, 0.0)
        # Stress, over connected pairs
        dist = np.hypot(*(P - P[v]).T); want = self.unit * g.D[v]; ok = others & (want > 0)
        t['stress'] = float((((dist[ok] - want[ok]) / want[ok]) ** 2).sum())
        # Node boxes apart
        h = max(R, CAP_H / 2)
        x0, x1 = P[:, 0] - R, P[:, 0] + CAP_GAP + g.W
        gx = np.maximum(0, np.maximum(x0 - x1[v], x0[v] - x1)); gy = np.maximum(0, np.abs(P[:, 1] - P[v, 1]) - 2 * h)
        t['node'] = float(phi(np.hypot(gx, gy), DELTA['node'] * L)[others].sum())
        # v against edges it does not touch: its node and its caption
        away = ~g.touch[:, v]
        A, B = P[E[away, 0]], P[E[away, 1]]
        t['node_edge'] = float(phi(np.maximum(pt_seg(P[v][None], A, B)[0] - R, 0), DELTA['node_edge'] * L).sum())
        c0, c1 = self.caps([v])
        t['label'] = float(phi(np.maximum(seg_many(c0[0], c1[0], A, B) - CAP_H / 2, 0), DELTA['label'] * L).sum())
        # v's edges against everything else
        allc0, allc1 = self.caps(np.arange(n))
        for e in g.inc[v]:
            a, b = P[E[e, 0]], P[E[e, 1]]
            free = ~g.touch[e]
            t['node_edge'] += float(phi(np.maximum(pt_seg(P[free], a[None], b[None])[:, 0] - R, 0), DELTA['node_edge'] * L).sum())
            # Captions, the edge's own nodes' too (an edge leaving to the right runs into its node's caption)
            # Other nodes' captions against the whole edge; an end's own caption against the edge past the caption's
            # start, so only an edge heading into its own caption counts
            ends = E[e]; rest = np.ones(n, bool); rest[ends] = False
            t['label'] += float(phi(np.maximum(seg_many(a, b, allc0[rest], allc1[rest]) - CAP_H / 2, 0), DELTA['label'] * L).sum())
            for u, far in ((ends[0], b), (ends[1], a)):
                near = P[u]; r = far - near; ln = np.hypot(*r)
                if ln <= CAP_GAP: continue
                cut = near + r * (CAP_GAP / ln)
                t['label'] += float(phi(max(seg_many(cut, far, allc0[[u]], allc1[[u]])[0] - CAP_H / 2, 0), DELTA['label'] * L))
            apart = ~g.share[e]
            Af, Bf = P[E[apart, 0]], P[E[apart, 1]]
            X = cross_many(a, b, Af, Bf)
            t['cross'] += float(X.sum())
            t['cross_angle'] += float(cos2(a, b, Af[X], Bf[X]).sum()) if X.any() else 0.0
            near = ~X
            t['edge_edge'] += float(phi(seg_many(a, b, Af[near], Bf[near]), DELTA['edge_edge'] * L).sum())
            t['length'] += float(np.hypot(*(a - b))) / L
        t['shape'] = float(self.gauge(P[v] - self.centre) ** 2) / self.area
        if w['repel']: t['repel'] = float((self.unit / np.maximum(dist[others], 0.1 * self.unit)).sum())
        t['centre'] = g.imp[v] * float(((P[v] - self.centre) ** 2).sum()) / self.unit ** 2
        if self.prev is not None: t['stability'] = float(((P[v] - self.prev[v]) ** 2).sum()) / L ** 2
        su, sj = g.sib[v]
        if len(su): t['sibling'] = float((sj * np.maximum(0, np.hypot(*(P[su] - P[v]).T) / self.unit - 1) ** 2).sum())
        for u in [v] + g.nbrs[v]:
            an, fa = self.at_node(u); t['angle'] += an; t['fan'] += fa
        return sum(w[k] * t[k] / g.norm[k] for k in t)


def frame_of(n):
    """The frame for n nodes: the home frame's room per node, its aspect, x0, y0, x1, y1 (the sample's is 36..516 by 36..364)."""
    per = 480 * 328 / 34
    s = math.sqrt(n * per / (480 * 328))
    return (36.0, 36.0, 36 + 480 * s, 36 + 328 * s)

def fit(P, frame):
    x0, y0, x1, y1 = frame
    lo, hi = P.min(0), P.max(0); span = np.where(hi - lo == 0, 1, hi - lo)
    return np.stack([x0 + (P[:, 0] - lo[0]) / span[0] * (x1 - x0), y0 + (P[:, 1] - lo[1]) / span[1] * (y1 - y0)], 1)


def planar_pos(H, main, D):
    """A crossing-free straight-line drawing of planar H with the outer face chosen: fully triangulated, the outer
    triangle the one farthest in hops from the main node, so the main node is drawn inside rather than on the rim."""
    if H.number_of_nodes() < 4: return nx.planar_layout(H)
    import networkx.algorithms.planar_drawing as pd
    ok, emb = nx.check_planarity(H)
    full, _ = pd.triangulate_embedding(emb, True)
    far = np.where(D[main] > 0, D[main], 0); far[main] = 0
    best = None
    for v in full.nodes:
        for w in full.neighbors_cw_order(v):
            face = full.traverse_face(v, w)
            if len(face) != 3: continue
            key = (min(far[u] for u in face), sum(far[u] for u in face))
            if best is None or key > best[0]: best = (key, face)
    orig = pd.triangulate_embedding
    pd.triangulate_embedding = lambda e, fully=True: (full, best[1])
    try: return pd.combinatorial_embedding_to_pos(emb, fully_triangulate=True)
    finally: pd.triangulate_embedding = orig


def spectral_start(g, normalised=False):
    """Hall's quadratic placement: the positions that minimise the sum over edges of the squared length at a fixed
    spread (each axis centred, unit variance, the axes orthogonal) are the Laplacian's eigenvectors 2 and 3. With
    normalised, the normalised Laplacian's (L v = lambda D v), which gives high-degree nodes less pull. Signs are fixed
    (the largest absolute component positive), so it is deterministic. Each component is placed on its own, its spread
    grown with its size so every component has the same area per node, and the components packed left to right,
    largest first. Nodes with the same neighbours land on the same spot (any spectral layout does that); the
    projection separates them."""
    P = np.zeros((g.n, 2))
    x = 0.0
    for comp in sorted(nx.connected_components(g.H), key=lambda c: (-len(c), min(c))):
        idx = np.array(sorted(comp)); k = len(idx)
        if k == 1: Q = np.zeros((1, 2))
        elif k == 2: Q = np.array([[-1.0, 0.0], [1.0, 0.0]])
        else:
            A = nx.to_numpy_array(g.H, nodelist=list(idx)); deg = A.sum(1); lap = np.diag(deg) - A
            if normalised:
                s = 1 / np.sqrt(deg); vals, vecs = np.linalg.eigh(s[:, None] * lap * s[None, :]); vecs = vecs * s[:, None]
            else:
                vals, vecs = np.linalg.eigh(lap)
            Q = vecs[:, 1:3].copy()
            for j in range(2):
                size = np.abs(Q[:, j])   # a tie (a grid's corners) goes to the first, not to the last bits
                if Q[np.argmax(size >= size.max() * (1 - 1e-6)), j] < 0: Q[:, j] *= -1
            Q = (Q - Q.mean(0)) / np.maximum(Q.std(0), 1e-12)
        Q = Q * math.sqrt(k)
        lo, hi = Q.min(0), Q.max(0)
        P[idx] = Q - [lo[0] - x, (lo[1] + hi[1]) / 2]
        x += hi[0] - lo[0] + 1.0
    return P


def planar_start(g, frame, rng, tries=None, centred=True):
    """centred=False: the plain planar start the first presets (compact, smooth) were picked with, before the outer face
    was chosen away from the main node: networkx's own drawing, the fewest crossings, the first such try kept."""
    tries = tries or max(20, min(600, 30000 // max(g.m, 1)))
    best = None
    for t in range(tries):
        order = list(map(tuple, g.E)); rng.shuffle(order)
        H = nx.Graph(); H.add_nodes_from(range(g.n))
        for a, b in order:
            H.add_edge(a, b)
            if not nx.check_planarity(H)[0]: H.remove_edge(a, b)
        pos = planar_pos(H, int(np.argmax(g.imp)), g.D) if centred else nx.planar_layout(H)
        P = fit(np.array([pos[i] for i in range(g.n)], float), frame)
        A, B = P[g.E[:, 0]], P[g.E[:, 1]]
        x = sum(int((cross_many(A[e], B[e], A, B) & ~g.share[e]).sum()) for e in range(g.m)) // 2
        # Of the drawings with the fewest crossings, the one with the main node nearest the middle (relative to the
        # drawing's size): a planar drawing puts its outer face on the rim, so this picks one with the main node inside
        main = int(np.argmax(g.imp))
        off = float(np.hypot(*(P[main] - P.mean(0)))) / float(np.hypot(*(P.max(0) - P.min(0)))) if centred else 0.0
        if best is None or (x, off) < best[0]: best = ((x, off), P)
    return best[1]


def layout(G, labels, weights=None, steps_per_node=1500, seed=7, start='planar', prev=None, reach=1.6, frame=None, cap=None,
           rounds=8, start_scale=0.6, dials=None, shape=DEFAULT_SHAPE, compactness=COMPACTNESS, project=True, push=False,
           floor=None):
    """Positions by key. Starts from the fewest crossings, small (start_scale), then alternates, as k-means does, a scale
    step (towards the target area, keeping every crossing as it is) with a shape step (annealing at that scale); the
    last scale step lands on the target exactly. Weights: the defaults, then dials, then raw weights (see dialled).
    With frame, nodes stay inside it and the scale is left alone (rounds=0). With prev (by index), the stability term
    holds nodes near it, and cap (in L) is the farthest a node may go from it. With project (and a target), the hard
    projection runs last (project.py); what it did is in layout.projection. The size floor (compactness 1) grows
    while rounds end with hard overlaps; below compactness 1, a short run at compactness 1 first learns it, unless floor
    is given. layout.floor is the floor the run ended with."""
    rng = random.Random(seed)
    g = Graph(G, labels)
    if isinstance(start, np.ndarray): P = start.copy()
    elif start == 'planar' and g.m: P = planar_start(g, frame_of(g.n), rng)
    else: P = fit(np.array([nx.kamada_kawai_layout(g.H)[i] for i in range(g.n)]), frame_of(g.n))
    sized = frame is None and g.n > 1
    if sized and floor is None and compactness < 1:
        # The compactness-1 phase: the same start and energy, a share of the steps, only to learn the floor
        layout(G, labels, weights, max(1, round(steps_per_node * FLOOR_PHASE)), seed, P.copy(), prev, reach, frame, cap,
               rounds, start_scale, dials, shape, 1.0, project=False)
        floor = layout.floor
    if sized:
        c = P.mean(0); P[:] = c + (P - c) * start_scale
    sc = Scene(g, P, dialled(WEIGHTS, dials, weights), prev, shape, compactness if sized else None)
    if floor: sc.floor = floor; sc.frozen = True
    steps = steps_per_node * g.n
    rounds = rounds if sized else 0
    every = max(1, steps // rounds) if rounds else steps + 1   # at least 1: fewer steps than rounds rescales every step
    check_every = max(1, steps // FLOOR_CHECKS)
    sc.scales = []
    for step in range(steps):
        if rounds and step and step % check_every == 0: sc.grow_floor()
        if rounds and step % every == 0: sc.scales.append(round(sc.rescale(), 3))
        v = rng.randrange(g.n)
        p = step / steps
        old = P[v].copy()
        s0 = sc.local(v)
        ns = g.nbrs[v]
        if len(ns) == 1 and rng.random() < 0.1:
            # A leaf into the widest gap at its neighbour
            u = ns[0]; rest = [k for k in g.nbrs[u] if k != v]
            if rest:
                d = P[rest] - P[u]; a = np.sort(np.arctan2(d[:, 1], d[:, 0]))
                gaps = np.diff(np.append(a, a[0] + 2 * np.pi)); i = int(np.argmax(gaps)); th = a[i] + gaps[i] / 2
            else: th = rng.uniform(0, 2 * math.pi)
            P[v] = P[u] + L * np.array([math.cos(th), math.sin(th)])
        else:
            jump = L * (0.07 + reach * (1 - p))
            P[v] = old + (rng.uniform(-jump, jump), rng.uniform(-jump, jump))
        if frame is not None:
            x0, y0, x1, y1 = frame
            P[v] = (min(x1, max(x0, P[v, 0])), min(y1, max(y0, P[v, 1])))
        if cap is not None and np.hypot(*(P[v] - prev[v])) > cap * L: P[v] = old; continue
        worse = sc.local(v) - s0
        heat = 0 if p > 0.8 else 4 * (0.005 ** (p / 0.8))
        if worse > 0 and (heat == 0 or rng.random() >= math.exp(-worse / heat)): P[v] = old
    # The last scale step lands on the target exactly
    if rounds:
        sc.grow_floor()
        sc.scales.append(round(sc.rescale(0, math.inf), 3))
    layout.target = target_area(g, compactness, sc.floor) if rounds else None; layout.floor = sc.floor
    target = layout.target
    layout.projection = layout.before = None
    if project and target:
        import project as pj
        # Before the projection: overlaps, and bunching (the share of node pairs closer than 0.4 L)
        pre = measure(G, {k: tuple(P[i]) for i, k in enumerate(g.keys)}, labels)
        iu = np.triu_indices(g.n, 1); dd = np.hypot(*(P[iu[0]] - P[iu[1]]).T)
        layout.before = dict(clash=pre['clash'], node_edge=pre['node_edge'], bunching=round(float((dd < 0.4 * L).mean()), 3) if len(dd) else 0.0)
        # push: nodes outside the shape onto its outline first; off by default, since it cost the sample 7 -> 44 crossings
        layout.projection = pj.project(g, P, shape if push else None, target)
    layout.scales = sc.scales
    return {k: (float(P[i, 0]), float(P[i, 1])) for i, k in enumerate(g.keys)}


def measure(G, pos, labels, shape=DEFAULT_SHAPE):
    """The doc's metrics on a layout as drawn (positions already in their frame). area is the shape's area per node
    (shape_area, the definition the target uses), box_area the bounding box's, both in L^2; g_max is the farthest node's
    gauge against the shape of the layout's own area (1 for evenly spread nodes, above it for nodes outside)."""
    g = Graph(G, labels)
    P = np.array([pos[k] for k in g.keys], float); E = g.E
    m = dict(crossings=0, min_cross_angle=90, median_cross_angle=90, shallowness=0.0, clash=0, node_edge=0, edge_edge=0, label=0, angle=0, sibling=0.0, stress=0.0, spread=0.0)
    ext = P.max(0) - P.min(0); m['box_area'] = round(float(ext[0] * ext[1]) / g.n / L ** 2, 2)
    A = shape_area(P, shape) if g.n > 1 else 0.0; m['area'] = round(A / g.n / L ** 2, 2)
    gs = gauge(shape)(P - P.mean(0)) / math.sqrt(A) if A > 0 else np.zeros(g.n)
    m['g_max'] = round(float(gs.max()), 3); m['outside'] = round(float((gs > 1).mean()), 3)   # share of nodes beyond g = 1
    if g.m == 0: return m
    import project as pj   # here, not at the top: project imports energy
    A, B = P[E[:, 0]], P[E[:, 1]]
    angles = []
    for e in range(g.m):
        apart = ~g.share[e]; apart[:e + 1] = False
        X = cross_many(A[e], B[e], A, B) & apart
        m['crossings'] += int(X.sum())
        if X.any(): angles += list(np.degrees(np.arccos(np.sqrt(np.clip(cos2(A[e], B[e], A[X], B[X]), 0, 1)))))
        near = apart & ~X
        m['edge_edge'] += int((seg_many(A[e], B[e], A[near], B[near]) < 4).sum())
        free = ~g.touch[e]
        m['node_edge'] += int((pt_seg(P[free], A[e][None], B[e][None])[:, 0] < pj.EDGE_CLEAR).sum())
    if angles: m['min_cross_angle'] = round(min(angles)); m['median_cross_angle'] = round(float(np.median(angles)))
    # Shallowness: cos^2 of each crossing's angle, summed (0 for square crossings, 1 for each grazing one)
    m['shallowness'] = round(float((np.cos(np.radians(angles)) ** 2).sum()), 2) if angles else 0.0
    c0 = P + (CAP_GAP, 0.0); c1 = c0 + np.stack([g.W, np.zeros(g.n)], 1)
    for v in range(g.n):
        # Edges through v's caption, its own edges included
        m['label'] += int(sum(seg_many(c0[v], c1[v], A, B) < CAP_H / 2))
        for u in range(v + 1, g.n):
            if (P[u, 0] - R < c1[v, 0] and P[v, 0] - R < c1[u, 0] and abs(P[u, 1] - P[v, 1]) < 2 * max(R, CAP_H / 2)): m['clash'] += 1
        ns = g.nbrs[v]
        if len(ns) > 1:
            d = P[ns] - P[v]; a = np.sort(np.arctan2(d[:, 1], d[:, 0]))
            m['angle'] += int((np.diff(np.append(a, a[0] + 2 * np.pi)) < ALPHA).sum())
    lengths = np.hypot(*(A - B).T); scale = lengths.mean()
    m['length_sum'] = round(float(lengths.sum()) / L, 1); m['length_mean'] = round(float(lengths.mean()) / L, 2)   # in L
    m['length_sq'] = round(float(((lengths / L) ** 2).sum()), 1)   # sum of squared lengths, in L^2: what spectral minimises
    iu = np.triu_indices(g.n, 1); ok = g.D[iu] > 0
    dd = np.hypot(*(P[iu[0]] - P[iu[1]]).T)[ok] / scale
    m['stress'] = round(float((((dd - g.D[iu][ok]) / g.D[iu][ok]) ** 2).mean()), 3)
    m['spread'] = round(float(lengths.std() / scale), 2)
    # The main node's distance from the middle, in edge lengths
    main = int(np.argmax(g.imp)); m['centre'] = round(float(np.hypot(*(P[main] - P.mean(0)))) / scale, 2)
    # Siblings: their mean distance in edge lengths, weighted by how alike they are
    pairs = [(v, u, j) for v in range(g.n) for u, j in zip(*g.sib[v]) if u > v]
    if pairs: m['sibling'] = round(sum(j * np.hypot(*(P[v] - P[u])) / scale for v, u, j in pairs) / sum(j for _, _, j in pairs), 2)
    return m
