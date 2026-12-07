//! The crossing terms on a dense graph (0.3.0 spec, E5 step 2b): a fixed, symmetric sample of edge pairs, drawn from
//! the seed once at create, in place of every pair the edge grid would hand over. A pair's terms sit in both its
//! edges' kept sums, so the sample is fixed: a fresh draw per query would break them. The crossing sums count the
//! sampled pairs only; [`PairSample::scale`] turns them into an estimate of the whole, where they are weighted.

use kosmeo_core::rng::Rng;

/// Each edge's sampled partners, sorted, and the scale from the sampled pairs to every pair the terms count.
#[derive(Debug, Clone, PartialEq)]
pub struct PairSample {
    /// Per edge, its partners in the sample, in id order, each pair listed at both its edges.
    pub partners: Vec<Vec<u32>>,
    /// The pairs the crossing terms count (two edges that share no node) over the pairs sampled. One ratio for every
    /// pair: it assumes each counted pair is equally likely in the sample, which holds while edges draw their full quota.
    /// An edge with fewer counted partners than the quota takes them all, so on uneven graphs its pairs weigh more
    /// than they should.
    pub scale: f64,
}

impl PairSample {
    /// About `per_edge` partners drawn for each edge of `edges` from `seed`, none sharing a node with it.
    /// An edge already holding that many from earlier edges' draws draws no more; one with fewer counted partners than
    /// that takes them all.
    ///
    /// # Panics
    ///
    /// Never in practice: edge ids come from a `u32` edge count.
    pub fn draw(edges: &[[u32; 2]], per_edge: usize, seed: u64) -> Self {
        let m = edges.len();
        let nodes = edges
            .iter()
            .flatten()
            .max()
            .map_or(0, |&top| top as usize + 1);
        let mut incident = vec![Vec::new(); nodes];
        for (e, ends) in (0_u32..).zip(edges) {
            for &end in ends {
                incident[end as usize].push(e);
            }
        }
        for list in &mut incident {
            list.dedup();
        }
        // Per edge, the edges sharing no node with it: a merge of its ends' incident lists, so memory stays O(m) (a
        // list of neighbouring edges per edge would hold the sum of the squared degrees)
        let counted: Vec<usize> = edges
            .iter()
            .map(|&[a, b]| {
                let (left, right) = (&incident[a as usize], &incident[b as usize]);
                let (mut at_left, mut at_right, mut near) = (0, 0, 0);
                while at_left < left.len() || at_right < right.len() {
                    match (left.get(at_left), right.get(at_right)) {
                        (Some(one), Some(other)) if one == other => {
                            (at_left, at_right) = (at_left + 1, at_right + 1);
                        }
                        (Some(one), Some(other)) if one < other => at_left += 1,
                        (Some(_), None) => at_left += 1,
                        _ => at_right += 1,
                    }
                    near += 1;
                }
                m - near
            })
            .collect();
        let shares = |e: usize, f: u32| {
            let [c, d] = edges[f as usize];
            edges[e].contains(&c) || edges[e].contains(&d)
        };
        let mut rng = Rng::new(seed);
        let mut partners = vec![std::collections::BTreeSet::new(); m];
        for e in 0..m {
            let id = u32::try_from(e).expect("edge ids come from u32 edge counts");
            let want = per_edge.min(counted[e]);
            if partners[e].len() >= want {
                continue;
            }
            let pick = |f: u32, partners: &mut [std::collections::BTreeSet<u32>]| {
                partners[e].insert(f);
                partners[f as usize].insert(id);
            };
            if counted[e] <= per_edge.saturating_mul(4) {
                // Few to choose from: every counted partner, then a partial shuffle picks
                let mut pool: Vec<u32> = (0..id)
                    .chain(id + 1..u32::try_from(m).expect("edge ids come from u32 edge counts"))
                    .filter(|&f| !shares(e, f))
                    .collect();
                let mut i = 0;
                while partners[e].len() < want {
                    let j = i + rng.below(pool.len() - i);
                    pool.swap(i, j);
                    pick(pool[i], &mut partners);
                    i += 1;
                }
            } else {
                while partners[e].len() < want {
                    let f =
                        u32::try_from(rng.below(m)).expect("edge ids come from u32 edge counts");
                    if !shares(e, f) {
                        pick(f, &mut partners);
                    }
                }
            }
        }
        let sampled = partners
            .iter()
            .map(std::collections::BTreeSet::len)
            .sum::<usize>()
            / 2;
        let counted_pairs = counted.iter().sum::<usize>() / 2;
        #[allow(clippy::cast_precision_loss, reason = "pair counts far below 2^53")]
        let scale = if sampled == 0 {
            1.0
        } else {
            counted_pairs as f64 / sampled as f64
        };
        Self {
            partners: partners
                .into_iter()
                .map(|set| set.into_iter().collect())
                .collect(),
            scale,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(seed: u64, nodes: usize, edges: usize) -> Vec<[u32; 2]> {
        let mut rng = Rng::new(seed);
        let node = |rng: &mut Rng| u32::try_from(rng.below(nodes)).unwrap();
        (0..edges)
            .map(|_| {
                loop {
                    let (a, b) = (node(&mut rng), node(&mut rng));
                    if a != b {
                        break [a, b];
                    }
                }
            })
            .collect()
    }

    fn adjacent(a: [u32; 2], b: [u32; 2]) -> bool {
        a.iter().any(|end| b.contains(end))
    }

    #[test]
    fn the_sample_is_symmetric_and_holds_only_pairs_the_terms_count() {
        let edges = graph(3, 60, 400);
        let sample = PairSample::draw(&edges, 16, 7);
        assert_eq!(sample.partners.len(), edges.len());
        for (e, partners) in sample.partners.iter().enumerate() {
            assert!(
                partners.windows(2).all(|w| w[0] < w[1]),
                "edge {e}: sorted, once each"
            );
            for &f in partners {
                let f = f as usize;
                assert_ne!(f, e);
                assert!(!adjacent(edges[e], edges[f]), "{e} and {f} share a node");
                assert!(
                    sample.partners[f].contains(&u32::try_from(e).unwrap()),
                    "{e} in {f}'s list"
                );
            }
            assert!(
                partners.len() >= 16,
                "edge {e} has {} partners",
                partners.len()
            );
        }
    }

    #[test]
    fn the_scale_is_every_counted_pair_over_the_sampled_ones() {
        let edges = graph(5, 40, 200);
        let sample = PairSample::draw(&edges, 8, 1);
        let mut counted = 0_u64;
        for e in 0..edges.len() {
            for f in e + 1..edges.len() {
                if !adjacent(edges[e], edges[f]) {
                    counted += 1;
                }
            }
        }
        let sampled: usize = sample.partners.iter().map(Vec::len).sum::<usize>() / 2;
        assert!(
            (sample.scale - counted as f64 / sampled as f64).abs() < 1e-9,
            "{}",
            sample.scale
        );
    }

    #[test]
    fn the_same_seed_draws_the_same_sample_and_another_seed_another() {
        let edges = graph(2, 80, 500);
        assert_eq!(
            PairSample::draw(&edges, 12, 4),
            PairSample::draw(&edges, 12, 4)
        );
        assert_ne!(
            PairSample::draw(&edges, 12, 4),
            PairSample::draw(&edges, 12, 5)
        );
    }

    #[test]
    fn an_edge_with_fewer_partners_than_asked_takes_every_one() {
        // A star plus one edge: the star's edges all share the hub, so each has only the one edge apart
        let mut edges: Vec<[u32; 2]> = (1..10).map(|v| [0, v]).collect();
        edges.push([10, 11]);
        let sample = PairSample::draw(&edges, 4, 9);
        for e in 0..9 {
            assert_eq!(sample.partners[e], vec![9]);
        }
        assert_eq!(sample.partners[9], (0..9).collect::<Vec<u32>>());
        assert!((sample.scale - 1.0).abs() < 1e-12);
    }
}
