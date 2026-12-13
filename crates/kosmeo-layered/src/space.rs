//! The 3D forms of the layered layouts (design 6.6): `ball` (`circle`), `cone` (`tree`), `stack` (`layered`),
//! `onion` (`radial`) and `bubble` (`balloon`). Each is placed at create, spheres kept apart by construction. Sizes
//! are sphere radii; captions are ignored, as `classic` 3D ignores them. y is up; `cone` and `stack` grow down -y.

use kosmeo_core::math;
use kosmeo_core::measure3::Point3;
use kosmeo_core::sphere::{self, Cell};
use kosmeo_core::{GraphInput, Hide, LayoutOptions, Preset, Switch, TreeDirection, WorkBudget};

use crate::{EDGE_GAP, NODE_GAP, TREE_GAP, order, ring, trees};

/// The first option the 3D forms refuse: what places by hand or in the plane, and what needs iterations.
pub(crate) fn refused(options: &LayoutOptions) -> Option<&'static str> {
    [
        ("frame", options.frame.is_some()),
        ("previous", options.previous.is_some()),
        ("pinned", options.pinned.is_some()),
        ("anchor", options.anchor.is_some()),
        ("hide", options.hide != Hide::None),
        // Placed at create: no iterations for a budget to cap
        ("budget", options.budget != WorkBudget::Auto),
        // The plane's packing of leaves and subtrees
        ("leaf_stacking", options.leaf_stacking == Switch::On),
        ("subtree_rows", options.subtree_rows == Switch::On),
        ("block_width", options.block_width.is_some()),
        ("band_width", options.band_width.is_some()),
        (
            "circle_lift",
            options.preset == Preset::Circle && options.circle_lift,
        ),
        (
            "tree_direction",
            options.preset == Preset::Tree && options.tree_direction == TreeDirection::Right,
        ),
    ]
    .into_iter()
    .find_map(|(option, set)| set.then_some(option))
}

/// The 3D form of `options.preset` on `input`, `radius` the sphere radii and `length` the edge length L, with the
/// circle's start for `ball` and whether `stack`'s layers are hops (breadth).
pub(crate) fn place(
    input: &GraphInput,
    graph: &kosmeo_core::Graph,
    radius: &[f64],
    length: f64,
    options: &LayoutOptions,
) -> (Vec<Point3>, Option<&'static str>, Option<bool>) {
    let main = options.main_node.map(|m| m as usize);
    match options.preset {
        Preset::Circle => {
            let (p, start) = ball(input, radius, length, options);
            (p, Some(start), None)
        }
        Preset::Layered => {
            let (p, breadth) = stack(input, graph, radius, length, options);
            (p, None, Some(breadth))
        }
        preset => {
            let forest = trees::forest(input, graph, main);
            let mut p = side_by_side(&forest, radius, length, |root| match preset {
                Preset::Radial => onion(&forest, root, radius, length).0,
                Preset::Balloon => bubble(&forest.children, root, radius, length).0,
                _ => cone(&forest, root, radius, length),
            });
            centre_across(&mut p);
            (p, None, None)
        }
    }
}

/// `ball`: the circle's ring order along a spherical spiral ([`sphere::spiral`]), poles on y, the sphere's centre at
/// the origin. Its radius is the least at which the closest two spiral points are two of the largest spheres plus
/// the gap apart.
pub(crate) fn ball(
    input: &GraphInput,
    radius: &[f64],
    length: f64,
    options: &LayoutOptions,
) -> (Vec<Point3>, &'static str) {
    let n = radius.len();
    let (ring, start) = ring::order_with(
        n,
        &input.edges,
        options.main_node.map(|m| m as usize),
        options.sift_up_to as usize,
        options.circle_start,
    );
    let mut p = vec![[0.0; 3]; n];
    if n < 2 {
        return (p, start);
    }
    let along = sphere::spiral(n, -1.0);
    let widest = radius.iter().copied().fold(0.0, f64::max);
    let size = (2.0 * widest + NODE_GAP * length) / sphere::closest(&along);
    for (&v, q) in ring.iter().zip(&along) {
        p[v as usize] = q.map(|x| x * size);
    }
    (p, start)
}

