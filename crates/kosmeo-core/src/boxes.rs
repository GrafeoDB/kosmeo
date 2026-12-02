//! Node boxes: each node's circle and the caption to its right, the shapes that must not overlap (requirement 1).

use crate::geometry::Point;
use crate::input::GraphInput;

/// The radius of a node without a size, in layout units (the lab's `R`).
pub const DEFAULT_RADIUS: f64 = 7.0;
/// How far right of the node's centre its caption starts, in layout units (the lab's `CAP_GAP`).
pub const CAPTION_GAP: f64 = 9.0;

/// Every node's circle radius and caption size, in layout units.
#[derive(Debug, Clone, PartialEq)]
pub struct Boxes {
    /// Per node, its radius.
    pub radius: Vec<f64>,
    /// Per node, its caption's `[width, height]`; `[0, 0]` for none.
    pub caption: Vec<[f64; 2]>,
}

impl Boxes {
    /// The boxes of a checked input: its sizes and captions, or the defaults.
    pub fn new(input: &GraphInput) -> Self {
        let n = input.node_count as usize;
        Self {
            radius: input.size.as_ref().map_or_else(
                || vec![DEFAULT_RADIUS; n],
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

    /// These boxes in other units: every radius and caption times `factor`.
    #[must_use]
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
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
            at[0] + CAPTION_GAP + width
        } else {
            at[0] + radius
        };
        let half = radius.max(height / 2.0);
        [at[0] - radius, right, at[1] - half, at[1] + half]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_without_size_or_caption_is_a_default_circle() {
        let boxes = Boxes::new(&GraphInput::new(2, vec![]));
        assert_eq!(boxes.radius, vec![DEFAULT_RADIUS; 2]);
        assert_eq!(boxes.extent(0, [0.0, 0.0]), [-7.0, 7.0, -7.0, 7.0]);
    }

    #[test]
    fn a_caption_extends_the_box_to_the_right_and_sets_its_height() {
        let input = GraphInput {
            caption: Some(vec![[40.0, 20.0]]),
            ..GraphInput::new(1, vec![])
        };
        let boxes = Boxes::new(&input);
        // left at -radius, right at gap + width, half height the larger of radius and half the caption
        assert_eq!(boxes.extent(0, [0.0, 0.0]), [-7.0, 49.0, -10.0, 10.0]);
    }
}
