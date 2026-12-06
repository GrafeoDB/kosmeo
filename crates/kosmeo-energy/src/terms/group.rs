//! `group`, for `grouped`: like `sibling`, keyed on group. Each node is pulled into its group's region (a disc about
//! the group's centre, `region * sqrt(size)` node spacings in radius) and pushed out of the box around every other
//! group's region grown by the gap, which encourages the groups' bounding boxes apart too (a node near a box's edge
//! can still leave two boxes overlapping). The centres are fixed between scale steps (refitted with the unit), so
//! every move is scored against the same regions: when a centre followed each move, a member of a small group dragged
//! its region along for free and pushed its way into the others. O(G) per node for G groups.

use kosmeo_core::geometry::{Point, phi};
use kosmeo_core::{Shape, math};

use crate::grouped::{GroupSettings, Groups};
use crate::scene::Scene;

/// The groups and their centres.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupTerm {
    /// Each node's group.
    pub groups: Groups,
    /// Per group, the mean of its nodes' positions.
    pub centre: Vec<Point>,
    /// The node spacing of the drawing, the square root of its area per node: the regions' unit.
    pub spacing: f64,
    /// The term's weight, per node.
    pub weight: f64,
    /// A region's radius over the square root of its group's size, in node spacings.
    pub region: f64,
    /// The gap kept between regions, in node spacings.
    pub gap: f64,
}

impl GroupTerm {
    /// The term for these groups at positions `p`.
    pub fn new(groups: Groups, settings: &GroupSettings, p: &[Point], shape: Shape) -> Self {
        let mut term = Self {
            centre: vec![[0.0; 2]; groups.count()],
            spacing: 1.0,
            groups,
            weight: settings.weight,
            region: settings.region,
            gap: settings.gap,
        };
        term.fit(p, shape);
        term
    }

    /// Recomputes every centre and the spacing from `p`, its area measured by `shape`.
    pub fn fit(&mut self, p: &[Point], shape: Shape) {
        // The drawing's own area, not the scale step's target, which a capped step may not have reached
        self.spacing = (shape.area(p) / p.len().max(1) as f64).sqrt().max(1e-9);
        self.centre.iter_mut().for_each(|c| *c = [0.0; 2]);
        for (v, &g) in self.groups.of.iter().enumerate() {
            let size = f64::from(self.groups.size[g as usize]);
            self.centre[g as usize][0] += p[v][0] / size;
            self.centre[g as usize][1] += p[v][1] / size;
        }
    }
}

/// Node `v`'s squared relative excess past its own region's radius, `(apart / reach - 1)^2` when outside it, plus the
/// clearance penalty against every other group's region grown by the gap.
pub fn group(scene: &Scene, term: &GroupTerm, v: usize) -> f64 {
    let at = scene.p[v];
    let own = term.groups.of[v] as usize;
    let spacing = term.spacing;
    let mut sum = 0.0;
    for (g, c) in term.centre.iter().enumerate() {
        let reach = term.region * f64::from(term.groups.size[g]).sqrt() * spacing;
        sum += if g == own {
            math::powi(
                (math::hypot(at[0] - c[0], at[1] - c[1]) / reach - 1.0).max(0.0),
                2,
            )
        } else {
            // Out of the other region's box, so boxes keep apart where discs would not
            phi(
                (at[0] - c[0]).abs().max((at[1] - c[1]).abs()),
                reach + term.gap * spacing,
            )
        };
    }
    sum
}