/// `cone`: depth d on the plane y = -d P, each depth's nodes on `radial`'s ring around the root's vertical axis, its
/// (x, z) exactly `radial`'s (x, y). P is L (at least two of the largest spheres plus the gap), or more where the
/// rings are wide: [`CONE_HEIGHT`] times the widest ring's radius over the tree's depth, so a wide, shallow tree is a
/// cone, not a disk.
pub(crate) fn cone(
    forest: &trees::Forest,
    root: usize,
    radius: &[f64],
    length: f64,
) -> Vec<Point3> {
    let (flat, _) = trees::radial::place_wedges(
        &forest.children,
        &forest.depth,
        root,
        radius,
        length,
        NODE_GAP * length,
    );
    // This tree's nodes only: the root's part of the forest
    let part = forest
        .parts
        .iter()
        .find(|(_, r)| *r == root)
        .map_or(&[][..], |(nodes, _)| nodes.as_slice());
    let (widest, deepest) = part.iter().fold((0.0_f64, 0_u32), |(r, d), &v| {
        let [x, y] = flat[v];
        (
            r.max(kosmeo_core::math::hypot(
                x - flat[root][0],
                y - flat[root][1],
            )),
            d.max(forest.depth[v]),
        )
    });
    let least = length.max(2.0 * radius.iter().copied().fold(0.0, f64::max) + NODE_GAP * length);
    let pitch = if deepest > 0 {
        least.max(CONE_HEIGHT * widest / f64::from(deepest))
    } else {
        least
    };
    flat.iter()
        .zip(&forest.depth)
        .map(|(q, &d)| [q[0], -f64::from(d) * pitch, q[1]])
        .collect()
}

/// `cone`'s height over its widest ring's radius, where the rings are wider than L a depth.
pub const CONE_HEIGHT: f64 = 1.0;

/// `stack`: `layered`'s layers and order (cycles removed, layers assigned, long edges split, crossings reduced), each
/// layer k on the plane y = -k P (P as `cone`'s: L, or more where the grids are wide), its order folded into a square grid of ceil(sqrt(w)) columns in serpentine order,
/// centred on the y axis. Slots are two of the largest spheres plus the gap apart, [`EDGE_GAP`] L beside a long edge.
pub(crate) fn stack(
    input: &GraphInput,
    graph: &kosmeo_core::Graph,
    radius: &[f64],
    length: f64,
    options: &LayoutOptions,
) -> (Vec<Point3>, bool) {
    let n = radius.len();
    let (layer, oriented, breadth) = crate::layering(input, graph, options);
    let split = order::Layered::new(&layer, &oriented);
    let rows = split.order_with(options.equal_swaps_up_to as usize, 1.0);
    let widest = radius.iter().copied().fold(0.0, f64::max);
    let row_pitch = 2.0 * widest + NODE_GAP * length;
    let half = |v: u32| if (v as usize) < n { widest } else { 0.0 };
    let gap = |a: u32, b: u32| {
        if (a as usize) < n && (b as usize) < n {
            NODE_GAP * length
        } else {
            EDGE_GAP * length
        }
    };
    let mut p = vec![[0.0; 3]; n];
    for row in &rows {
        let Some(&first) = row.first() else {
            continue;
        };
        let y = f64::from(split.layer[first as usize]);
        let wide = row.len();
        let columns = if wide.isqrt() * wide.isqrt() < wide {
            wide.isqrt() + 1
        } else {
            wide.isqrt()
        };
        let lines = wide.div_ceil(columns);
        for (j, line) in row.chunks(columns).enumerate() {
            // Serpentine: every other line runs back, so the order's neighbours stay grid neighbours at the turns
            let line: Vec<u32> = if j % 2 == 1 {
                line.iter().rev().copied().collect()
            } else {
                line.to_vec()
            };
            let mut along = vec![0.0; line.len()];
            for k in 1..line.len() {
                along[k] =
                    along[k - 1] + half(line[k - 1]) + gap(line[k - 1], line[k]) + half(line[k]);
            }
            let middle = f64::midpoint(along[0], along[line.len() - 1]);
            #[allow(clippy::cast_precision_loss, reason = "a grid line index")]
            let depth = (j as f64 - (lines - 1) as f64 / 2.0) * row_pitch;
            for (&v, &at) in line.iter().zip(&along) {
                if (v as usize) < n {
                    p[v as usize] = [at - middle, y, depth];
                }
            }
        }
    }
    // Layer k at y = -k P: P is L (at least a slot), or more where the layers' grids are wide, as `cone`'s pitch
    let (widest, deepest) = p.iter().fold((0.0_f64, 0.0_f64), |(w, d), q| {
        (w.max(q[0].abs()).max(q[2].abs()), d.max(q[1]))
    });
    let pitch = if deepest > 0.0 {
        length.max(row_pitch).max(CONE_HEIGHT * widest / deepest)
    } else {
        length.max(row_pitch)
    };
    for q in &mut p {
        q[1] *= -pitch;
    }
    (p, breadth)
}

