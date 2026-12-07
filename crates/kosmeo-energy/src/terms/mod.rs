//! The terms of the energy, as raw values for one node (design section 4.1). [`crate::scene::Scene::local`] weights them
//! and divides each by its natural count (section 4.2), so a weight means the same on 15 nodes as on 1,000.

pub mod angle;
#[cfg(test)]
pub mod brute;
pub mod centre;
pub mod clearance;
pub mod crossing;
pub mod focus;
pub mod group;
pub mod sample;
pub mod shape;
pub mod sibling;
pub mod stability;
pub mod stress;
pub mod sums;

/// The clearances, in edge lengths: node boxes, a node to an edge, two edges, an edge to a caption.
pub const DELTA_NODE: f64 = kosmeo_core::options::Tuning::DEFAULT.delta_node;
/// See [`DELTA_NODE`].
pub const DELTA_NODE_EDGE: f64 = kosmeo_core::options::Tuning::DEFAULT.delta_node_edge;
/// See [`DELTA_NODE`].
pub const DELTA_EDGE_EDGE: f64 = kosmeo_core::options::Tuning::DEFAULT.delta_edge_edge;
/// See [`DELTA_NODE`].
pub const DELTA_LABEL: f64 = kosmeo_core::options::Tuning::DEFAULT.delta_label;
