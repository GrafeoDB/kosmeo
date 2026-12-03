# The hard projection (design section 7). After the optimisation, nodes move the least needed so requirement 1 holds:
# no two node boxes (node and caption) overlap and no node sits on an edge it doesn't touch. Nodes outside the shape are
# pushed onto its outline first, so the overlap passes come last and win. What is still missed afterwards is reported.
import math
import numpy as np
import energy as en

GAP = 1.0                     # past touching, so measure's strict tests pass
EDGE_CLEAR = en.R + 3         # measure's node-edge test: a node within R + 3 of an edge it doesn't touch
HALF = max(en.R, en.CAP_H / 2)


def separate_boxes(P, W, fixed):
    """One pass over the overlapping box pairs, in index order. A pair moves apart along the axis that needs the shorter
    move, split between the two unless one is fixed. Returns the number of pairs moved."""
    moved = 0
    for v in range(len(P)):
        for u in range(v + 1, len(P)):
            if fixed[v] and fixed[u]: continue
            v0, v1 = P[v, 0] - en.R, P[v, 0] + en.CAP_GAP + W[v]
            u0, u1 = P[u, 0] - en.R, P[u, 0] + en.CAP_GAP + W[u]
            ox = min(v1, u1) - max(v0, u0)
            oy = 2 * HALF - abs(P[u, 1] - P[v, 1])
            if ox <= 0 or oy <= 0: continue
            if ox <= oy:
                axis, need = 0, ox + GAP
                side = 1.0 if (u0 + u1) >= (v0 + v1) else -1.0   # ties: u to the right, the same every time
            else:
                axis, need = 1, oy + GAP
                side = 1.0 if P[u, 1] >= P[v, 1] else -1.0
            share_u = 1.0 if fixed[v] else 0.0 if fixed[u] else 0.5
            P[u, axis] += side * need * share_u
            P[v, axis] -= side * need * (1 - share_u)
            moved += 1
    return moved


def clear_edges(P, E, touch, fixed):
    """One pass: every free node closer than EDGE_CLEAR to an edge it doesn't touch is moved straight away from the
    edge's nearest point to just past EDGE_CLEAR. Returns the number of moves."""
    moved = 0
    for v in range(len(P)):
        if fixed[v]: continue
        for e in np.where(~touch[:, v])[0]:
            a, b = P[E[e, 0]], P[E[e, 1]]
            d = b - a; n2 = float(d @ d)
            t = 0.0 if n2 == 0 else min(1.0, max(0.0, float((P[v] - a) @ d) / n2))
            near = a + t * d; off = P[v] - near; dist = math.hypot(*off)
            if dist >= EDGE_CLEAR: continue
            if dist == 0:   # on the segment: off along its normal
                off = np.array([-d[1], d[0]]) if n2 else np.array([0.0, 1.0]); dist = math.hypot(*off)
            P[v] = near + off / dist * (EDGE_CLEAR + GAP)
            moved += 1
    return moved


def into_shape(P, shape, area, fixed):
    """Nodes whose gauge against the shape of this area is above 1 moved onto the outline, towards the centre."""
    c = P.mean(0)
    g = en.gauge(shape)(P - c) / math.sqrt(area)
    out = (g > 1) & ~fixed
    P[out] = c + (P[out] - c) / g[out, None]
    return int(out.sum())


def crossings(P, g):
    A, B = P[g.E[:, 0]], P[g.E[:, 1]]
    return sum(int((en.cross_many(A[e], B[e], A, B) & ~g.share[e]).sum()) for e in range(g.m)) // 2


def project(g, P, shape=None, area=None, fixed=None, rounds=200):
    """Projects P in place. Returns what it did: nodes pushed into the shape, passes run, and the crossings before and
    after (the cost of the projection)."""
    fixed = np.zeros(g.n, bool) if fixed is None else fixed
    before = crossings(P, g)
    r = -1   # rounds=0 runs no pass
    pushed = into_shape(P, shape, area, fixed) if shape and area else 0
    for r in range(rounds):
        if separate_boxes(P, g.W, fixed) + clear_edges(P, g.E, g.touch, fixed) == 0: break
    return dict(pushed=pushed, passes=r + 1, crossings_before=before, crossings_after=crossings(P, g))


def missed(m, outside):
    """The goals a measured layout still misses, as in the design's MissedGoal: overlaps and node-edge violations
    (requirement 1), edges through captions, and nodes outside the shape (outside: their count)."""
    goals = dict(nodeOverlap=m['clash'], nodeEdge=m['node_edge'], caption=m['label'], shape=outside)
    return [dict(goal=k, count=int(v)) for k, v in goals.items() if v]
