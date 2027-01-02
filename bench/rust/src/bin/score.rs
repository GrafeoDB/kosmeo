//! Scores every library's positions with one implementation, kosmeo's own measures, so no library is judged by its
//! own: `score MANIFEST`, where the manifest is a JSON list of `{"graph": path, "positions": path, "dims": 2 | 3}`.
//! Prints a JSON list in the same order, `null` for positions that aren't a drawing of the graph.
//!
//! - `crossings`: edge pairs that cross without sharing an end; in 3D as seen from the default camera.
//! - `stress`: the mean of `((s d - h) / h)^2` over node pairs `h` hops apart and drawn `d` apart, with the scale `s`
//!   that makes it least. Every pair up to [`EVERY_SOURCE`] nodes, above it the pairs of [`SOURCES`] random nodes:
//!   kosmeo's own measure takes pivots, the pairs its `stress` preset works on, which would favour it.
//! - `overlaps`: pairs of nodes of radius [`RADIUS`] that overlap once the drawing is fitted to a square (a cube in 3D)
//!   with room for [`CELL`] a node; `overlaps_edge` with the mean edge at [`EDGE`]; `overlaps_native` as returned.
//! - `spread`: the standard deviation of the edge lengths over their mean.
//! - `angle`: edges at a node less than 25 degrees apart, in 2D. `width`, `height`: the drawing as returned.

use kosmeo_bench::{GraphFile, read_graph, read_positions};
use kosmeo_core::boxes::{Boxes, DEFAULT_RADIUS as RADIUS};
use kosmeo_core::budget::Budget;
use kosmeo_core::options::Tuning;
use kosmeo_core::pairs::Pairs;
use kosmeo_core::rng::Rng;
use kosmeo_core::shape::Shape;
use kosmeo_core::{Graph, GraphInput, math, measure, measure3};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Up to this many nodes, stress is taken over every pair.
const EVERY_SOURCE: usize = 5_000;
/// Above it, over the pairs of this many random nodes.
const SOURCES: usize = 500;
/// The room per node of the fitted drawing.
const CELL: f64 = 60.0;
/// The mean edge of the second overlap count: kosmeo's default edge length.
const EDGE: f64 = 55.0;
/// Scoring runs on this many threads.
const THREADS: usize = 4;

type Point = [f64; 3];

fn distance(a: Point, b: Point) -> f64 {
    math::hypot(math::hypot(a[0] - b[0], a[1] - b[1]), a[2] - b[2])
}

fn plane(p: &[Point], scale: f64) -> Vec<[f64; 2]> {
    p.iter().map(|q| [q[0] * scale, q[1] * scale]).collect()
}

/// The stress at the best uniform scale: with `r = d / h`, the sum of `(s r - 1)^2` is least at `s = sum r / sum r^2`.
fn stress(graph: &Graph, p: &[Point]) -> f64 {
    let n = p.len();
    let mut sources: Vec<usize> = (0..n).collect();
    if n > EVERY_SOURCE {
        let mut rng = Rng::new(1);
        for i in 0..SOURCES {
            sources.swap(i, i + rng.below(n - i));
        }
        sources.truncate(SOURCES);
    }
    let (mut count, mut sum, mut squares) = (0.0, 0.0, 0.0);
    let mut hops = vec![u32::MAX; n];
    for &source in &sources {
        hops.fill(u32::MAX);
        hops[source] = 0;
        let mut queue = VecDeque::from([source]);
        while let Some(v) = queue.pop_front() {
            if v != source {
                let ratio = distance(p[source], p[v]) / f64::from(hops[v]);
                count += 1.0;
                sum += ratio;
                squares += ratio * ratio;
            }
            for &u in graph.neighbours(v) {
                let u = u as usize;
                if hops[u] == u32::MAX {
                    hops[u] = hops[v] + 1;
                    queue.push_back(u);
                }
            }
        }
    }
    // sum (s r - 1)^2 = s^2 squares - 2 s sum + count, at s = sum / squares
    if count == 0.0 || squares == 0.0 {
        1.0
    } else {
        1.0 - sum * sum / squares / count
    }
}