/// `onion` for the tree under `root`, with each node's cell: depth d on a sphere around the root, each node at its
/// cell's centre in the equal-area treemap ([`Cell::split`] of its parent's cell by need, the root's cell the whole
/// sphere). The shells start d L out (L at least two of the largest spheres plus the gap) and all grow by one factor until every cell is at least two spheres plus the
/// gap across both ways on its shell.
pub(crate) fn onion(
    forest: &trees::Forest,
    root: usize,
    radius: &[f64],
    length: f64,
) -> (Vec<Point3>, Vec<Cell>) {
    let n = radius.len();
    let order = preorder(&forest.children, root);
    let gap = NODE_GAP * length;
    let step = length.max(2.0 * radius.iter().copied().fold(0.0, f64::max) + gap);
    let shell = |v: usize| f64::from(forest.depth[v]) * step;
    // The space a node needs, as `radial`'s need on the sphere: a square of its sphere plus the gap, as a solid angle
    // at its shell, or its children's together when that is more
    let cells = |scale: f64| -> Vec<Cell> {
        let mut need = vec![0.0; n];
        for &v in order.iter().rev() {
            let own = if v == root {
                0.0
            } else {
                let side = (2.0 * radius[v] + gap) / (shell(v) * scale);
                side * side
            };
            let below: f64 = forest.children[v].iter().map(|&c| need[c as usize]).sum();
            need[v] = f64::max(own, below);
        }
        let mut cell = vec![Cell::WHOLE; n];
        for &v in &order {
            let kids = &forest.children[v];
            let weights: Vec<f64> = kids.iter().map(|&c| need[c as usize]).collect();
            for (&c, part) in kids.iter().zip(cell[v].split(&weights)) {
                cell[c as usize] = part;
            }
        }
        cell
    };
    // The factor at which every cell holds its sphere
    let fits = |cell: &[Cell]| -> f64 {
        order
            .iter()
            .filter(|&&v| v != root)
            .map(|&v| (2.0 * radius[v] + gap) / (cell[v].across() * shell(v)))
            .fold(1.0, f64::max)
    };
    let mut scale = 1.0;
    let mut cell = cells(scale);
    for _ in 0..ROUNDS {
        let need = fits(&cell);
        if need <= scale {
            break;
        }
        scale = need;
        cell = cells(scale);
    }
    // The cells of the last round always hold their spheres at the scale they need
    scale = scale.max(fits(&cell));
    let mut p = vec![[0.0; 3]; n];
    for &v in &order {
        if v != root {
            p[v] = cell[v].centre().map(|x| x * shell(v) * scale);
        }
    }
    (p, cell)
}

/// Rounds of growing the shells and splitting the cells again.
const ROUNDS: usize = 64;

/// The factor a child's distance grows by until its balloon touches none of its bigger siblings'.
const GROW: f64 = 1.1;
/// The most times a child's distance grows.
const GROWTHS: usize = 200;

