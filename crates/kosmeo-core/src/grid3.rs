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

    fn cells(&self, a: &Point3, b: &Point3) -> Vec<Key> {
        let mut keys = Vec::new();
        path(self.cell, a, b, |key| keys.push(key));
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
    /// superset of the items within `reach` of it. Returns how many cubes and listings it looked at, the work of the
    /// query.
    pub fn near(&self, a: &Point3, b: &Point3, reach: f64, out: &mut Vec<u32>) -> u64 {
        out.clear();
        let mut looked = 0;
        let k = cubes_apart(self.cell, a != b, self.segments, reach);
        // The cubes within k of each path cell, each once: a cube within k of an earlier path cell and of this one is
        // within k of the one before this (the path steps forward along each axis), so only cubes the last missed
        // are new
        let mut last: Option<Key> = None;
        path(self.cell, a, b, |key| {
            for dx in -k..=k {
                for dy in -k..=k {
                    for dz in -k..=k {
                        let cube = [key[0] + dx, key[1] + dy, key[2] + dz];
                        if last.is_some_and(|last| {
                            (0..3).all(|axis| (cube[axis] - last[axis]).abs() <= k)
                        }) {
                            continue;
                        }
                        looked += 1;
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
        looked += out.len() as u64;
        out.sort_unstable();
        out.dedup();
        looked
    }
}

/// The cubes `cell` wide the segment `a`-`b` is filed in, each once: a cube can only come again right after itself.
fn path(cell: f64, a: &Point3, b: &Point3, mut each: impl FnMut(Key)) {
    let mut last = None;
    samples(cell, a, b, |key| {
        if last != Some(key) {
            each(key);
            last = Some(key);
        }
    });
}

/// The cube of each sample of the segment `a`-`b`: half a cell apart, both ends included. At most a million samples, so
/// a segment past 500,000 cells (a broken layout) costs no more than that; its samples are then farther apart, and a
/// query can miss an item near it.
/// Along a straight segment the cells only ever step forward along each axis, by at most one, so a cell never
/// comes back.
fn samples(cell: f64, a: &Point3, b: &Point3, mut each: impl FnMut(Key)) {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a cube index of a layout far inside i64; NaN maps to 0"
    )]
    let key = |q: Point3| {
        q.map(|x| {
            // Rounded down by hand: `floor` is a call where the target has no instruction for it
            let x = x / cell;
            let cut = x as i64;
            cut.saturating_sub(i64::from(cut as f64 > x))
        })
    };
    let along = sub(b, a);
    let length = dot(&along, &along).sqrt();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a sample count of a layout's edge, small and positive"
    )]
    let samples = (2.0 * length / cell).ceil().min(1e6) as usize;
    for i in 0..=samples {
        let t = if samples == 0 {
            0.0
        } else {
            i as f64 / samples as f64
        };
        each(key(std::array::from_fn(|axis| a[axis] + t * along[axis])));
    }
}

/// How many cubes apart along each axis two items within `reach` of each other are filed at most: a quarter cell more
/// for each of the two that is a segment.
fn cubes_apart(cell: f64, query: bool, items: bool, reach: f64) -> i64 {
    let quarters = f64::from(u8::from(query) + u8::from(items)) * cell / 4.0;
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a few cubes; a reach past i64 is no layout"
    )]
    let k = ((reach.max(0.0) + quarters) / cell).ceil() as i64;
    k
}

/// A block of 4 by 4 by 4 cubes that holds an item.
#[derive(Debug, Clone, Copy)]
struct Block {
    at: Key,
    /// The cubes any item here is filed in, a bit each: x + 4 y + 16 z within the block.
    cubes: u64,
    /// Its number, in the order the blocks were found; [`FREE`] for an empty place in the table.
    number: u32,
}

const FREE: u32 = u32::MAX;

