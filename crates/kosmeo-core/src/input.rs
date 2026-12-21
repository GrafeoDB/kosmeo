//! The graph as the caller gives it: a node count and flat arrays (design section 2.1).

use crate::error::{LayoutError, Result};

/// A directed multigraph to lay out. Nodes are indices `0..node_count`; the caller maps its own ids to them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GraphInput {
    /// The number of nodes.
    pub node_count: u32,
    /// `[source, target]` pairs. Parallel edges and self-loops are allowed.
    pub edges: Vec<[u32; 2]>,
    /// Per node, an index into the caller's type names (for hiding a node type).
    pub node_type: Option<Vec<u32>>,
    /// Per edge, an index into the caller's type names (for hiding an edge type).
    pub edge_type: Option<Vec<u32>>,
    /// Per node, its radius in layout units (default 7).
    pub size: Option<Vec<f32>>,
    /// Per node, the `[width, height]` of its caption box in layout units; `[0, 0]` for none.
    pub caption: Option<Vec<[f32; 2]>>,
    /// Per node, its group for `grouped` (any numbering); without it `grouped` groups by `node_type`, and without
    /// that by communities it finds itself.
    pub group: Option<Vec<u32>>,
    /// Per edge, its weight, finite and at least 0 (`classic` only; 1 for every edge when `None`). Parallel edges are
    /// drawn as one, with the mean of their weights.
    pub edge_weights: Option<Vec<f32>>,
    /// Per edge, the length it should be drawn at, against the other edges' (`stress`, `kosmeo` and `springs` only):
    /// finite, above 0, the longest at most [`LENGTH_SPREAD`] times the shortest. Only their ratios count: one length
    /// for every edge asks for nothing. Parallel edges are drawn as one, with the mean of their
    /// lengths; a self-loop's counts for nothing.
    pub edge_lengths: Option<Vec<f32>>,
}

/// The longest of [`GraphInput::edge_lengths`] is at most this many times the shortest: drawn at the size of a page,
/// a shorter edge is under its nodes.
pub const LENGTH_SPREAD: f32 = 1_000.0;

impl GraphInput {
    /// A graph of `node_count` nodes and these edges, with no types, sizes or captions.
    pub fn new(node_count: u32, edges: Vec<[u32; 2]>) -> Self {
        Self {
            node_count,
            edges,
            ..Self::default()
        }
    }

    /// Checks that every edge names an existing node and every optional array has one entry per node or edge.
    ///
    /// # Errors
    ///
    /// [`LayoutError::EdgeOutOfRange`] for the first edge that names a missing node, and
    /// [`LayoutError::LengthMismatch`] for the first array of the wrong length, and [`LayoutError::OptionOutOfRange`]
    /// (option `edge_weights` or `edge_lengths`) for a weight that is negative or not finite, and for a length that
    /// isn't above 0, isn't finite, or is more than [`LENGTH_SPREAD`] times the shortest; also (option `size` or
    /// `caption`) for a size or caption width or height that is negative or not finite.
    pub fn check(&self) -> Result<()> {
        for (edge, pair) in self.edges.iter().enumerate() {
            if let Some(&node) = pair.iter().find(|&&node| node >= self.node_count) {
                return Err(LayoutError::EdgeOutOfRange {
                    edge,
                    node,
                    node_count: self.node_count,
                });
            }
        }
        let nodes = self.node_count as usize;
        let edges = self.edges.len();
        check_len(
            "node_type",
            "node",
            nodes,
            self.node_type.as_ref().map(Vec::len),
        )?;
        check_len(
            "edge_type",
            "edge",
            edges,
            self.edge_type.as_ref().map(Vec::len),
        )?;
        check_len("size", "node", nodes, self.size.as_ref().map(Vec::len))?;
        // A NaN size would panic the engines' grids, and an infinite one gives NaN positions
        check_finite("size", self.size.as_deref().unwrap_or_default())?;
        check_len("group", "node", nodes, self.group.as_ref().map(Vec::len))?;
        check_len(
            "edge_weights",
            "edge",
            edges,
            self.edge_weights.as_ref().map(Vec::len),
        )?;
        check_finite(
            "edge_weights",
            self.edge_weights.as_deref().unwrap_or_default(),
        )?;
        if let Some(lengths) = &self.edge_lengths {
            check_len("edge_lengths", "edge", edges, Some(lengths.len()))?;
            // A loop has no length to draw
            let drawn = || {
                let ends = self.edges.iter().zip(lengths);
                ends.filter(|([a, b], _)| a != b).map(|(_, &l)| l)
            };
            let shortest = drawn().filter(|l| *l > 0.0).fold(f32::MAX, f32::min);
            let fits = |l: f32| l > 0.0 && l / LENGTH_SPREAD <= shortest;
            if let Some(l) = drawn().find(|l| !fits(*l)) {
                return Err(LayoutError::OptionOutOfRange {
                    option: "edge_lengths",
                    value: f64::from(l),
                    range: "finite, above 0, at most 1,000 times the shortest",
                });
            }
        }
        check_len(
            "caption",
            "node",
            nodes,
            self.caption.as_ref().map(Vec::len),
        )?;
        check_finite(
            "caption",
            self.caption.as_deref().unwrap_or_default().as_flattened(),
        )
    }
}