/// `bubble` for the tree under `root`, with each node's balloon (centre, radius): each node's children around it,
/// biggest balloon first. The root's go all round it along `ball`'s spiral; any other node's biggest child carries
/// straight on away from its parent and the rest ring the node at right angles, since one sphere for a whole family
/// doubles the balloon at every fork. Each child's balloon sits as near as it may, clear of the node and of its bigger
/// siblings' balloons, then further out by [`GROW`] steps. Each node sits off its balloon's centre towards its
/// parent, so a chain stays a line, and its family is turned about that line by the golden angle times its depth, so
/// a binary tree fills space. Balloons bottom up, positions top down.
pub(crate) fn bubble(
    children: &[Vec<u32>],
    root: usize,
    radius: &[f64],
    length: f64,
) -> (Vec<Point3>, Vec<(Point3, f64)>) {
    let n = radius.len();
    let gap = NODE_GAP * length;
    let order = preorder(children, root);
    // Per node: its balloon centre's distance from its parent (`far`), its balloon's radius and the balloon centre's
    // distance from it along its facing; per child, its direction in its parent's frame (the parent's facing is +y)
    let mut far = vec![0.0; n];
    let mut balloon = radius.to_vec();
    let mut offset = vec![0.0; n];
    let mut towards = vec![[0.0, 1.0, 0.0]; n];
    for &v in order.iter().rev() {
        if children[v].is_empty() {
            continue;
        }
        let mut kids: Vec<usize> = children[v].iter().map(|&c| c as usize).collect();
        kosmeo_core::sort::nodes(&mut kids, &mut |a, b| {
            balloon[b].total_cmp(&balloon[a]).then(a.cmp(&b))
        });
        // Off the root the biggest child carries straight on and the rest ring the node at right angles: sharing one
        // sphere, every fork would double the balloon (2^depth on a deep tree)
        let trunk = v != root;
        let nearest = |c: usize| (balloon[c] + radius[v] + gap).max(offset[c] + length);
        let directions: Vec<Point3> = if trunk {
            #[allow(clippy::cast_precision_loss, reason = "a child count")]
            let step = std::f64::consts::TAU / (kids.len() - 1).max(1) as f64;
            std::iter::once([0.0, 1.0, 0.0])
                .chain(
                    std::iter::successors(Some(0.0), |a| Some(a + step))
                        .take(kids.len() - 1)
                        .map(|a| sphere::direction(a, 0.0)),
                )
                .collect()
        } else {
            sphere::spiral(kids.len(), -1.0)
        };
        // Each child's distance out, biggest first: as near as it may be without touching the children placed before
        // it, so a small child beside a big one sits close in
        let mut out: Vec<f64> = kids.iter().map(|&c| nearest(c)).collect();
        let touches = |out: &[f64], a: usize, b: usize| {
            let (p, q) = (
                directions[a].map(|x| x * out[a]),
                directions[b].map(|x| x * out[b]),
            );
            distance(&p, &q) < balloon[kids[a]] + balloon[kids[b]] + gap
        };
        for a in 1..kids.len() {
            for _ in 0..GROWTHS {
                if !(0..a).any(|b| touches(&out, a, b)) {
                    break;
                }
                out[a] *= GROW;
            }
        }
        let at = |i: usize| -> Point3 { directions[i].map(|x| x * out[i]) };
        for (i, (&c, &q)) in kids.iter().zip(&directions).enumerate() {
            towards[c] = q;
            far[c] = out[i];
        }
        // The balloon: the least sphere centred on the node's facing (+y) that holds the node and its children's
        // balloons; its reach is convex along the axis. The root stays the centre of its own
        let reach = |t: f64| -> f64 {
            kids.iter()
                .enumerate()
                .map(|(i, &c)| {
                    let q = at(i);
                    distance(&[q[0], q[1] - t, q[2]], &[0.0; 3]) + balloon[c]
                })
                .fold(radius[v] + t, f64::max)
        };
        let t = if v == root {
            0.0
        } else {
            let (mut low, mut high) = (0.0, out.iter().copied().fold(0.0, f64::max));
            for _ in 0..64 {
                let a = low + (high - low) / 3.0;
                let b = high - (high - low) / 3.0;
                if reach(a) <= reach(b) {
                    high = b;
                } else {
                    low = a;
                }
            }
            f64::midpoint(low, high)
        };
        offset[v] = t;
        balloon[v] = reach(t);
    }
    // Top down: each node faces away from its parent; its children's balloon centres on its sphere, in its frame
    let mut p = vec![[0.0; 3]; n];
    let mut facing = vec![[0.0, 1.0, 0.0]; n];
    let mut depth = vec![0_u32; n];
    for &v in &order {
        // A ring always starts on its frame's side axis: the turn keeps one depth's out of the plane of the last's
        let frame = turned(frame(facing[v]), f64::from(depth[v]) * math::GOLDEN);
        for &c in &children[v] {
            let c = c as usize;
            depth[c] = depth[v] + 1;
            let q = towards[c];
            let world: Point3 = std::array::from_fn(|k| {
                q[0] * frame[0][k] + q[1] * frame[1][k] + q[2] * frame[2][k]
            });
            let out = far[c] - offset[c];
            p[c] = std::array::from_fn(|k| p[v][k] + out * world[k]);
            facing[c] = world;
        }
    }
    let balloons = (0..n)
        .map(|v| {
            (
                std::array::from_fn(|k| p[v][k] + offset[v] * facing[v][k]),
                balloon[v],
            )
        })
        .collect();
    (p, balloons)
}

/// An orthonormal frame `[side, up, front]` with `up` the given unit direction.
fn frame(up: Point3) -> [Point3; 3] {
    let helper = if up[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let side = unit(cross(helper, up));
    [side, up, cross(side, up)]
}

/// `frame` turned about its `up` by `angle`, from `side` towards `front`.
fn turned([side, up, front]: [Point3; 3], angle: f64) -> [Point3; 3] {
    let (sin, cos) = (math::sin(angle), math::cos(angle));
    [
        std::array::from_fn(|k| cos * side[k] + sin * front[k]),
        up,
        std::array::from_fn(|k| cos * front[k] - sin * side[k]),
    ]
}

fn cross(a: Point3, b: Point3) -> Point3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: Point3) -> Point3 {
    let size = distance(&a, &[0.0; 3]);
    a.map(|x| x / size)
}

