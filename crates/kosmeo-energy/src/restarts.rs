//! `restarts`: the same layout run from seeds `seed` up, one after the other, the run of lowest energy kept.

use kosmeo_core::{BudgetUse, Engine, GraphInput, LayoutOptions, LayoutResult, Progress, Step};
#[cfg(not(target_arch = "wasm32"))]
use kosmeo_fixed::side_by_side;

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
    /// The energy, index and result of the best finished run, and the energy its last step reported.
    best: Option<(f64, u32, LayoutResult, f32)>,
    /// The energy the run under way last reported from a step, 0 before its first: a run's own, relative to the start of
    /// its current phase (a sized run's main phase starts again at 0).
    shown: f32,
    /// The iterations of the finished runs.
    before: u32,
    /// The work of the finished runs, for `chosen.budget`.
    spent: Option<BudgetUse>,
    /// A stop: the share of every run's planned work done when it came, for `chosen.stopped`.
    stopped: Option<f32>,
}

/// What is kept of a run that ended.
struct Ended {
    energy: f64,
    result: LayoutResult,
    shown: f32,
    iterations: u32,
    budget: Option<BudgetUse>,
}

impl Ended {
    #[cfg(not(target_arch = "wasm32"))]
    /// `run` stepped to its end, its last step's energy `shown` so far.
    fn run(run: &mut dyn Engine, mut shown: f32) -> Self {
        while run.progress().fraction < 1.0 {
            shown = run.step(1_000).energy;
        }
        Self::of(run, shown)
    }

    fn of(run: &dyn Engine, shown: f32) -> Self {
        Self {
            energy: run.energy().unwrap_or(f64::INFINITY),
            result: run.result(),
            shown,
            iterations: run.progress().iterations,
            budget: run.budget(),
        }
    }
}

/// A run to bring to its end: the one under way with the energy it shows, or one that many seeds on.
#[cfg(not(target_arch = "wasm32"))]
enum Part<'a> {
    UnderWay(&'a mut dyn Engine, f32),
    Later(u32),
}

/// A run after the first.
fn restart(input: &GraphInput, options: &LayoutOptions, settings: &Settings) -> Box<dyn Engine> {
    // It differs from the first run only in its seed, so it starts as the first did (no Debug pulled in)
    let Ok(run) = crate::create_with(input, options, settings.clone()) else {
        unreachable!("a restart differs from the first run only in its seed")
    };
    run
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
            shown: 0.0,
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

    /// Counts the run that ended, and keeps it if it beats the best.
    fn keep(&mut self, ended: Ended) {
        let energy = ended.energy;
        if self.best.as_ref().is_none_or(|best| energy < best.0) {
            self.best = Some((energy, self.run, ended.result, ended.shown));
        }
        self.before = self.before.saturating_add(ended.iterations);
        self.spent = and(self.spent, ended.budget);
        self.run += 1;
    }

    /// Keeps a finished run if it beats the best and starts the next, until every run is in.
    fn settle(&mut self) {
        while !self.done() && self.current.progress().fraction >= 1.0 {
            self.keep(Ended::of(&*self.current, self.shown));
            if !self.done() {
                // Run i takes seed + i
                self.options.seed = self.options.seed.wrapping_add(1);
                self.current = restart(&self.input, &self.options, &self.settings);
                self.shown = 0.0;
            }
        }
    }
}

impl Engine for Restarts {
    fn step(&mut self, n: u32) -> Step {
        if !self.done() {
            self.shown = self.current.step(n).energy;
            self.settle();
        }
        // The step energy of what positions() shows: the run under way (0 when settling just started the next), else the
        // kept run's last
        Step {
            energy: match &self.best {
                Some(best) if self.done() => best.3,
                _ => self.shown,
            },
            done: self.done(),
            fraction: self.progress().fraction,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn to_end(&mut self) {
        if self.done() {
            return;
        }
        let mut parts = vec![Part::UnderWay(&mut *self.current, self.shown)];
        parts.extend((1..self.options.restarts - self.run).map(Part::Later));
        let (input, options, settings) = (&self.input, &self.options, &self.settings);
        let ended = side_by_side(parts, |part| match part {
            Part::UnderWay(run, shown) => Ended::run(run, shown),
            Part::Later(i) => {
                let seed = options.seed.wrapping_add(u64::from(i));
                let options = LayoutOptions {
                    seed,
                    ..options.clone()
                };
                Ended::run(&mut *restart(input, &options, settings), 0.0)
            }
        });
        for run in ended {
            self.keep(run);
        }
    }

    fn positions(&self) -> &[f32] {
        match &self.best {
            Some(best) if self.done() => &best.2.positions,
            _ => self.current.positions(),
        }
    }

    fn result(&self) -> LayoutResult {
        let Some((_, kept, result, _)) = self.best.as_ref().filter(|_| self.done()) else {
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
