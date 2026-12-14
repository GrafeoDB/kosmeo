//! Work that falls into parts that don't need each other, run side by side where there are threads (not in a browser).

use std::sync::atomic::{AtomicUsize, Ordering};

/// The most threads a layout takes: more gained nothing on 16 cores (2026-12-14).
const THREADS: usize = 8;

/// The threads no one has taken: every layout of the process shares them, and so do parts within parts.
static SPARE: AtomicUsize = AtomicUsize::new(THREADS - 1);

/// One of the spare threads, given back when dropped.
struct Spare;

impl Spare {
    fn take() -> Option<Self> {
        let one_less = |spare: usize| spare.checked_sub(1);
        SPARE
            .try_update(Ordering::Relaxed, Ordering::Relaxed, one_less)
            .ok()?;
        Some(Self)
    }
}

impl Drop for Spare {
    fn drop(&mut self) {
        SPARE.fetch_add(1, Ordering::Relaxed);
    }
}

/// `work` on each of `items`, the results in their order: the same on one thread as on many.
///
/// # Panics
///
/// When `work` does.
pub fn side_by_side<I: Send, T: Send>(items: Vec<I>, work: impl Fn(I) -> T + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = cores.min(THREADS).min(items.len());
    if threads < 2 {
        return items.into_iter().map(work).collect();
    }
    let queue = std::sync::Mutex::new(items.into_iter().enumerate());
    let take = || {
        queue
            .lock()
            .expect("no item is worked on under the lock")
            .next()
    };
    let turn = || {
        let mut done = Vec::new();
        while let Some((i, item)) = take() {
            done.push((i, work(item)));
        }
        done
    };
    let mut all = std::thread::scope(|scope| {
        // Where no thread can be had, the others and this one do its share
        let others: Vec<_> = (1..threads)
            .map_while(|_| {
                let spare = Spare::take()?;
                let work = move || {
                    let _spare = spare;
                    turn()
                };
                std::thread::Builder::new().spawn_scoped(scope, work).ok()
            })
            .collect();
        let mut all = turn();
        for other in others {
            all.extend(
                other
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            );
        }
        all
    });
    all.sort_unstable_by_key(|&(i, _)| i);
    all.into_iter().map(|(_, result)| result).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_come_in_the_items_order() {
        let late = |i: u64| {
            std::thread::sleep(std::time::Duration::from_millis((20 - i) / 4));
            i * i
        };
        for count in [0, 1, 20] {
            let want: Vec<u64> = (0..count).map(|i| i * i).collect();
            assert_eq!(side_by_side((0..count).collect(), late), want);
        }
    }

    #[test]
    fn parts_within_parts_share_the_threads() {
        use std::sync::atomic::Ordering::SeqCst;
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let sums = side_by_side((0..16_u64).collect(), |i| {
            let parts = side_by_side((0..16_u64).collect(), |j| {
                most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(1));
                now.fetch_sub(1, SeqCst);
                i * j
            });
            parts.iter().sum::<u64>()
        });
        assert_eq!(sums, (0..16).map(|i| i * 120).collect::<Vec<u64>>());
        let most = most.into_inner();
        assert!(most <= THREADS, "{most} at once");
    }

    #[test]
    #[should_panic(expected = "this one")]
    fn a_panic_gets_out() {
        side_by_side(vec![0, 1, 2], |i| assert!(i != 1, "this one"));
    }
}