pub(crate) fn distance(a: &Point3, b: &Point3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// The tree under `root` in pre-order, a parent before its children.
fn preorder(children: &[Vec<u32>], root: usize) -> Vec<usize> {
    let mut order = Vec::new();
    let mut stack = vec![root];
    while let Some(v) = stack.pop() {
        order.push(v);
        for &c in children[v].iter().rev() {
            stack.push(c as usize);
        }
    }
    order
}

/// Each part of `forest` placed by `place` (its root at the origin), the parts side by side along x, each
/// [`TREE_GAP`] L clear of the last, as `tree` places them.
fn side_by_side(
    forest: &trees::Forest,
    radius: &[f64],
    length: f64,
    mut place: impl FnMut(usize) -> Vec<Point3>,
) -> Vec<Point3> {
    let mut p = vec![[0.0; 3]; radius.len()];
    let mut right_edge = f64::NEG_INFINITY;
    for (part, root) in &forest.parts {
        let local = place(*root);
        let left = part
            .iter()
            .map(|&v| local[v][0] - radius[v])
            .fold(f64::INFINITY, f64::min);
        let right = part
            .iter()
            .map(|&v| local[v][0] + radius[v])
            .fold(f64::NEG_INFINITY, f64::max);
        let offset = if right_edge.is_finite() {
            right_edge + TREE_GAP * length - left
        } else {
            -left
        };
        for &v in part {
            p[v] = [local[v][0] + offset, local[v][1], local[v][2]];
        }
        right_edge = right + offset;
    }
    p
}

/// Centred on the y axis (x and z by the bounding box); y stays, so the root's depth is at y = 0.
fn centre_across(p: &mut [Point3]) {
    if p.is_empty() {
        return;
    }
    for k in [0, 2] {
        let low = p.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min);
        let high = p.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max);
        let middle = f64::midpoint(low, high);
        for q in p.iter_mut() {
            q[k] -= middle;
        }
    }
}

#[cfg(test)]
mod tests {
    use kosmeo_core::budget::Budget;
    use kosmeo_core::rng::Rng;
    use kosmeo_core::{Dimensions, Graph, LayoutError, LayoutOptions};

    use super::*;

    const L: f64 = 55.0;

    /// A random recursive tree of `n` nodes: node i hangs from one of the nodes before it.
    fn tree(n: u32, seed: u64) -> GraphInput {
        let mut rng = Rng::new(seed);
        let edges = (1..n)
            .map(|v| [u32::try_from(rng.below(v as usize)).unwrap(), v])
            .collect();
        GraphInput::new(n, edges)
    }

    /// Two trees side by side, 88 and 19 nodes.
    fn forest() -> GraphInput {
        let mut edges = tree(88, 3).edges;
        edges.extend(tree(19, 19).edges.iter().map(|[a, b]| [a + 88, b + 88]));
        GraphInput::new(107, edges)
    }

    /// A random DAG of `n` nodes, each edge from a lower index to a higher one, a few long.
    fn dag(n: u32, seed: u64) -> GraphInput {
        let mut rng = Rng::new(seed);
        let edges = (1..n)
            .flat_map(|v| {
                let near = u32::try_from(rng.below(v as usize)).unwrap();
                let far = u32::try_from(rng.below(v as usize)).unwrap();
                [[near, v], [far, v]]
            })
            .collect();
        GraphInput::new(n, edges)
    }

    fn options(preset: Preset) -> LayoutOptions {
        LayoutOptions {
            dimensions: Dimensions::Three,
            ..LayoutOptions::preset(preset)
        }
    }

    /// The run's positions through `create`, after checking they are 3 finite floats a node, the same bytes on a
    /// second run, and that no two spheres overlap.
    fn run(input: &GraphInput, preset: Preset) -> Vec<Point3> {
        let once = || {
            let mut run = crate::create(input, &options(preset)).expect("the 3D form is built");
            assert!(run.step(1).done);
            run.result()
        };
        let result = once();
        assert_eq!(
            result.positions.len(),
            3 * input.node_count as usize,
            "{preset:?}"
        );
        assert!(result.positions.iter().all(|x| x.is_finite()), "{preset:?}");
        let bits = |r: &kosmeo_core::LayoutResult| -> Vec<u32> {
            r.positions.iter().map(|x| x.to_bits()).collect()
        };
        assert_eq!(bits(&result), bits(&once()), "{preset:?}");
        assert_eq!(result.measures.node_overlaps, 0, "{preset:?}");
        assert!(!result.measures.partial, "{preset:?}");
        assert_eq!(result.layer, vec![0; input.node_count as usize]);
        result
            .positions
            .as_chunks::<3>()
            .0
            .iter()
            .map(|q| q.map(f64::from))
            .collect()
    }

