//! The grouped layout (`grouped`, `islands` in 3D), design section 10: the nodes of one group in a region of their
//! own. Groups come from `group`, else from `node_type`, else from communities found by Louvain in a fixed order
//! ([`GroupSource::Auto`]); a caller may name the source instead. This module sets the groups, the start and the group
//! boxes; the term that keeps each group together and the others out is [`crate::terms::group`].

use std::collections::BTreeMap;

use kosmeo_core::geometry::Point;
use kosmeo_core::{Graph, GraphInput, LayoutError, Result, math};

/// Where `grouped` takes its groups from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupSource {
    /// `group` when given, else `node_type` when given, else communities.
    #[default]
    Auto,
    /// The input's `group`; refused without it.
    Given,
    /// The input's `node_type`; refused without it.
    NodeType,
    /// Communities found by Louvain, whatever the input carries.
    Communities,
}

impl GroupSource {
    /// The name the result's `chosen.group_source` reports: the input field it came from, or `"communities"`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Given => "group",
            Self::NodeType => "node_type",
            Self::Communities => "communities",
        }
    }
}

/// How `grouped` is drawn. The preset sets these; a caller of [`crate::create_with`] may set any of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupSettings {
    /// Where the groups come from.
    pub source: GroupSource,
    /// The weight of the `group` term, per node: how hard a node is held inside its group's region.
    pub weight: f64,
    /// A group's region: a disc of radius `region * sqrt(size)`, in hops in the start and node spacings in the term.
    pub region: f64,
    /// The gap kept between two regions, in the same units.
    pub gap: f64,
    /// Passes that push overlapping regions of the start apart, at most.
    pub start_passes: usize,
    /// Louvain levels at most.
    pub levels: usize,
    /// Passes over the nodes per Louvain level at most; a pass that moves no node ends the level sooner.
    pub passes_per_level: usize,
}

impl Default for GroupSettings {
    fn default() -> Self {
        Self {
            source: GroupSource::Auto,
            weight: 10_000_000.0,
            region: 0.6,
            gap: 1.0,
            start_passes: 100,
            levels: 10,
            passes_per_level: 20,
        }
    }
}

/// Each node's group, numbered `0..count` in increasing order of the caller's numbers (or, for communities, of their
/// lowest node), each group's size, and the source they came from (never `Auto`: what auto chose).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Groups {
    /// Where the groups came from.
    pub source: GroupSource,
    /// Per node, its group.
    pub of: Vec<u32>,
    /// Per group, its node count.
    pub size: Vec<u32>,
}

impl Groups {
    /// The number of groups.
    pub fn count(&self) -> usize {
        self.size.len()
    }
}

/// The groups of `input` from `settings.source`; with `Auto` its `group`, else its `node_type`, else the communities
/// of [`communities`].
///
/// # Errors
///
/// [`LayoutError::LengthMismatch`] when the source named is `Given` or `NodeType` and the input lacks that array.
pub fn groups(input: &GraphInput, graph: &Graph, settings: &GroupSettings) -> Result<Groups> {
    let missing = |what| LayoutError::LengthMismatch {
        what,
        per: "node",
        expected: graph.node_count(),
        got: 0,
    };
    let (source, labels) = match (settings.source, &input.group, &input.node_type) {
        (GroupSource::Auto | GroupSource::Given, Some(group), _) => {
            (GroupSource::Given, group.clone())
        }
        (GroupSource::Given, None, _) => return Err(missing("group")),
        (GroupSource::Auto | GroupSource::NodeType, None, Some(types))
        | (GroupSource::NodeType, Some(_), Some(types)) => (GroupSource::NodeType, types.clone()),
        (GroupSource::NodeType, _, None) => return Err(missing("node_type")),
        (GroupSource::Auto, None, None) | (GroupSource::Communities, ..) => (
            GroupSource::Communities,
            communities(graph, settings.levels, settings.passes_per_level),
        ),
    };
    // Dense numbers in increasing order of the labels, so groups come out in the caller's order
    let dense: BTreeMap<u32, u32> = labels
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<u32>>()
        .into_iter()
        .zip(0..)
        .collect();
    let of: Vec<u32> = labels.iter().map(|label| dense[label]).collect();
    let mut size = vec![0; dense.len()];
    for &g in &of {
        size[g as usize] += 1;
    }
    Ok(Groups { source, of, size })
}

