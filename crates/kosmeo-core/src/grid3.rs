//! A grid of cubes for 3D proximity: points and segments filed in the cells they pass through, and queries for every
//! item that may come within a reach of a point or a segment. A segment is filed at samples half a cell apart (every
//! point of it within a quarter cell of one, for segments up to 500,000 cells long), and a query looks at the cells around its own samples as far as the
//! reach and both quarters take it, so it finds every item within the reach. The cells hash into a fixed table of
//! buckets, each entry keeping its cell, so results are in id order whatever shares a bucket.

use crate::measure3::Point3;

type Key = [i64; 3];

/// Items in cubes `cell` wide.
#[derive(Debug, Clone)]
pub struct Grid3 {
    cell: f64,
    /// Per bucket, the items filed there and the cell each is filed in.
    buckets: Vec<Vec<(Key, u32)>>,
    /// Whether any item filed is a segment, not a point.
    segments: bool,
    /// The entries filed: the table doubles once they outnumber its buckets.
    entries: usize,
}

impl Grid3 {
    /// An empty grid of cubes `cell` wide, sized for about `items` items. Cubes about the reach of the queries wide
    /// search least.
    pub fn new(cell: f64, items: usize) -> Self {
        Self {
            cell: if cell > 0.0 { cell } else { 1.0 },
            buckets: vec![Vec::new(); (2 * items).max(64).next_power_of_two()],
            segments: false,
            entries: 0,
        }
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a hash folded into the table's size"
    )]
    fn bucket(&self, key: &Key) -> usize {
        let hash = key[0].wrapping_mul(73_856_093)
            ^ key[1].wrapping_mul(19_349_663)
            ^ key[2].wrapping_mul(83_492_791);
        (hash as usize) & (self.buckets.len() - 1)
    }

    #[allow(
        clippy::cast_possible_truncation,
        reason = "a cube index of a layout far inside i64; NaN maps to 0"
    )]
    fn key(&self, q: &Point3) -> Key {
        q.map(|x| (x / self.cell).floor() as i64)
    }

    /// The cells the segment `a`-`b` is filed in: its samples half a cell apart, both ends included, each cell once.
    /// At most a million samples, so a segment past 500,000 cells (a broken layout) costs no more than that; its
    /// samples are then farther apart, and a query can miss an item near it.
    /// Along a straight segment the cells only ever step forward along each axis, by at most one, so a cell never
    /// comes back.
    fn path(&self, a: &Point3, b: &Point3, mut each: impl FnMut(Key)) {
        let along = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let length = (along[0] * along[0] + along[1] * along[1] + along[2] * along[2]).sqrt();
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a sample count of a layout's edge, small and positive"
        )]
        let samples = (2.0 * length / self.cell).ceil().min(1e6) as usize;
        let mut last = None;
        for i in 0..=samples {
            let t = if samples == 0 {
                0.0
            } else {
                i as f64 / samples as f64
            };
            let key = self.key(&std::array::from_fn(|axis| a[axis] + t * along[axis]));
            if last != Some(key) {
                each(key);
                last = Some(key);
            }
        }
    }

    fn cells(&self, a: &Point3, b: &Point3) -> Vec<Key> {
        let mut keys = Vec::new();
        self.path(a, b, |key| keys.push(key));
        keys
    }

    /// Files item `id` along the segment `a`-`b` (a point when `a` is `b`).
    pub fn insert(&mut self, id: u32, a: &Point3, b: &Point3) {
        self.segments |= a != b;
        for key in self.cells(a, b) {
            let at = self.bucket(&key);
            self.buckets[at].push((key, id));
            self.entries += 1;
        }
        if self.entries > self.buckets.len() {
            let filed: Vec<(Key, u32)> = self.buckets.drain(..).flatten().collect();
            self.buckets = vec![Vec::new(); 2 * filed.len().next_power_of_two()];
            for (key, id) in filed {
                let at = self.bucket(&key);
                self.buckets[at].push((key, id));
            }
        }
    }

    /// Takes item `id`, filed along `a`-`b`, out again.
    pub fn remove(&mut self, id: u32, a: &Point3, b: &Point3) {
        for key in self.cells(a, b) {
            let at = self.bucket(&key);
            let items = &mut self.buckets[at];
            if let Some(at) = items.iter().position(|&item| item == (key, id)) {
                items.swap_remove(at);
                self.entries -= 1;
            }
        }
    }

    /// Every item filed near the segment `a`-`b` (a point when `a` is `b`), into `out` in id order, each once: a
    /// superset of the items within `reach` of it.
    pub fn near(&self, a: &Point3, b: &Point3, reach: f64, out: &mut Vec<u32>) {
        out.clear();
        let quarters = f64::from(u8::from(a != b) + u8::from(self.segments)) * self.cell / 4.0;
        // Two points this far apart lie in cubes at most this many apart along each axis
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a few cubes; a reach past i64 is no layout"
        )]
        let k = ((reach.max(0.0) + quarters) / self.cell).ceil() as i64;
        // The cubes within k of each path cell, each once: a cube within k of an earlier path cell and of this one is
        // within k of the one before this (the path steps forward along each axis), so only cubes the last missed
        // are new
        let mut last: Option<Key> = None;
        self.path(a, b, |key| {
            for dx in -k..=k {
                for dy in -k..=k {
                    for dz in -k..=k {
                        let cube = [key[0] + dx, key[1] + dy, key[2] + dz];
                        if last.is_some_and(|last| {
                            (0..3).all(|axis| (cube[axis] - last[axis]).abs() <= k)
                        }) {
                            continue;
                        }
                        out.extend(
                            self.buckets[self.bucket(&cube)]
                                .iter()
                                .filter(|(filed, _)| *filed == cube)
                                .map(|&(_, id)| id),
                        );
                    }
                }
            }
            last = Some(key);
        });
        out.sort_unstable();
        out.dedup();
    }
}