    fn radii(input: &GraphInput) -> Vec<f64> {
        kosmeo_core::boxes::Boxes::new(input, &kosmeo_core::options::Tuning::DEFAULT).radius
    }

    fn overlaps(p: &[Point3], radius: &[f64]) -> usize {
        kosmeo_core::measure3::sphere_overlaps(p, radius, &mut Budget::unlimited()).len()
    }

    /// [`overlaps`] among the nodes of `part` only (the others stay at the origin).
    fn overlaps_in(part: &[usize], p: &[Point3], radius: &[f64]) -> usize {
        let q: Vec<Point3> = part.iter().map(|&v| p[v]).collect();
        let r: Vec<f64> = part.iter().map(|&v| radius[v]).collect();
        overlaps(&q, &r)
    }

    #[test]
    fn ball_puts_every_node_on_one_sphere() {
        for input in [
            tree(300, 3),
            GraphInput::new(88, kosmeo_test_graphs::gnm(88, 319)),
        ] {
            run(&input, Preset::Circle);
            let radius = radii(&input);
            let (p, start) = ball(&input, &radius, L, &options(Preset::Circle));
            assert_ne!(start, "");
            let size = distance(&p[0], &[0.0; 3]);
            assert!(size > 0.0);
            for q in &p {
                assert!((distance(q, &[0.0; 3]) - size).abs() < 1e-9, "{q:?}");
            }
            assert_eq!(overlaps(&p, &radius), 0);
            // The closest two are the largest spheres plus the gap apart
            assert!((sphere::closest(&p) - (14.0 + NODE_GAP * L)).abs() < 1e-9);
        }
        let mut one = crate::create(&GraphInput::new(1, Vec::new()), &options(Preset::Circle))
            .expect("one node");
        assert_eq!(one.result().positions, vec![0.0; 3]);
        assert!(one.step(1).done);
        let chosen = run_result(&tree(19, 3), Preset::Circle).chosen;
        assert!(chosen.circle_start.is_some());
        assert_eq!(chosen.engine, "layered");
    }

    fn run_result(input: &GraphInput, preset: Preset) -> kosmeo_core::LayoutResult {
        let mut run = crate::create(input, &options(preset)).unwrap();
        run.step(1);
        run.result()
    }

    #[test]
    fn cone_puts_each_depth_on_a_ring_one_pitch_below_the_last() {
        for input in [tree(300, 19), forest()] {
            run(&input, Preset::Tree);
            let radius = radii(&input);
            let graph = Graph::new(&input);
            let forest = trees::forest(&input, &graph, None);
            let mut all = vec![[0.0; 3]; radius.len()];
            for (part, root) in &forest.parts {
                let p = cone(&forest, *root, &radius, L);
                let ring = |v: usize| {
                    kosmeo_core::math::hypot(p[v][0] - p[*root][0], p[v][2] - p[*root][2])
                };
                // The pitch: L, or the widest ring's radius over the depth where that is more
                let deepest = part.iter().map(|&v| forest.depth[v]).max().unwrap_or(0);
                let widest = part.iter().map(|&v| ring(v)).fold(0.0, f64::max);
                let pitch = if deepest > 0 {
                    L.max(CONE_HEIGHT * widest / f64::from(deepest))
                } else {
                    L
                };
                if deepest > 0 {
                    let height = -part.iter().map(|&v| p[v][1]).fold(0.0, f64::min);
                    assert!(
                        height >= CONE_HEIGHT * widest - 1e-6 || pitch == L,
                        "{height} for rings to {widest}"
                    );
                }
                let mut at = vec![None; part.len() + 1];
                for &v in part {
                    let d = forest.depth[v] as usize;
                    assert_eq!(p[v][1], -f64::from(forest.depth[v]) * pitch, "{v}");
                    let r = *at[d].get_or_insert(ring(v));
                    assert!((ring(v) - r).abs() < 1e-9, "{v}");
                    all[v] = p[v];
                }
                assert_eq!(overlaps_in(part, &p, &radius), 0);
            }
            // The whole drawing: the parts side by side
            let (p, _, _) = place(&input, &graph, &radius, L, &options(Preset::Tree));
            assert_eq!(overlaps(&p, &radius), 0);
            assert!(p.iter().zip(&all).all(|(q, r)| q[1] == r[1]));
        }
    }

