//! Cycle removal: few edges reversed so the graph flows one way (Eades, Lin and Smyth 1993). Sinks go to the end of
//! an order and sources to the front, and when neither is left, the node with the most more edges out than in goes
//! to the front; an edge pointing backwards in that order is reversed. Linear in nodes and edges up to a log factor;
//! ties go to the lowest index, so the result is deterministic.

use std::collections::BTreeSet;

/// Per edge, whether it is reversed so `edges` has no cycle. Self-loops are never reversed (they make no layer).
pub fn reversed(n: usize, edges: &[[u32; 2]]) -> Vec<bool> {
    let place = order(n, edges);
    edges
        .iter()
        .map(|&[a, b]| place[a as usize] > place[b as usize])
        .collect()
}

/// Each node's place in the Eades-Lin-Smyth order.
fn order(n: usize, edges: &[[u32; 2]]) -> Vec<usize> {
    let (mut out, mut into) = (vec![Vec::new(); n], vec![Vec::new(); n]);
    let (mut outs, mut ins) = (vec![0_i64; n], vec![0_i64; n]);
    for &[a, b] in edges {
        if a != b {
            out[a as usize].push(b);
            into[b as usize].push(a);
            outs[a as usize] += 1;
            ins[b as usize] += 1;
        }
    }
    // Nodes still in the graph, keyed by (out - in) descending then index ascending; sinks and sources apart
    let mut by_delta: BTreeSet<(i64, usize)> = (0..n).map(|v| (ins[v] - outs[v], v)).collect();
    let mut gone = vec![false; n];
    let (mut front, mut back) = (Vec::with_capacity(n), Vec::new());
    let mut sinks: BTreeSet<usize> = (0..n).filter(|&v| outs[v] == 0).collect();
    let mut sources: BTreeSet<usize> = (0..n).filter(|&v| ins[v] == 0 && outs[v] > 0).collect();
    let mut remove = |v: usize,
                      gone: &mut Vec<bool>,
                      by_delta: &mut BTreeSet<(i64, usize)>,
                      sinks: &mut BTreeSet<usize>,
                      sources: &mut BTreeSet<usize>| {
        gone[v] = true;
        by_delta.remove(&(ins[v] - outs[v], v));
        sinks.remove(&v);
        sources.remove(&v);
        for &u in &out[v] {
            let u = u as usize;
            if !gone[u] {
                by_delta.remove(&(ins[u] - outs[u], u));
                ins[u] -= 1;
                by_delta.insert((ins[u] - outs[u], u));
                if ins[u] == 0 && outs[u] > 0 {
                    sources.insert(u);
                }
            }
        }
        for &u in &into[v] {
            let u = u as usize;
            if !gone[u] {
                by_delta.remove(&(ins[u] - outs[u], u));
                outs[u] -= 1;
                by_delta.insert((ins[u] - outs[u], u));
                if outs[u] == 0 {
                    sources.remove(&u);
                    sinks.insert(u);
                }
            }
        }
    };
    while let Some(&(_, first)) = by_delta.first() {
        if let Some(&v) = sinks.first() {
            remove(v, &mut gone, &mut by_delta, &mut sinks, &mut sources);
            back.push(v);
        } else if let Some(&v) = sources.first() {
            remove(v, &mut gone, &mut by_delta, &mut sinks, &mut sources);
            front.push(v);
        } else {
            // The most more edges out than in: the smallest in - out, the lowest index on a tie
            remove(first, &mut gone, &mut by_delta, &mut sinks, &mut sources);
            front.push(first);
        }
    }
    let mut place = vec![0; n];
    for (i, &v) in front.iter().chain(back.iter().rev()).enumerate() {
        place[v] = i;
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether the edges, with the reversed ones turned round, have no cycle.
    fn acyclic(n: usize, edges: &[[u32; 2]], flip: &[bool]) -> bool {
        let mut into = vec![0; n];
        let mut out = vec![Vec::new(); n];
        for (&[a, b], &f) in edges.iter().zip(flip) {
            let (a, b) = if f { (b, a) } else { (a, b) };
            if a != b {
                out[a as usize].push(b as usize);
                into[b as usize] += 1;
            }
        }
        let mut ready: Vec<usize> = (0..n).filter(|&v| into[v] == 0).collect();
        let mut seen = 0;
        while let Some(v) = ready.pop() {
            seen += 1;
            for &u in &out[v] {
                into[u] -= 1;
                if into[u] == 0 {
                    ready.push(u);
                }
            }
        }
        seen == n
    }

    #[test]
    fn a_graph_without_cycles_keeps_every_edge() {
        let edges = [[0, 1], [1, 2], [0, 2], [2, 3]];
        assert_eq!(reversed(4, &edges), [false; 4]);
    }

    #[test]
    fn a_cycle_loses_one_edge_and_the_result_flows_one_way() {
        let edges = [[0, 1], [1, 2], [2, 3], [3, 0]];
        let flip = reversed(4, &edges);
        assert_eq!(flip.iter().filter(|&&f| f).count(), 1);
        assert!(acyclic(4, &edges, &flip));
    }

    #[test]
    fn random_graphs_come_out_acyclic_with_few_reversals() {
        let mut rng = kosmeo_core::rng::Rng::new(3);
        for _ in 0..20 {
            let n = 60;
            let edges: Vec<[u32; 2]> = (0..180)
                .map(|_| {
                    [
                        u32::try_from(rng.below(n)).expect("small"),
                        u32::try_from(rng.below(n)).expect("small"),
                    ]
                })
                .collect();
            let flip = reversed(n, &edges);
            assert!(acyclic(n, &edges, &flip));
            // Eades-Lin-Smyth reverses at most m/2 - n/6 edges
            assert!(flip.iter().filter(|&&f| f).count() <= 180 / 2 - 60 / 6);
            assert_eq!(flip, reversed(n, &edges), "deterministic");
        }
    }

    #[test]
    fn self_loops_are_kept() {
        assert_eq!(reversed(2, &[[0, 0], [0, 1]]), [false, false]);
    }
}