/// Communities by Louvain (Blondel, Guillaume, Lambiotte and Lefebvre 2008) in a fixed order, so the same graph
/// always gives the same communities. A level starts with every node in a community of its own and makes passes over
/// the nodes in index order, moving each to the neighbouring community of the largest modularity gain; staying wins a
/// tie, then the community met first among its neighbours in adjacency order. Once a pass moves nothing (or after
/// `passes_per_level`), each community becomes one node of the next level, its inner edges a loop. At most `levels`
/// levels; a level that moves nothing ends it. A pass and an aggregation are each O(n + m) on the level's graph, which
/// only shrinks: the counts go into one array indexed by community and only the touched entries are cleared. Returned
/// as labels (a node of each community names it), renumbered in [`groups`].
///
/// # Panics
///
/// Never in practice: there are at most as many communities as nodes, and node indices come from a `u32` count.
pub fn communities(graph: &Graph, levels: usize, passes_per_level: usize) -> Vec<u32> {
    let n = graph.node_count();
    // The level's graph: per node, (neighbour, weight), a loop as one entry holding twice its inner weight
    let mut adjacency: Vec<Vec<(usize, f64)>> = (0..n)
        .map(|v| {
            graph
                .neighbours(v)
                .iter()
                .map(|&u| (u as usize, 1.0))
                .collect()
        })
        .collect();
    let mut member: Vec<usize> = (0..n).collect();
    let mut weight_to = vec![0.0; n];
    let mut touched = Vec::new();
    for _ in 0..levels {
        let size = adjacency.len();
        let degree: Vec<f64> = adjacency
            .iter()
            .map(|list| list.iter().map(|&(_, w)| w).sum())
            .collect();
        let twice_m: f64 = degree.iter().sum();
        if twice_m == 0.0 {
            break;
        }
        let mut community: Vec<usize> = (0..size).collect();
        let mut total = degree.clone();
        let mut any = false;
        for _ in 0..passes_per_level {
            let mut moved = false;
            for v in 0..size {
                let own = community[v];
                for &(u, w) in &adjacency[v] {
                    if u != v {
                        let c = community[u];
                        if weight_to[c] == 0.0 {
                            touched.push(c);
                        }
                        weight_to[c] += w;
                    }
                }
                total[own] -= degree[v];
                let gain = |c: usize| weight_to[c] - total[c] * degree[v] / twice_m;
                let mut best = (gain(own), own);
                for &c in &touched {
                    let g = gain(c);
                    if g > best.0 {
                        best = (g, c);
                    }
                }
                for &c in &touched {
                    weight_to[c] = 0.0;
                }
                touched.clear();
                total[best.1] += degree[v];
                if best.1 != own {
                    community[v] = best.1;
                    moved = true;
                }
            }
            any |= moved;
            if !moved {
                break;
            }
        }
        if !any {
            break;
        }
        // Communities renumbered in order of their first node, then folded into the next level's nodes
        let mut number = vec![usize::MAX; size];
        let mut count = 0;
        for &c in &community {
            if number[c] == usize::MAX {
                number[c] = count;
                count += 1;
            }
        }
        let mut members = vec![Vec::new(); count];
        for (v, &c) in community.iter().enumerate() {
            members[number[c]].push(v);
        }
        let mut folded = Vec::with_capacity(count);
        for nodes in &members {
            for &v in nodes {
                for &(u, w) in &adjacency[v] {
                    let c = number[community[u]];
                    if weight_to[c] == 0.0 {
                        touched.push(c);
                    }
                    weight_to[c] += w;
                }
            }
            folded.push(touched.iter().map(|&c| (c, weight_to[c])).collect());
            for &c in &touched {
                weight_to[c] = 0.0;
            }
            touched.clear();
        }
        for m in &mut member {
            *m = number[community[*m]];
        }
        adjacency = folded;
    }
    member
        .iter()
        .map(|&m| u32::try_from(m).expect("communities number at most the nodes"))
        .collect()
}