    #[test]
    fn stack_puts_every_node_on_its_layers_plane() {
        let input = dag(300, 88);
        run(&input, Preset::Layered);
        let radius = radii(&input);
        let (p, _) = stack(
            &input,
            &kosmeo_core::Graph::new(&input),
            &radius,
            L,
            &options(Preset::Layered),
        );
        let n = radius.len();
        let flip = crate::cycles::reversed(n, &input.edges);
        let oriented: Vec<[u32; 2]> = input
            .edges
            .iter()
            .zip(&flip)
            .filter(|([a, b], _)| a != b)
            .map(|(&[a, b], &f)| if f { [b, a] } else { [a, b] })
            .collect();
        let layer = crate::layers::assign_up_to(
            n,
            &oriented,
            kosmeo_core::LayoutOptions::default().simplex_up_to as usize,
        );
        for v in 0..n {
            assert_eq!(p[v][1], -f64::from(layer[v]) * L, "{v}");
        }
        assert_eq!(overlaps(&p, &radius), 0);
        // A layer of w nodes is about sqrt(w) wide, not w
        let widest = (0..n)
            .map(|v| p[v][0].abs().max(p[v][2].abs()))
            .fold(0.0, f64::max);
        assert!(widest < 300.0 * (14.0 + NODE_GAP * L) / 4.0, "{widest}");
        run(&tree(88, 3), Preset::Layered);
    }

    #[test]
    fn onion_puts_each_depth_on_a_shell_and_each_child_in_its_parents_cell() {
        for input in [tree(300, 88), forest()] {
            run(&input, Preset::Radial);
            let radius = radii(&input);
            let graph = Graph::new(&input);
            let forest = trees::forest(&input, &graph, None);
            for (part, root) in &forest.parts {
                let (p, cell) = onion(&forest, *root, &radius, L);
                let mut shell = vec![None; part.len() + 1];
                for &v in part {
                    let d = forest.depth[v] as usize;
                    let r = distance(&p[v], &p[*root]);
                    let at = *shell[d].get_or_insert(r);
                    assert!((r - at).abs() < 1e-9, "{v}");
                    if d > 0 {
                        assert!(r >= f64::from(forest.depth[v]) * L - 1e-9);
                    }
                    for &c in &forest.children[v] {
                        let c = c as usize;
                        let towards = unit(p[c]);
                        assert!(cell[v].contains(towards, 1e-9), "{c} outside {v}");
                    }
                }
                assert_eq!(overlaps_in(part, &p, &radius), 0);
            }
        }
    }

    #[test]
    fn bubble_keeps_sibling_balloons_apart_and_each_subtree_in_its_balloon() {
        for input in [tree(300, 3), forest()] {
            run(&input, Preset::Balloon);
            let radius = radii(&input);
            let graph = Graph::new(&input);
            let forest = trees::forest(&input, &graph, None);
            for (part, root) in &forest.parts {
                let (p, balloon) = bubble(&forest.children, *root, &radius, L);
                for &v in part {
                    let kids = &forest.children[v];
                    for (i, &a) in kids.iter().enumerate() {
                        for &b in &kids[i + 1..] {
                            let ((ca, ra), (cb, rb)) = (balloon[a as usize], balloon[b as usize]);
                            assert!(distance(&ca, &cb) >= ra + rb, "{a} and {b}");
                        }
                    }
                    // Every node of the subtree inside the balloon
                    let (centre, size) = balloon[v];
                    let mut below = vec![v];
                    while let Some(u) = below.pop() {
                        assert!(
                            distance(&p[u], &centre) + radius[u] <= size + 1e-6,
                            "{u} in {v}"
                        );
                        below.extend(forest.children[u].iter().map(|&c| c as usize));
                    }
                }
                assert_eq!(overlaps_in(part, &p, &radius), 0);
            }
        }
        // A chain stays a line
        let chain = GraphInput::new(19, (0..18).map(|v| [v, v + 1]).collect());
        let p = run(&chain, Preset::Balloon);
        for v in 1..18 {
            let (a, b) = (p[v - 1], p[v + 1]);
            let along = distance(&a, &p[v]) + distance(&p[v], &b) - distance(&a, &b);
            assert!(along < 1e-2, "{v}");
        }
    }

    #[test]
    fn bubble_turns_each_depth_so_a_binary_tree_is_no_plane() {
        // Two children a node at most: without the turn every side child lands in (nearly) one plane with the trunk
        let binary = GraphInput::new(41, (1..41).map(|v| [(v - 1) / 2, v]).collect());
        // A caterpillar: a chain with a leaf on every node
        let caterpillar = GraphInput::new(41, (1..41).map(|v| [v - (2 - v % 2), v]).collect());
        for input in [binary, caterpillar] {
            let p = run(&input, Preset::Balloon);
            let thickness = kosmeo_core::measure3::thickness(&p);
            assert!(thickness > 0.08, "{thickness}");
        }
    }