fn score(job: &Value) -> Value {
    let text = |key: &str| job[key].as_str().expect("a path");
    let GraphFile { nodes, edges, .. } = read_graph(text("graph"));
    let dims = if job["dims"] == 3 { 3 } else { 2 };
    let flat = read_positions(text("positions"));
    let n = nodes as usize;
    if flat.len() != n * dims || flat.iter().any(|v| !v.is_finite()) {
        return Value::Null;
    }
    let p: Vec<Point> = flat
        .chunks_exact(dims)
        .map(|q| [q[0], q[1], q.get(2).copied().unwrap_or(0.0)])
        .collect();
    let input = GraphInput::new(nodes, edges.clone());
    let graph = Graph::new(&input);

    let mut size = [0.0_f64; 3];
    for (k, size) in size.iter_mut().enumerate() {
        let low = p.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min);
        let high = p.iter().map(|q| q[k]).fold(f64::NEG_INFINITY, f64::max);
        *size = high - low;
    }
    let longest = size.iter().copied().fold(0.0, f64::max);
    let lengths: Vec<f64> = edges
        .iter()
        .map(|&[a, b]| distance(p[a as usize], p[b as usize]))
        .collect();
    let mean = lengths.iter().sum::<f64>() / lengths.len().max(1) as f64;
    let variance =
        lengths.iter().map(|l| math::powi(l - mean, 2)).sum::<f64>() / lengths.len().max(1) as f64;
    // Every node on one spot has no scale: it stays as it is, and every pair overlaps
    let to = |target: f64, now: f64| if now > 0.0 { target / now } else { 1.0 };
    let fitted = to(CELL * math::powf(n as f64, 1.0 / dims as f64), longest);

    let radius = vec![RADIUS; n];
    let overlaps = |scale: f64| {
        if dims == 2 {
            measure::drawn_overlaps(&plane(&p, scale), &radius, &[]).0 as usize
        } else {
            let scaled: Vec<Point> = p.iter().map(|q| q.map(|v| v * scale)).collect();
            measure3::sphere_overlaps(&scaled, &radius, &mut Budget::unlimited()).len()
        }
    };
    let scaled: Vec<Point> = p.iter().map(|q| q.map(|v| v * fitted)).collect();
    let crossings = if dims == 2 {
        measure::crossings(&plane(&p, fitted), &edges, &mut Budget::unlimited()).expect("no budget")
    } else {
        measure3::view(&scaled, &edges, &radius, &mut Budget::unlimited()).0
    };
    // The whole measure with nothing to spend on its counts: the angles don't draw on the budget
    let angle = (dims == 2).then(|| {
        measure::measure(
            &plane(&p, fitted),
            &graph,
            &Pairs::pivots(&graph, 1),
            &Boxes::new(&input, &Tuning::default()),
            Shape::default(),
            CELL,
            &mut Budget::new(0),
        )
        .angle
    });
    json!({
        "crossings": crossings,
        "stress": stress(&graph, &p),
        "overlaps": overlaps(fitted),
        "overlaps_edge": overlaps(to(EDGE, mean)),
        "overlaps_native": overlaps(1.0),
        "spread": if mean > 0.0 { variance.sqrt() / mean } else { 0.0 },
        "angle": angle,
        "width": size[0],
        "height": size[1],
    })
}

fn main() {
    let path = std::env::args().nth(1).expect("score MANIFEST");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let jobs: Vec<Value> = serde_json::from_str(&text).expect("the manifest is a JSON list");
    let next = AtomicUsize::new(0);
    let mut scores = vec![Value::Null; jobs.len()];
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..THREADS)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    while let Some((i, job)) = {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        jobs.get(i).map(|job| (i, job))
                    } {
                        done.push((i, score(job)));
                    }
                    done
                })
            })
            .collect();
        for worker in workers {
            for (i, value) in worker.join().expect("a scoring thread") {
                scores[i] = value;
            }
        }
    });
    println!("{}", Value::from(scores));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path of four nodes on a line is drawn without stress at any scale; bent back on itself it has some.
    #[test]
    fn stress_takes_the_best_scale() {
        let graph = Graph::new(&GraphInput::new(4, vec![[0, 1], [1, 2], [2, 3]]));
        let line = |x: [f64; 4]| x.map(|x| [x, 0.0, 0.0]);
        assert!(stress(&graph, &line([0.0, 1.0, 2.0, 3.0])).abs() < 1e-12);
        assert!(stress(&graph, &line([0.0, 900.0, 1800.0, 2700.0])).abs() < 1e-12);
        assert!(stress(&graph, &line([0.0, 1.0, 0.0, 1.0])) > 0.1);
    }

    /// A crossed square, as a library would return it: one crossing, at any scale.
    #[test]
    fn a_crossed_square_scores_one_crossing() {
        let dir = std::env::temp_dir().join("kosmeo-bench-score");
        std::fs::create_dir_all(&dir).expect("a temp folder");
        let path = |name: &str| dir.join(name).to_str().expect("utf-8").to_owned();
        kosmeo_bench::write_graph(&path("g.json"), 4, &[[0, 2], [1, 3]], None);
        for scale in [1.0_f32, 1000.0] {
            let square = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0_f32];
            let bytes: Vec<u8> = square
                .iter()
                .flat_map(|v| (v * scale).to_le_bytes())
                .collect();
            std::fs::write(path("p.bin"), bytes).expect("written");
            let got =
                score(&json!({"graph": path("g.json"), "positions": path("p.bin"), "dims": 2}));
            assert_eq!(got["crossings"], 1);
            assert_eq!(got["overlaps"], 0);
            assert_eq!(got["spread"], 0.0);
        }
    }
}