/// Refuses the first of `values` that is negative or not finite, as `option`'s.
fn check_finite(option: &'static str, values: &[f32]) -> Result<()> {
    for &x in values {
        if !x.is_finite() || x < 0.0 {
            return Err(LayoutError::OptionOutOfRange {
                option,
                value: f64::from(x),
                range: "finite, at least 0",
            });
        }
    }
    Ok(())
}

fn check_len(
    what: &'static str,
    per: &'static str,
    expected: usize,
    got: Option<usize>,
) -> Result<()> {
    match got {
        Some(got) if got != expected => Err(LayoutError::LengthMismatch {
            what,
            per,
            expected,
            got,
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_past_the_last_node_is_refused() {
        let graph = GraphInput::new(3, vec![[0, 1], [1, 3]]);
        assert_eq!(
            graph.check(),
            Err(LayoutError::EdgeOutOfRange {
                edge: 1,
                node: 3,
                node_count: 3
            })
        );
    }

    #[test]
    fn weights_of_the_wrong_length_or_sign_are_refused() {
        let weighted = |weight: Vec<f32>| GraphInput {
            edge_weights: Some(weight),
            ..GraphInput::new(3, vec![[0, 1], [1, 2]])
        };
        assert!(matches!(
            weighted(vec![1.0]).check(),
            Err(LayoutError::LengthMismatch {
                what: "edge_weights",
                ..
            })
        ));
        assert!(matches!(
            weighted(vec![1.0, -2.0]).check(),
            Err(LayoutError::OptionOutOfRange {
                option: "edge_weights",
                ..
            })
        ));
        assert_eq!(weighted(vec![0.0, 2.5]).check(), Ok(()));
    }

    #[test]
    fn lengths_of_the_wrong_number_sign_or_spread_are_refused() {
        let long = |lengths: Vec<f32>| {
            GraphInput {
                edge_lengths: Some(lengths),
                ..GraphInput::new(3, vec![[0, 1], [1, 2]])
            }
            .check()
        };
        assert!(matches!(
            long(vec![1.0]),
            Err(LayoutError::LengthMismatch {
                what: "edge_lengths",
                ..
            })
        ));
        for (lengths, refused) in [
            ([1.0, 0.0], 0.0),
            ([-2.0, 1.0], -2.0),
            ([1.0, f32::INFINITY], f64::INFINITY),
            ([0.5, 501.0], 501.0),
        ] {
            assert!(
                matches!(
                    long(lengths.to_vec()),
                    Err(LayoutError::OptionOutOfRange { option: "edge_lengths", value, .. }) if value == refused
                ),
                "{lengths:?}"
            );
        }
        assert!(matches!(
            long(vec![f32::NAN, 1.0]),
            Err(LayoutError::OptionOutOfRange { value, .. }) if value.is_nan()
        ));
        assert_eq!(long(vec![0.5, 500.0]), Ok(()));
        // Any unit will do: only the ratios count
        assert_eq!(long(vec![3e30, 2e33]), Ok(()));
    }

    #[test]
    fn a_loops_length_is_ignored() {
        for length in [0.0, 5_000.0, f32::NAN] {
            let graph = GraphInput {
                edge_lengths: Some(vec![1.0, 2.0, length]),
                ..GraphInput::new(3, vec![[0, 1], [1, 2], [2, 2]])
            };
            assert_eq!(graph.check(), Ok(()), "{length}");
        }
    }

    #[test]
    fn an_array_of_the_wrong_length_is_refused() {
        let graph = GraphInput {
            size: Some(vec![7.0; 2]),
            ..GraphInput::new(3, vec![])
        };
        assert_eq!(
            graph.check(),
            Err(LayoutError::LengthMismatch {
                what: "size",
                per: "node",
                expected: 3,
                got: 2
            })
        );
    }

    #[test]
    fn sizes_and_captions_that_are_negative_or_not_finite_are_refused() {
        for bad in [f32::NAN, f32::INFINITY, -1.0] {
            let sized = GraphInput {
                size: Some(vec![bad, 1.0, 1.0]),
                ..GraphInput::new(3, vec![[0, 1]])
            };
            let captioned = GraphInput {
                caption: Some(vec![[0.0, 0.0], [4.0, bad], [0.0, 0.0]]),
                ..GraphInput::new(3, vec![[0, 1]])
            };
            for (graph, refused) in [(sized, "size"), (captioned, "caption")] {
                assert!(
                    matches!(
                        graph.check(),
                        Err(LayoutError::OptionOutOfRange { option, value, .. })
                            if option == refused && (value == f64::from(bad) || value.is_nan() && bad.is_nan())
                    ),
                    "{refused} {bad}"
                );
            }
        }
        let fine = GraphInput {
            size: Some(vec![0.0, 7.0, 30.0]),
            caption: Some(vec![[0.0, 0.0]; 3]),
            ..GraphInput::new(3, vec![[0, 1]])
        };
        assert_eq!(fine.check(), Ok(()));
    }

    #[test]
    fn loops_and_parallel_edges_are_valid_input() {
        assert_eq!(
            GraphInput::new(2, vec![[0, 0], [0, 1], [1, 0]]).check(),
            Ok(())
        );
    }
}
