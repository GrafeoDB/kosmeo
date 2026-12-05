//! `restarts`: the same layout run from seeds `seed` up, one after the other, the run of lowest energy kept.

use kosmeo_core::{BudgetUse, Engine, GraphInput, LayoutOptions, LayoutResult, Progress, Step};

use crate::presets::Settings;

/// Runs `options.restarts` layouts one after the other and keeps the one of lowest [`Engine::energy`] (the first of
/// equals). Frames show the run in progress; `result()` the kept run, with `chosen.restarts`.
pub(crate) struct Restarts {
    input: GraphInput,
    options: LayoutOptions,
    settings: Settings,
    /// The run in progress, counted from 0.
    run: u32,
    current: Box<dyn Engine>,
    /// The energy, index and result of the best finished run.
    best: Option<(f64, u32, LayoutResult)>,
    /// The iterations of the finished runs.
    before: u32,
    /// The work of the finished runs, for `chosen.budget`.
    spent: Option<BudgetUse>,
    /// A stop: the share of every run's planned work done when it came, for `chosen.stopped`.
    stopped: Option<f32>,
}

/// Two runs' work together; either alone when the other has none.
fn and(a: Option<BudgetUse>, b: Option<BudgetUse>) -> Option<BudgetUse> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.and(b)),
        (a, b) => a.or(b),
    }
}

impl Restarts {
    pub(crate) fn new(
        input: &GraphInput,
        options: &LayoutOptions,
        settings: Settings,
    ) -> kosmeo_core::Result<Self> {
        let current = crate::create_with(input, options, settings.clone())?;
        let mut restarts = Self {
            input: input.clone(),
            options: options.clone(),
            settings,
            run: 0,
            current,
            best: None,
            before: 0,
            spent: None,
            stopped: None,
        };
        // A run placed at create (a trivial graph) is done before its first step
        restarts.settle();
        Ok(restarts)
    }

    fn done(&self) -> bool {
        self.run >= self.options.restarts
    }

    /// Keeps a finished run if it beats the best and starts the next, until every run is in.
    fn settle(&mut self) {
        while !self.done() && self.current.progress().fraction >= 1.0 {
            let energy = self.current.energy().unwrap_or(f64::INFINITY);
            if self.best.as_ref().is_none_or(|best| energy < best.0) {
                self.best = Some((energy, self.run, self.current.result()));
            }
            self.before = self
                .before
                .saturating_add(self.current.progress().iterations);
            self.spent = and(self.spent, self.current.budget());
            self.run += 1;
            if !self.done() {
                // Run i takes seed + i
                self.options.seed = self.options.seed.wrapping_add(1);
                // A restart differs from the first run only in its seed, so it starts as the first did (no Debug pulled in)
                let Ok(next) =
                    crate::create_with(&self.input, &self.options, self.settings.clone())
                else {
                    unreachable!("a restart differs from the first run only in its seed")
                };
                self.current = next;
            }
        }
    }
}

impl Engine for Restarts {
    fn step(&mut self, n: u32) -> Step {
        let mut step = if self.done() {
            Step {
                energy: 0.0,
                done: true,
                fraction: 1.0,
            }
        } else {
            self.current.step(n)
        };
        self.settle();
        step.done = self.done();
        step.fraction = self.progress().fraction;
        // Settling may have moved on to the next run or kept an earlier one: the energy of what positions() shows
        if let Some(energy) = self.energy() {
            #[allow(
                clippy::cast_possible_truncation,
                reason = "Step carries the energy as f32"
            )]
            {
                step.energy = energy as f32;
            }
        }
        step
    }

    fn positions(&self) -> &[f32] {
        match &self.best {
            Some(best) if self.done() => &best.2.positions,
            _ => self.current.positions(),
        }
    }

    fn result(&self) -> LayoutResult {
        let Some((_, kept, result)) = self.best.as_ref().filter(|_| self.done()) else {
            return self.current.result();
        };
        let mut result = result.clone();
        // A stop in the first run leaves one run: a plain run, no restarts to report
        result.chosen.restarts =
            (self.options.restarts > 1).then_some([self.options.restarts, *kept]);
        result.chosen.budget = self.budget();
        // The kept run may have ended before the stop came
        result.chosen.stopped = self.stopped;
        result
    }

    fn progress(&self) -> Progress {
        let inner = self.current.progress();
        let runs = self.options.restarts;
        #[allow(clippy::cast_precision_loss, reason = "at most 100 runs")]
        let fraction = if self.done() {
            1.0
        } else {
            ((self.run as f32 + inner.fraction) / runs as f32).min(0.999_999)
        };
        Progress {
            fraction,
            iterations: if self.done() {
                self.before
            } else {
                self.before.saturating_add(inner.iterations)
            },
            expected_iterations: inner.expected_iterations.map(|e| e.saturating_mul(runs)),
            level: 0,
            levels: 1,
        }
    }

    fn budget(&self) -> Option<BudgetUse> {
        // Once every run is in, `current` is the last run, already counted
        if self.done() {
            self.spent
        } else {
            and(self.spent, self.current.budget())
        }
    }

    fn finish(&mut self) {
        if !self.done() {
            self.stopped = Some(self.progress().fraction);
            self.current.finish();
            // The stopped run is the last
            self.options.restarts = self.run + 1;
            self.settle();
        }
    }

    fn energy(&self) -> Option<f64> {
        // Where the run stands: the run under way until every run is in, then the kept one
        match &self.best {
            Some(best) if self.done() => Some(best.0),
            _ => self.current.energy(),
        }
    }
}