/// The grouped start from positions in hop units (the pivot start): each group drawn as it lies there, scaled about
/// its centre into its region (`settings.region * sqrt(size)` hops), then the regions pushed apart as boxes (along the
/// axis they are farthest apart on) until no two are closer than `settings.gap`, the smaller one moving more, packed
/// as components are: discs apart on a diagonal would still have overlapping bounding boxes. O(n) plus O(G^2) per pass
/// for G groups, at most `settings.start_passes`.
pub fn start(groups: &Groups, mut p: Vec<Point>, settings: &GroupSettings) -> Vec<Point> {
    let count = groups.count();
    let mut centre = vec![[0.0; 2]; count];
    for (v, &g) in groups.of.iter().enumerate() {
        let size = f64::from(groups.size[g as usize]);
        centre[g as usize][0] += p[v][0] / size;
        centre[g as usize][1] += p[v][1] / size;
    }
    let mut reach = vec![0.0_f64; count];
    for (v, &g) in groups.of.iter().enumerate() {
        let c = centre[g as usize];
        reach[g as usize] = reach[g as usize].max(math::hypot(p[v][0] - c[0], p[v][1] - c[1]));
    }
    let radius: Vec<f64> = groups
        .size
        .iter()
        .map(|&s| settings.region * f64::from(s).sqrt())
        .collect();
    // Members relative to their centre, fitted into the region
    for (v, &g) in groups.of.iter().enumerate() {
        let g = g as usize;
        let shrink = if reach[g] > 0.0 {
            radius[g] / reach[g]
        } else {
            0.0
        };
        let c = centre[g];
        p[v] = [(p[v][0] - c[0]) * shrink, (p[v][1] - c[1]) * shrink];
    }
    for _ in 0..settings.start_passes {
        let mut moved = false;
        for a in 0..count {
            for b in a + 1..count {
                let away = [centre[b][0] - centre[a][0], centre[b][1] - centre[a][1]];
                // Apart as boxes are: along the axis they are farthest apart on
                let axis = usize::from(away[1].abs() > away[0].abs());
                let apart = away[axis].abs();
                let need = radius[a] + radius[b] + settings.gap;
                if apart >= need {
                    continue;
                }
                moved = true;
                // Coincident centres part along x, the way fixed by the pair, so the result stays deterministic
                let mut direction = [0.0; 2];
                direction[axis] = if apart > 1e-9 {
                    away[axis].signum()
                } else if (a + b) % 2 == 0 {
                    1.0
                } else {
                    -1.0
                };
                let (sa, sb) = (f64::from(groups.size[a]), f64::from(groups.size[b]));
                let push = need - apart;
                let (share_a, share_b) = (sb / (sa + sb), sa / (sa + sb));
                for (k, d) in direction.iter().enumerate() {
                    centre[a][k] -= d * push * share_a;
                    centre[b][k] += d * push * share_b;
                }
            }
        }
        if !moved {
            break;
        }
    }
    for (v, &g) in groups.of.iter().enumerate() {
        let c = centre[g as usize];
        p[v] = [p[v][0] + c[0], p[v][1] + c[1]];
    }
    p
}

