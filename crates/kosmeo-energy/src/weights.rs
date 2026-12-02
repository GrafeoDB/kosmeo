//! The weight of every term: the defaults, then dials, then raw weights (design section 2.3).

use kosmeo_core::Term;
use kosmeo_core::options::dialled;

/// One weight per term, indexed by [`Term`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Weights([f64; Term::ALL.len()]);

/// The default weight of a term: the crossings-x4 weights chosen 2026-11-30, normalised per natural count and
/// converted by the sample's counts (design section 4.2; the lab's `WEIGHTS`).
fn default_weight(term: Term) -> f64 {
    match term {
        Term::Cross => 10720.0,
        Term::CrossAngle => 1340.0,
        Term::Stress => 561.0,
        Term::Node | Term::NodeEdge => 1020.0,
        Term::EdgeEdge => 804.0,
        Term::Label => 680.0,
        Term::Angle => 272.0,
        Term::Fan => 68.0,
        Term::Length => 33.5,
        Term::Sibling => 149.02,
        Term::Stability => 6.8,
        Term::Centre => 7.9624,
        Term::Shape => 480.0,
        Term::Depth => 0.5,
        Term::Anchor | Term::Repel => 0.0,
    }
}

impl Default for Weights {
    fn default() -> Self {
        Self(std::array::from_fn(|i| default_weight(Term::ALL[i])))
    }
}

impl Weights {
    /// The defaults, then each dial (0 switches a term off, 0.5 keeps it, 1 is ten times it), then raw weights.
    pub fn resolve(dials: &[(Term, f32)], raw: &[(Term, f32)]) -> Self {
        Self::default().dials(dials).raw(raw)
    }

    /// These weights with each dial applied: the term's weight so far on the dial's log scale, so a dial on top of a
    /// preset turns the preset's weight (design section 2.3).
    #[must_use]
    pub fn dials(mut self, dials: &[(Term, f32)]) -> Self {
        let base = self;
        for &(term, dial) in dials {
            self.0[term as usize] = dialled(base.get(term), f64::from(dial));
        }
        self
    }

    /// These weights with each raw weight set.
    #[must_use]
    pub fn raw(mut self, raw: &[(Term, f32)]) -> Self {
        for &(term, weight) in raw {
            self.0[term as usize] = f64::from(weight);
        }
        self
    }

    /// The weight of `term`.
    pub fn get(&self, term: Term) -> f64 {
        self.0[term as usize]
    }

    /// These weights with `term` set to `weight`.
    #[must_use]
    pub fn with(mut self, term: Term, weight: f64) -> Self {
        self.0[term as usize] = weight;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_normalised_crossings_x4_weights() {
        let w = Weights::default();
        assert_eq!(w.get(Term::Cross), 10720.0);
        assert_eq!(w.get(Term::Shape), 480.0);
        assert_eq!(w.get(Term::Repel), 0.0);
    }

    #[test]
    fn dials_then_raw_weights() {
        let w = Weights::resolve(
            &[(Term::Cross, 1.0), (Term::Length, 0.0)],
            &[(Term::Stress, 7.0)],
        );
        assert!((w.get(Term::Cross) - 107200.0).abs() < 1e-6);
        assert_eq!(w.get(Term::Length), 0.0);
        assert_eq!(w.get(Term::Stress), 7.0);
    }
}
