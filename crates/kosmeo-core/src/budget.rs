//! A deterministic work budget: a count of candidate checks, spent as the projection and the measures do their work,
//! so a call ends in bounded time without reading a clock (design section 2.4: `result()` returns quickly after any
//! `step(n)`, and a step does bounded work).

/// Candidate checks `result()` may spend on the projection and the measures, by default.
pub const RESULT_BUDGET: u64 = 4_000_000;
/// Candidate checks one room check inside a step may spend: smaller, so a step stays short.
pub const ROOM_BUDGET: u64 = 5_000_000;

/// Work left, in candidate checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    left: u64,
    ran_out: bool,
}

impl Budget {
    /// A budget of `checks` candidate checks.
    pub fn new(checks: u64) -> Self {
        Self {
            left: checks,
            ran_out: false,
        }
    }

    /// A budget that never runs out, for tests and exact measures on small graphs.
    pub fn unlimited() -> Self {
        Self::new(u64::MAX)
    }

    /// Spends `checks`; returns `false`, and from then on stays out, once there was not enough left.
    pub fn spend(&mut self, checks: u64) -> bool {
        if self.ran_out || checks > self.left {
            self.left = 0;
            self.ran_out = true;
            return false;
        }
        self.left -= checks;
        true
    }

    /// Spends `checks` one by one, as far as they go: how many were paid for. Runs out when that isn't all of them.
    pub fn spend_each(&mut self, checks: usize) -> usize {
        let paid = usize::try_from(self.left).map_or(checks, |left| left.min(checks));
        if !self.spend(checks as u64) {
            return paid;
        }
        checks
    }

    /// The checks left; 0 once it ran out.
    pub fn left(&self) -> u64 {
        self.left
    }

    /// Whether the budget ran out, so the work it paid for stopped early.
    pub fn ran_out(&self) -> bool {
        self.ran_out
    }
    /// Moves `share` (0 to 1) of what is left into a budget of its own, so one part of the work can't spend what
    /// another needs.
    pub fn split(&mut self, share: f64) -> Self {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "a share of a count, rounded down; precision past 2^53 checks doesn't matter"
        )]
        let part = ((self.left as f64) * share.clamp(0.0, 1.0)) as u64;
        self.left -= part;
        Self::new(part)
    }

    /// Takes back what `other` left unspent.
    pub fn reclaim(&mut self, other: &Self) {
        self.left = self.left.saturating_add(other.left);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_runs_out_once_and_stays_out() {
        let mut budget = Budget::new(10);
        assert!(budget.spend(6));
        assert!(!budget.ran_out());
        assert!(!budget.spend(5));
        assert!(budget.ran_out());
        assert!(!budget.spend(0));
        assert!(Budget::unlimited().spend(u64::MAX - 1));
    }

    #[test]
    fn checks_spent_one_by_one_are_paid_for_while_they_last() {
        let mut budget = Budget::new(10);
        assert_eq!(budget.spend_each(4), 4);
        assert_eq!(budget.spend_each(6), 6);
        assert!(!budget.ran_out());
        assert_eq!(budget.spend_each(0), 0);
        assert!(!budget.ran_out());
        let mut budget = Budget::new(10);
        assert_eq!(budget.spend_each(11), 10);
        assert!(budget.ran_out());
        assert_eq!(budget.spend_each(1), 0);
    }

    #[test]
    fn a_split_keeps_its_share_apart_and_returns_what_is_left() {
        let mut whole = Budget::new(100);
        let mut part = whole.split(0.4);
        assert!(!whole.spend(61));
        assert!(part.spend(40));
        assert!(!part.spend(1));
        let mut again = Budget::new(100);
        let rest = again.split(0.5);
        again.reclaim(&rest);
        assert!(again.spend(100));
    }
}
