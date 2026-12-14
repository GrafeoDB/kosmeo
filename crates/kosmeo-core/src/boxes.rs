//! Node boxes: each node's circle and the caption to its right, the shapes that must not overlap (requirement 1).

use crate::geometry::Point;
use crate::input::GraphInput;
use crate::options::Tuning;

/// The radius of a node without a size, in layout units (the lab's `R`).
pub const DEFAULT_RADIUS: f64 = 7.0;
/// How far right of the node's centre its caption starts, in layout units (the lab's `CAP_GAP`).
pub const CAPTION_GAP: f64 = 9.0;

/// Every node's circle radius and caption size, in layout units, and the gaps the measures and the projection keep.
#[derive(Debug, Clone, PartialEq)]
pub struct Boxes {
    /// Per node, its radius.
    pub radius: Vec<f64>,
    /// Per node, its caption's `[width, height]`; `[0, 0]` for none.
    pub caption: Vec<[f64; 2]>,
    /// How far right of the node's centre its caption starts ([`Tuning::caption_gap`]).
    pub caption_gap: f64,
    /// How far an edge passes clear of a node's circle ([`Tuning::edge_clearance`]).
    pub clearance: f64,
    /// How close two edges may come ([`Tuning::edge_edge_gap`]).
    pub edge_gap: f64,
    /// Whether the graph has no edges: nothing can cross, so the push as drawn keeps the captions apart too.
    pub edgeless: bool,
}

impl Boxes {
    /// The boxes of a checked input: its sizes and captions, or the defaults, with `tuning`'s radius and gaps.
    pub fn new(input: &GraphInput, tuning: &Tuning) -> Self {
        let n = input.node_count as usize;
        Self {
            caption_gap: tuning.caption_gap,
            clearance: tuning.edge_clearance,
            edge_gap: tuning.edge_edge_gap,
            edgeless: input.edges.is_empty(),
            radius: input.size.as_ref().map_or_else(
                || vec![tuning.default_radius; n],
                |size| size.iter().map(|&r| f64::from(r)).collect(),
            ),
            caption: input.caption.as_ref().map_or_else(
                || vec![[0.0; 2]; n],
                |caption| {
                    caption
                        .iter()
                        .map(|&[w, h]| [f64::from(w), f64::from(h)])
                        .collect()
                },
            ),
        }
    }

    /// These boxes in other units: every radius and caption times `factor` (the gaps kept).
    #[must_use]
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
            caption_gap: self.caption_gap,
            clearance: self.clearance,
            edge_gap: self.edge_gap,
            edgeless: self.edgeless,
            radius: self.radius.iter().map(|r| r * factor).collect(),
            caption: self
                .caption
                .iter()
                .map(|&[w, h]| [w * factor, h * factor])
                .collect(),
        }
    }

    /// Node `v`'s box at `at`: `[left, right, top, bottom]`. It spans the circle and, with a caption, reaches to the
    /// caption's end; its height is the larger of the circle and the caption.
    pub fn extent(&self, v: usize, at: Point) -> [f64; 4] {
        let radius = self.radius[v];
        let [width, height] = self.caption[v];
        let right = if width > 0.0 {
            at[0] + self.caption_gap + width
        } else {
            at[0] + radius
        };
        let half = radius.max(height / 2.0);
        [at[0] - radius, right, at[1] - half, at[1] + half]
    }

    /// How far node `v`'s box reaches from its centre: its radius, or with a caption the box's farthest corner.
    pub fn reach(&self, v: usize) -> f64 {
        let radius = self.radius[v];
        let [width, height] = self.caption[v];
        if width <= 0.0 && height <= 0.0 {
            return radius;
        }
        let right = if width > 0.0 {
            self.caption_gap + width
        } else {
            radius
        };
        crate::math::hypot(right.max(radius), radius.max(height / 2.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_without_size_or_caption_is_a_default_circle() {
        let boxes = Boxes::new(&GraphInput::new(2, vec![]), &Tuning::DEFAULT);
        assert_eq!(boxes.radius, vec![DEFAULT_RADIUS; 2]);
        assert_eq!(boxes.extent(0, [0.0, 0.0]), [-7.0, 7.0, -7.0, 7.0]);
    }

    #[test]
    fn a_caption_extends_the_box_to_the_right_and_sets_its_height() {
        let input = GraphInput {
            caption: Some(vec![[40.0, 20.0]]),
            ..GraphInput::new(1, vec![])
        };
        let boxes = Boxes::new(&input, &Tuning::DEFAULT);
        // left at -radius, right at gap + width, half height the larger of radius and half the caption
        assert_eq!(boxes.extent(0, [0.0, 0.0]), [-7.0, 49.0, -10.0, 10.0]);
        // its reach is the far corner, (49, 10); without a caption, the radius
        assert!((boxes.reach(0) - crate::math::hypot(49.0, 10.0)).abs() < 1e-9);
        let plain = Boxes::new(&GraphInput::new(1, vec![]), &Tuning::DEFAULT);
        assert!((plain.reach(0) - DEFAULT_RADIUS).abs() < f64::EPSILON);
    }
}