    #[test]
    fn bubble_stays_in_proportion_on_a_deep_tree() {
        // grafeo-ui's deep tree, 29 levels with a fork at most: one sphere per family doubled the balloon at each fork,
        // to 7e6 edge lengths across. Now within half again the plane's balloon
        let input = GraphInput::new(1_000, kosmeo_test_graphs::deep_tree(1_000));
        let extent = |p: &[f64], d: usize| -> f64 {
            (0..d)
                .map(|k| {
                    let axis = p.iter().skip(k).step_by(d);
                    let (low, high) = axis
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), &x| {
                            (l.min(x), h.max(x))
                        });
                    high - low
                })
                .fold(0.0, f64::max)
        };
        let space: Vec<f64> = run(&input, Preset::Balloon).concat();
        let mut plane = crate::create(&input, &LayoutOptions::preset(Preset::Balloon)).unwrap();
        while !plane.step(1_000).done {}
        let flat: Vec<f64> = plane
            .result()
            .positions
            .iter()
            .map(|&x| f64::from(x))
            .collect();
        let (bubble, balloon) = (extent(&space, 3), extent(&flat, 2));
        assert!(
            bubble < 1.5 * balloon,
            "bubble {:.0} L, balloon {:.0} L",
            bubble / L,
            balloon / L
        );
    }

    #[test]
    fn the_forms_refuse_what_places_by_hand_or_in_the_plane() {
        let input = tree(19, 3);
        let forms = [
            Preset::Circle,
            Preset::Tree,
            Preset::Layered,
            Preset::Radial,
            Preset::Balloon,
        ];
        let refused = |preset: Preset, option: &'static str, set: LayoutOptions| {
            assert_eq!(
                crate::create(&input, &set).err(),
                Some(LayoutError::Unsupported {
                    option,
                    layout: preset.name_3d().unwrap()
                }),
                "{preset:?} {option}"
            );
        };
        for preset in forms {
            let base = options(preset);
            let cases = [
                (
                    "frame",
                    LayoutOptions {
                        frame: Some([800.0, 600.0]),
                        ..base.clone()
                    },
                ),
                (
                    "previous",
                    LayoutOptions {
                        previous: Some(vec![0.0; 57]),
                        ..base.clone()
                    },
                ),
                (
                    "pinned",
                    LayoutOptions {
                        pinned: Some(vec![false; 19]),
                        ..base.clone()
                    },
                ),
                (
                    "anchor",
                    LayoutOptions {
                        anchor: Some(3),
                        ..base.clone()
                    },
                ),
                (
                    "hide",
                    LayoutOptions {
                        hide: Hide::Auto,
                        ..base.clone()
                    },
                ),
                (
                    "budget",
                    LayoutOptions {
                        budget: WorkBudget::Units(1_988),
                        ..base.clone()
                    },
                ),
                (
                    "leaf_stacking",
                    LayoutOptions {
                        leaf_stacking: Switch::On,
                        ..base.clone()
                    },
                ),
                (
                    "subtree_rows",
                    LayoutOptions {
                        subtree_rows: Switch::On,
                        ..base.clone()
                    },
                ),
                (
                    "block_width",
                    LayoutOptions {
                        block_width: Some(3),
                        ..base.clone()
                    },
                ),
                (
                    "band_width",
                    LayoutOptions {
                        band_width: Some(19),
                        ..base.clone()
                    },
                ),
            ];
            for (option, set) in cases {
                refused(preset, option, set);
            }
            // The plane's automatic packing is ignored, not refused
            assert!(crate::create(&input, &base).is_ok());
        }
        refused(
            Preset::Circle,
            "circle_lift",
            LayoutOptions {
                circle_lift: true,
                ..options(Preset::Circle)
            },
        );
        refused(
            Preset::Tree,
            "tree_direction",
            LayoutOptions {
                tree_direction: TreeDirection::Right,
                ..options(Preset::Tree)
            },
        );
    }

    #[test]
    fn a_short_edge_length_still_keeps_the_depths_apart() {
        let input = GraphInput::new(10, (0..9).map(|v| [v, v + 1]).collect());
        for preset in [Preset::Layered, Preset::Tree, Preset::Radial] {
            let options = LayoutOptions {
                edge_length: 5.0,
                ..options(preset)
            };
            let mut run = crate::create(&input, &options).expect("built");
            assert!(run.step(1).done);
            assert_eq!(run.result().measures.node_overlaps, 0, "{preset:?}");
        }
    }
}