fn sub(a: &Point3, b: &Point3) -> Point3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: &Point3, b: &Point3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The distance from `q` to the segment `a`-`b`.
pub fn point_segment(q: &Point3, a: &Point3, b: &Point3) -> f64 {
    let along = sub(b, a);
    let length2 = dot(&along, &along);
    let t = if length2 == 0.0 {
        0.0
    } else {
        (dot(&sub(q, a), &along) / length2).clamp(0.0, 1.0)
    };
    let gap: Point3 = std::array::from_fn(|axis| q[axis] - a[axis] - t * along[axis]);
    dot(&gap, &gap).sqrt()
}

/// The distance between the segments `a`-`b` and `c`-`d`: their closest points (Ericson, Real-Time Collision
/// Detection, 5.1.9).
pub fn segment_segment(a: &Point3, b: &Point3, c: &Point3, d: &Point3) -> f64 {
    let (first, second, from) = (sub(b, a), sub(d, c), sub(a, c));
    let (aa, ee, ff) = (
        dot(&first, &first),
        dot(&second, &second),
        dot(&second, &from),
    );
    let (along_ab, along_cd) = if aa == 0.0 && ee == 0.0 {
        (0.0, 0.0)
    } else if aa == 0.0 {
        (0.0, (ff / ee).clamp(0.0, 1.0))
    } else {
        let cc = dot(&first, &from);
        if ee == 0.0 {
            ((-cc / aa).clamp(0.0, 1.0), 0.0)
        } else {
            let bb = dot(&first, &second);
            let denominator = aa * ee - bb * bb;
            let along_ab = if denominator > 0.0 {
                ((bb * ff - cc * ee) / denominator).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let along_cd = (bb * along_ab + ff) / ee;
            if along_cd < 0.0 {
                ((-cc / aa).clamp(0.0, 1.0), 0.0)
            } else if along_cd > 1.0 {
                (((bb - cc) / aa).clamp(0.0, 1.0), 1.0)
            } else {
                (along_ab, along_cd)
            }
        }
    };
    let gap: Point3 = std::array::from_fn(|axis| {
        a[axis] + along_ab * first[axis] - c[axis] - along_cd * second[axis]
    });
    dot(&gap, &gap).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    #[test]
    fn segment_distances_match_sampling() {
        let mut rng = Rng::new(3);
        let mut point = || std::array::from_fn(|_| rng.next_f64() * 4.0 - 2.0);
        for _ in 0..200 {
            let (a, b, c, d): (Point3, Point3, Point3, Point3) =
                (point(), point(), point(), point());
            let at = |p: &Point3, q: &Point3, t: f64| -> Point3 {
                std::array::from_fn(|axis| p[axis] + t * (q[axis] - p[axis]))
            };
            let mut best = f64::INFINITY;
            for i in 0..=200 {
                let sample = at(&a, &b, f64::from(i) / 200.0);
                best = best.min(point_segment(&sample, &c, &d));
            }
            let exact = segment_segment(&a, &b, &c, &d);
            assert!(
                exact <= best + 1e-9 && best - exact < 0.03,
                "{exact} against {best}"
            );
        }
    }

    #[test]
    fn a_query_finds_every_item_within_its_reach() {
        let mut rng = Rng::new(5);
        let mut point = || std::array::from_fn(|_| rng.next_f64() * 10.0);
        let cell = 1.0;
        let mut grid = Grid3::new(cell, 300);
        let segments: Vec<(Point3, Point3)> = (0..300).map(|_| (point(), point())).collect();
        for (id, (a, b)) in segments.iter().enumerate() {
            grid.insert(u32::try_from(id).unwrap(), a, b);
        }
        // Moved and filed back: the same as filed once
        let (a, b) = segments[7];
        grid.remove(7, &a, &b);
        grid.insert(7, &a, &b);
        let mut out = Vec::new();
        for _ in 0..200 {
            let (c, d) = (point(), point());
            grid.near(&c, &d, 1.3, &mut out);
            for (id, (a, b)) in segments.iter().enumerate() {
                if segment_segment(a, b, &c, &d) <= 1.3 {
                    assert!(
                        out.contains(&u32::try_from(id).unwrap()),
                        "segment {id} missed"
                    );
                }
            }
        }
    }
}
