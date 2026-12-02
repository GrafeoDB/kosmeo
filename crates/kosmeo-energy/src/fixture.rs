//! The lab's sample graph and its energy values, exported by `lab/fixtures.py`, for the parity tests.

use kosmeo_core::GraphInput;
use kosmeo_core::geometry::Point;

/// The sample as the lab sees it, and the values the lab computed on it.
pub(crate) struct Sample {
    pub input: GraphInput,
    pub start: Vec<Point>,
    /// nodes, edges, joined pairs, all pairs, sibling weight, importance sum
    pub norm: [f64; 6],
    pub importance: Vec<f64>,
    /// The scene's unit and area at the start
    pub scene: [f64; 2],
    pub local: Vec<f64>,
}

pub(crate) fn sample() -> Sample {
    let text = include_str!("../tests/fixtures/sample.txt");
    let (mut n, mut caption, mut edges, mut types) = (0, Vec::new(), Vec::new(), Vec::new());
    let mut sample = Sample {
        input: GraphInput::default(),
        start: Vec::new(),
        norm: [0.0; 6],
        importance: Vec::new(),
        scene: [0.0; 2],
        local: Vec::new(),
    };
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let mut words = line.split_whitespace();
        let key = words.next().expect("a fixture line starts with its key");
        let words: Vec<&str> = words.collect();
        let number = |k: usize| -> f64 { words[k].parse().expect("fixture values are numbers") };
        let index =
            |k: usize| -> u32 { words[k].parse().expect("fixture indices are whole numbers") };
        let values: Vec<f64> = (0..words.len()).map(number).collect();
        match key {
            "n" => n = index(0),
            "caption" => caption.push([
                words[0].parse().expect("a caption width"),
                words[1].parse().expect("a caption height"),
            ]),
            "edge" => {
                edges.push([index(0), index(1)]);
                types.push(index(2));
            }
            "start" => sample.start.push([values[0], values[1]]),
            "norm" => sample.norm.copy_from_slice(&values),
            "importance" => sample.importance.push(values[0]),
            "scene" => sample.scene.copy_from_slice(&values),
            "local" => sample.local.push(values[0]),
            other => panic!("unknown fixture key {other}"),
        }
    }
    sample.input = GraphInput {
        caption: Some(caption),
        edge_type: Some(types),
        ..GraphInput::new(n, edges)
    };
    sample
}
