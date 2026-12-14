//! What a run has spent and plans to spend: the budget over its candidates and levels, the iterations each level gets,
//! and the progress that comes from them. Whole numbers but for the fraction shown, and nothing here reads a position.

/// Force evaluations per node and edge expected of an iteration on a level that hasn't run yet: on the high side
/// (gnm 9,001's finest level measured 21.7, middle levels 1 to 5), so the plan keeps enough for the finer levels.
pub const UNSEEN: u64 = 24;

/// Steps of the factor [`fit`] scales the caps by.
const FIT_STEPS: u64 = 1 << 16;

/// Iterations per level that fit `units`, levels in `full`'s order (the coarsest first), each costing its `cost` per
/// iteration: `full` itself when it fits; else every level's full count scaled by one factor (at least one
/// iteration), the largest that fits; and when even one each doesn't fit, one for each level in order while they
/// last. Whole numbers only, so every platform plans the same.
pub fn fit(full: &[u32], cost: &[u64], units: u64) -> Vec<u32> {
    let total = |k: u64| -> u64 {
        full.iter().zip(cost).fold(0_u64, |sum, (&f, &c)| {
            sum.saturating_add(scaled(f, k).saturating_mul(c))
        })
    };
    let scaled_by = |k: u64| -> Vec<u32> {
        full.iter()
            .map(|&f| u32::try_from(scaled(f, k)).unwrap_or(u32::MAX))
            .collect()
    };
    if total(FIT_STEPS) <= units {
        return full.to_vec();
    }
    if total(0) <= units {
        // The largest k with total(k) within units: total(0) fits, total(FIT_STEPS) doesn't
        let (mut low, mut high) = (0, FIT_STEPS);
        while high - low > 1 {
            let mid = u64::midpoint(low, high);
            if total(mid) <= units {
                low = mid;
            } else {
                high = mid;
            }
        }
        return scaled_by(low);
    }
    let mut left = units;
    full.iter()
        .zip(cost)
        .map(|(&f, &c)| {
            let one = f > 0 && c <= left;
            if one {
                left -= c;
            }
            u32::from(one)
        })
        .collect()
}

/// `full` iterations scaled by `k` of [`FIT_STEPS`], rounded down, at least one (none when `full` is none).
fn scaled(full: u32, k: u64) -> u64 {
    if full == 0 {
        0
    } else {
        (u64::from(full) * k / FIT_STEPS).max(1)
    }
}

/// A level's cap, and the units one of its iterations is expected to cost before it has run any.
#[derive(Debug, Clone, Copy)]
pub struct Rate {
    cap: u32,
    cost: u64,
}

impl Rate {
    /// Of a level of `nodes` and `edges` that stops at `cap`: one of 0 runs one iteration, as it always has.
    pub fn new(cap: u32, nodes: usize, edges: usize) -> Self {
        Self {
            cap: cap.max(1),
            cost: ((nodes + edges) as u64).saturating_mul(UNSEEN).max(1),
        }
    }
}

/// Where a run is in its levels and its budget.
#[derive(Debug, Clone)]
pub struct Course {
    /// The budget in units, for every candidate together.
    budget: u64,
    candidates: u32,
    /// Candidates still to run after this one.
    pub left: u32,
    /// Per level, the finest first.
    rates: Vec<Rate>,
    /// The level being laid out: 0 is the input graph, the last one the coarsest.
    pub level: usize,
    /// The iterations of the current level.
    pub iterations: u32,
    /// Those of every level and candidate so far.
    pub total_iterations: u32,
    /// The node updates so far.
    pub ran: u64,
    /// Units spent so far, by every candidate, and by this one.
    pub spent: u64,
    spent_here: u64,
    /// This candidate's share of the budget: what was left when it began, over the candidates still to run.
    share: u64,
    /// What the current level may spend, planned at its start.
    pub allowance: u64,
    /// What it has spent.
    pub spent_level: u64,
    /// The units of the last iteration of the current level (0 before its first).
    last: u64,
    /// Per level (0 the finest), its iterations as planned: run on the finished levels, estimated on the current one
    /// and the finer ones. For `expected_iterations`.
    pub limits: Vec<u32>,
    /// The iterations of the candidates before this one.
    pub before: u32,
    /// This candidate's progress denominator: its units as currently estimated, never falling.
    pub estimate: u64,
    /// The finished candidates' denominators, summed.
    pub estimated: u64,
    /// The fraction shown so far, never falling.
    pub shown: f32,
}