/// Items filed once, in the cubes [`Grid3`] files them in, for many queries: [`Still3::near`] finds exactly what
/// [`Grid3::near`] finds. A block's 64 cubes are the bits of a word, so a query meets an item in a whole block with one
/// test, and looks a block up once however many of its cubes it searches.
#[derive(Debug, Clone)]
pub(crate) struct Still3 {
    cell: f64,
    segments: bool,
    /// The blocks by hash, at most half full; a power of two long.
    table: Vec<Block>,
    /// Per block number, where its items start in `ids` and `cubes`, and the end.
    starts: Vec<usize>,
    /// The items of each block in id order, and the cubes of the block each is filed in.
    ids: Vec<u32>,
    cubes: Vec<u64>,
    /// Per item, the last query that found it.
    found: Vec<u32>,
    query: u32,
}

/// Where `at` is in `table`, or the empty place it would take.
fn place(table: &[Block], at: &Key) -> usize {
    #[allow(clippy::cast_sign_loss, reason = "a hash: only the bits matter")]
    let hash = [
        0x9e37_79b9_7f4a_7c15_u64,
        0xc2b2_ae3d_27d4_eb4f,
        0x1656_67b1_9e37_79f9,
    ]
    .iter()
    .zip(at)
    .fold(0_u64, |sum, (by, &x)| {
        sum.wrapping_add((x as u64).wrapping_mul(*by))
    });
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the high half of a hash, folded into the table's size"
    )]
    let mut slot = (hash >> 32) as usize & (table.len() - 1);
    while table[slot].number != FREE && table[slot].at != *at {
        slot = (slot + 1) & (table.len() - 1);
    }
    slot
}

/// Adds the cubes within `k` of cube `key` to those searched in the 27 blocks around its block.
fn add_box(around: &mut [u64; 27], key: &Key, k: i64) {
    // Per axis 12 bits over the block before, this one and the next, as four bits for each
    let [x, y, z] = key.map(|x| {
        let line = ((1_u64 << (2 * k + 1)) - 1) << ((x & 3) + 4 - k);
        [line & 15, line >> 4 & 15, line >> 8 & 15]
    });
    // A cube's bit is x + 4 y + 16 z: four bits of x, times a bit per row and a bit per layer
    let y = y.map(|y| (y | y << 3 | y << 6 | y << 9) & 0x1111);
    let z = z.map(|z| (z | z << 15 | z << 30 | z << 45) & 0x0001_0001_0001_0001);
    for (nine, x) in around.as_chunks_mut::<9>().0.iter_mut().zip(x) {
        for (three, y) in nine.as_chunks_mut::<3>().0.iter_mut().zip(y) {
            let layer = x * y;
            if layer != 0 {
                for (cubes, z) in three.iter_mut().zip(z) {
                    *cubes |= layer * z;
                }
            }
        }
    }
}