/// Per group in increasing group number, the box around its nodes' circles (spheres in 3D): the `D` low coordinates,
/// then the `D` high ones (`[min x, min y, max x, max y]` in the plane).
pub fn bounds<const D: usize>(groups: &Groups, p: &[[f64; D]], radius: &[f64]) -> Vec<f32> {
    let mut boxes = vec![([f64::INFINITY; D], [f64::NEG_INFINITY; D]); groups.count()];
    for (v, &g) in groups.of.iter().enumerate() {
        let (low, high) = &mut boxes[g as usize];
        let r = radius[v];
        for axis in 0..D {
            low[axis] = low[axis].min(p[v][axis] - r);
            high[axis] = high[axis].max(p[v][axis] + r);
        }
    }
    #[allow(
        clippy::cast_possible_truncation,
        reason = "positions are reported in f32; layouts stay far inside its range"
    )]
    boxes
        .iter()
        .flat_map(|(low, high)| low.iter().chain(high))
        .map(|&x| x as f32)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_cliques() -> GraphInput {
        // Two 5-cliques joined by one edge
        let mut edges = Vec::new();
        for base in [0, 5] {
            for a in 0..5 {
                for b in a + 1..5 {
                    edges.push([base + a, base + b]);
                }
            }
        }
        edges.push([4, 5]);
        GraphInput::new(10, edges)
    }

    #[test]
    fn louvain_finds_two_cliques() {
        let input = two_cliques();
        let found = groups(&input, &Graph::new(&input), &GroupSettings::default()).unwrap();
        assert_eq!(found.source, GroupSource::Communities);
        assert_eq!(found.of, vec![0, 0, 0, 0, 0, 1, 1, 1, 1, 1]);
        assert_eq!(found.size, vec![5, 5]);
    }

    #[test]
    fn communities_are_the_same_every_run() {
        let input = GraphInput::new(300, kosmeo_test_graphs::clustered(300, 1_200).edges);
        let graph = Graph::new(&input);
        assert_eq!(communities(&graph, 10, 20), communities(&graph, 10, 20));
    }

    #[test]
    fn groups_come_from_group_then_node_type_then_communities() {
        let base = two_cliques();
        let typed = GraphInput {
            node_type: Some(vec![3, 1, 3, 1, 3, 1, 3, 1, 3, 1]),
            ..base.clone()
        };
        let graph = Graph::new(&base);
        let auto = GroupSettings::default();
        let found = groups(&typed, &graph, &auto).unwrap();
        assert_eq!(found.of, vec![1, 0, 1, 0, 1, 0, 1, 0, 1, 0]);
        assert_eq!(found.source, GroupSource::NodeType);
        let grouped = GraphInput {
            group: Some(vec![9, 9, 2, 2, 2, 2, 2, 2, 9, 40]),
            ..typed
        };
        let found = groups(&grouped, &graph, &auto).unwrap();
        assert_eq!(found.of, vec![1, 1, 0, 0, 0, 0, 0, 0, 1, 2]);
        assert_eq!(found.size, vec![6, 3, 1]);
        assert_eq!(found.source, GroupSource::Given);
        // A named source wins over what auto would take, and is refused when the input lacks it
        let named = |source| GroupSettings {
            source,
            ..GroupSettings::default()
        };
        let by_type = groups(&grouped, &graph, &named(GroupSource::NodeType)).unwrap();
        assert_eq!(by_type.of, vec![1, 0, 1, 0, 1, 0, 1, 0, 1, 0]);
        let found = groups(&grouped, &graph, &named(GroupSource::Communities)).unwrap();
        assert_eq!(found.of, vec![0, 0, 0, 0, 0, 1, 1, 1, 1, 1]);
        for (source, what) in [
            (GroupSource::Given, "group"),
            (GroupSource::NodeType, "node_type"),
        ] {
            assert!(matches!(
                groups(&base, &graph, &named(source)),
                Err(LayoutError::LengthMismatch { what: got, .. }) if got == what
            ));
        }
    }

    #[test]
    fn start_regions_do_not_overlap() {
        let groups = Groups {
            source: GroupSource::Given,
            of: vec![0, 0, 0, 1, 1, 1, 2, 2, 2],
            size: vec![3, 3, 3],
        };
        // Every group starts on top of the others
        let p: Vec<Point> = (0..9)
            .map(|v| [f64::from(v % 3), f64::from(v / 3 % 2)])
            .collect();
        let settings = GroupSettings::default();
        let placed = start(&groups, p, &settings);
        let centre = |g: usize| {
            let members: Vec<&Point> = (0..9).filter(|v| v / 3 == g).map(|v| &placed[v]).collect();
            [
                members.iter().map(|q| q[0]).sum::<f64>() / 3.0,
                members.iter().map(|q| q[1]).sum::<f64>() / 3.0,
            ]
        };
        for a in 0..3 {
            for b in a + 1..3 {
                let (ca, cb) = (centre(a), centre(b));
                let apart = math::hypot(ca[0] - cb[0], ca[1] - cb[1]);
                assert!(
                    apart >= 2.0 * settings.region * 3.0_f64.sqrt() + settings.gap - 1e-9,
                    "{a} {b}: {apart}"
                );
            }
        }
    }

    #[test]
    fn bounds_hold_each_group_in_group_order() {
        let groups = Groups {
            source: GroupSource::Given,
            of: vec![1, 0, 1],
            size: vec![1, 2],
        };
        let p = [[0.0, 0.0], [10.0, 5.0], [4.0, -2.0]];
        assert_eq!(
            bounds(&groups, &p, &[1.0; 3]),
            vec![9.0, 4.0, 11.0, 6.0, -1.0, -3.0, 5.0, 1.0]
        );
    }
}