impl Course {
    /// A run of `candidates` that may spend `budget` units in all, before its first candidate starts.
    pub fn new(candidates: u32, budget: u64) -> Self {
        let candidates = candidates.max(1);
        Self {
            budget,
            candidates,
            left: candidates - 1,
            rates: Vec::new(),
            level: 0,
            iterations: 0,
            total_iterations: 0,
            ran: 0,
            spent: 0,
            spent_here: 0,
            share: 0,
            allowance: 0,
            spent_level: 0,
            last: 0,
            limits: Vec::new(),
            before: 0,
            estimate: 0,
            estimated: 0,
            shown: 0.0,
        }
    }

    /// Starts a candidate on the coarsest of the levels `rates` lists, finest first. It gets an equal share of what is
    /// left when it starts.
    pub fn start(&mut self, rates: Vec<Rate>) {
        self.level = rates.len() - 1;
        self.iterations = 0;
        self.share = self.budget.saturating_sub(self.spent) / u64::from(self.left + 1);
        self.spent_here = 0;
        self.estimated = self.estimated.saturating_add(self.estimate);
        self.estimate = 0;
        self.before = self.total_iterations;
        self.limits = vec![0; rates.len()];
        self.rates = rates;
        self.replan();
    }

    /// The current level's cap: the iterations it gets when the budget doesn't bind.
    pub fn cap(&self) -> u32 {
        self.rates[self.level].cap
    }

    /// Units one iteration of level `l` is expected to cost: the current level's last iteration once it has run one,
    /// else [`UNSEEN`] per node and edge.
    fn cost(&self, l: usize) -> u64 {
        if l == self.level && self.last > 0 {
            return self.last;
        }
        self.rates[l].cost
    }

    /// Back to `then`, a moment of this run; the fraction shown never falls.
    pub fn rewind(&mut self, then: &Self) {
        let shown = self.shown;
        self.clone_from(then);
        self.shown = shown;
    }

    /// Plans the current level with what is left of this candidate's share, coarse levels first: the finer levels
    /// keep their part of [`fit`]'s plan at their expected cost, and the current level may spend the rest.
    pub fn replan(&mut self) {
        self.last = 0;
        self.spent_level = 0;
        let left = self.share.saturating_sub(self.spent_here);
        let order: Vec<usize> = (0..=self.level).rev().collect();
        let full: Vec<u32> = order.iter().map(|&l| self.rates[l].cap).collect();
        let cost: Vec<u64> = order.iter().map(|&l| self.cost(l)).collect();
        let fitted = fit(&full, &cost, left);
        let finer: u64 = fitted
            .iter()
            .zip(&cost)
            .skip(1)
            .map(|(&i, &c)| u64::from(i).saturating_mul(c))
            .sum();
        self.allowance = left.saturating_sub(finer);
        for (&l, &iterations) in order.iter().zip(&fitted) {
            self.limits[l] = iterations;
        }
        self.limits[self.level] = self.expected_here();
    }

    /// The iterations the current level is expected to run: what its allowance pays for at its expected cost, up to
    /// its cap.
    fn expected_here(&self) -> u32 {
        let paid = self.allowance.saturating_sub(self.spent_level) / self.cost(self.level);
        let more = u32::try_from(paid).unwrap_or(u32::MAX);
        self.iterations.saturating_add(more).min(self.cap())
    }

    /// The progress after a change: this candidate's denominator is its share, or less when its plan is expected to
    /// spend less, and never falls; the fraction never falls either.
    pub fn update(&mut self) {
        let here = self
            .cost(self.level)
            .saturating_mul(u64::from(self.cap().saturating_sub(self.iterations)));
        let ahead = self.allowance.saturating_sub(self.spent_level).min(here)
            + (0..self.level)
                .map(|l| u64::from(self.limits[l]).saturating_mul(self.cost(l)))
                .sum::<u64>();
        self.limits[self.level] = self.expected_here();
        let estimate = self.share.min(self.spent_here.saturating_add(ahead));
        self.estimate = self.estimate.max(estimate).max(self.spent_here);
        #[allow(clippy::cast_precision_loss, reason = "a share from 0 to 1")]
        let within = if self.estimate == 0 {
            0.0
        } else {
            self.spent_here as f64 / self.estimate as f64
        };
        let index = self.candidates - 1 - self.left;
        #[allow(clippy::cast_possible_truncation, reason = "a share from 0 to 1")]
        let fraction = ((f64::from(index) + within) / f64::from(self.candidates)) as f32;
        // Below 1 until done: f32 rounding must not report a run done early
        self.shown = self.shown.max(fraction.min(0.999_999));
    }

    /// Counts an iteration of the current level that took `cost` units.
    pub fn tally(&mut self, cost: u64, nodes: usize) {
        self.iterations += 1;
        self.total_iterations = self.total_iterations.saturating_add(1);
        self.ran += nodes as u64;
        self.spent = self.spent.saturating_add(cost);
        self.spent_here = self.spent_here.saturating_add(cost);
        self.spent_level = self.spent_level.saturating_add(cost);
        self.last = cost;
    }
}