impl Still3 {
    /// The segments `ends` (points where both ends are the same) in cubes `cell` wide; item `i` is the `i`th.
    pub fn new<'a>(cell: f64, ends: impl Iterator<Item = [&'a Point3; 2]>) -> Self {
        let cell = if cell > 0.0 { cell } else { 1.0 };
        let free = Block {
            at: [0; 3],
            cubes: 0,
            number: FREE,
        };
        let mut table = vec![free; 1024];
        let mut sizes: Vec<usize> = Vec::new();
        let mut filed: Vec<(u32, u32, u64)> = Vec::new();
        let mut file = |id: u32, at: Key, cubes: u64| {
            let mut slot = place(&table, &at);
            if table[slot].number == FREE {
                if 2 * (sizes.len() + 1) > table.len() {
                    let grown = vec![free; 2 * table.len()];
                    for block in std::mem::replace(&mut table, grown) {
                        if block.number != FREE {
                            let slot = place(&table, &block.at);
                            table[slot] = block;
                        }
                    }
                    slot = place(&table, &at);
                }
                let number = u32::try_from(sizes.len()).expect("fewer blocks than u32::MAX");
                table[slot] = Block {
                    at,
                    cubes: 0,
                    number,
                };
                sizes.push(0);
            }
            let block = &mut table[slot];
            block.cubes |= cubes;
            sizes[block.number as usize] += 1;
            filed.push((block.number, id, cubes));
        };
        let mut segments = false;
        let mut count = 0;
        for [a, b] in ends {
            segments |= a != b;
            // A path never comes back to a block it left, so each block files an item once
            let mut here: Option<(Key, u64)> = None;
            samples(cell, a, b, |key| {
                let at = key.map(|x| x >> 2);
                let bit = 1 << ((key[0] & 3) + 4 * (key[1] & 3) + 16 * (key[2] & 3));
                match &mut here {
                    Some((last, cubes)) if *last == at => *cubes |= bit,
                    _ => {
                        if let Some((last, cubes)) = here.replace((at, bit)) {
                            file(count, last, cubes);
                        }
                    }
                }
            });
            if let Some((last, cubes)) = here {
                file(count, last, cubes);
            }
            count += 1;
        }
        let mut starts = Vec::with_capacity(sizes.len() + 1);
        let mut total = 0;
        for size in sizes {
            starts.push(total);
            total += size;
        }
        starts.push(total);
        let (mut ids, mut cubes) = (vec![0; total], vec![0; total]);
        let mut next = starts.clone();
        for (number, id, bits) in filed {
            let to = &mut next[number as usize];
            (ids[*to], cubes[*to]) = (id, bits);
            *to += 1;
        }
        Self {
            cell,
            segments,
            table,
            starts,
            ids,
            cubes,
            found: vec![0; count as usize],
            query: 0,
        }
    }

    /// What [`Grid3::near`] finds, from item `from` on, in no particular order. `reach` is at
    /// most three and a half cells.
    pub fn near(&mut self, a: &Point3, b: &Point3, reach: f64, from: u32, out: &mut Vec<u32>) {
        out.clear();
        self.query += 1;
        let k = cubes_apart(self.cell, a != b, self.segments, reach);
        assert!(k <= 4, "a reach of {k} cubes");
        // The cubes searched in the 27 blocks around the path's block. A block the path has moved away from gets no
        // more of them (the path only steps forward), so it is looked up then, once
        let mut around = [0_u64; 27];
        let mut centre = None;
        path(self.cell, a, b, |key| {
            let at = key.map(|x| x >> 2);
            if centre != Some(at) {
                if let Some(last) = centre {
                    around = self.leave(&around, &last, Some(&at), from, out);
                }
                centre = Some(at);
            }
            add_box(&mut around, &key, k);
        });
        if let Some(last) = centre {
            self.leave(&around, &last, None, from, out);
        }
    }

    /// Looks up the blocks around block `last` that aren't around block `next` too, and gives what is searched in the
    /// rest, as the blocks around `next`.
    fn leave(
        &mut self,
        around: &[u64; 27],
        last: &Key,
        next: Option<&Key>,
        from: u32,
        out: &mut Vec<u32>,
    ) -> [u64; 27] {
        let mut kept = [0; 27];
        for (i, &cubes) in (0_i64..).zip(around) {
            if cubes == 0 {
                continue;
            }
            let at = [
                last[0].wrapping_add(i / 9 - 1),
                last[1].wrapping_add(i / 3 % 3 - 1),
                last[2].wrapping_add(i % 3 - 1),
            ];
            if let Some(next) = next {
                let [x, y, z] = [0, 1, 2].map(|axis| at[axis].wrapping_sub(next[axis]) + 1);
                if [x, y, z].iter().all(|side| (0..3).contains(side)) {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "0 to 26"
                    )]
                    let to = (9 * x + 3 * y + z) as usize;
                    kept[to] = cubes;
                    continue;
                }
            }
            let block = &self.table[place(&self.table, &at)];
            if block.cubes & cubes == 0 {
                continue;
            }
            let here = self.starts[block.number as usize]..self.starts[block.number as usize + 1];
            for (&id, &filed) in self.ids[here.clone()].iter().zip(&self.cubes[here]).rev() {
                if id < from {
                    break;
                }
                if filed & cubes != 0 && self.found[id as usize] != self.query {
                    self.found[id as usize] = self.query;
                    out.push(id);
                }
            }
        }
        kept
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
