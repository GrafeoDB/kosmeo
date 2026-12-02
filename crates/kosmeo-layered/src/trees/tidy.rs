//! The tidy tree (Buchheim, Jünger and Leipert 2002: Walker's algorithm in linear time): each depth a row, subtrees
//! packed side by side as close as their nodes allow, a parent centred over its first and last child, and the drawing
//! of a mirrored tree mirrored. Both walks run on explicit stacks, so a tree thousands of levels deep doesn't recurse.

/// Per node of the tree under `root`, its x: nodes in a row at least `half[a] + half[b] + gap` apart. `children` lists
/// each node's children left to right. Nodes outside the tree keep x 0.
pub fn place(children: &[Vec<u32>], root: usize, half: &[f64], gap: f64) -> Vec<f64> {
    place_over(children, root, half, gap, &[])
}

/// [`place`], with each node `over_first` marks placed over its first child instead of between its first and last
/// (leaf stacking: a folder over its block of files, its subfolders to the right). The walk's contours include it, so
/// nothing overlaps.
pub fn place_over(
    children: &[Vec<u32>],
    root: usize,
    half: &[f64],
    gap: f64,
    over_first: &[bool],
) -> Vec<f64> {
    let n = children.len();
    let mut walker = Walker {
        children,
        half,
        over_first,
        gap,
        parent: vec![usize::MAX; n],
        number: vec![0; n],
        prelim: vec![0.0; n],
        modifier: vec![0.0; n],
        shift: vec![0.0; n],
        change: vec![0.0; n],
        thread: vec![usize::MAX; n],
        ancestor: (0..n).collect(),
    };
    for v in 0..n {
        for (i, &c) in children[v].iter().enumerate() {
            walker.parent[c as usize] = v;
            walker.number[c as usize] = i;
        }
    }
    walker.first_walk(root);
    walker.second_walk(root)
}

struct Walker<'a> {
    children: &'a [Vec<u32>],
    half: &'a [f64],
    over_first: &'a [bool],
    gap: f64,
    parent: Vec<usize>,
    /// The index among its siblings.
    number: Vec<usize>,
    prelim: Vec<f64>,
    modifier: Vec<f64>,
    shift: Vec<f64>,
    change: Vec<f64>,
    thread: Vec<usize>,
    ancestor: Vec<usize>,
}

const NONE: usize = usize::MAX;

impl Walker<'_> {
    fn distance(&self, left: usize, right: usize) -> f64 {
        self.half[left] + self.half[right] + self.gap
    }

    fn kids(&self, v: usize) -> &[u32] {
        &self.children[v]
    }

    fn left_sibling(&self, v: usize) -> usize {
        match (self.parent[v], self.number[v]) {
            (NONE, _) | (_, 0) => NONE,
            (p, i) => self.children[p][i - 1] as usize,
        }
    }

    fn leftmost_sibling(&self, v: usize) -> usize {
        match self.parent[v] {
            NONE => v,
            p => self.children[p][0] as usize,
        }
    }

    fn next_left(&self, v: usize) -> usize {
        self.kids(v).first().map_or(self.thread[v], |&c| c as usize)
    }

    fn next_right(&self, v: usize) -> usize {
        self.kids(v).last().map_or(self.thread[v], |&c| c as usize)
    }

    /// The first walk in post-order: each child placed, then pushed clear of its left siblings' subtrees, then the
    /// node itself centred over its children.
    fn first_walk(&mut self, root: usize) {
        // (node, next child, default ancestor)
        let mut stack = vec![(
            root,
            0,
            self.kids(root).first().map_or(root, |&c| c as usize),
        )];
        while let Some(&(v, next, _)) = stack.last() {
            if next < self.kids(v).len() {
                let w = self.kids(v)[next] as usize;
                stack.push((w, 0, self.kids(w).first().map_or(w, |&c| c as usize)));
                continue;
            }
            self.finish(v);
            stack.pop();
            if let Some(frame) = stack.last_mut() {
                frame.2 = Self::apportion(self, v, frame.2);
                frame.1 += 1;
            }
        }
    }

    fn finish(&mut self, v: usize) {
        let left = self.left_sibling(v);
        if self.kids(v).is_empty() {
            self.prelim[v] = if left == NONE {
                0.0
            } else {
                self.prelim[left] + self.distance(left, v)
            };
            return;
        }
        self.execute_shifts(v);
        let (first, last) = (
            self.kids(v)[0] as usize,
            *self.kids(v).last().expect("children") as usize,
        );
        let midpoint = if self.over_first.get(v).copied().unwrap_or(false) {
            self.prelim[first]
        } else {
            f64::midpoint(self.prelim[first], self.prelim[last])
        };
        if left == NONE {
            self.prelim[v] = midpoint;
        } else {
            self.prelim[v] = self.prelim[left] + self.distance(left, v);
            self.modifier[v] = self.prelim[v] - midpoint;
        }
    }

    fn apportion(&mut self, v: usize, mut default: usize) -> usize {
        let w = self.left_sibling(v);
        if w == NONE {
            return default;
        }
        let (mut vir, mut vor, mut vil, mut vol) = (v, v, w, self.leftmost_sibling(v));
        let (mut sir, mut sor, mut sil, mut sol) = (
            self.modifier[vir],
            self.modifier[vor],
            self.modifier[vil],
            self.modifier[vol],
        );
        while self.next_right(vil) != NONE && self.next_left(vir) != NONE {
            vil = self.next_right(vil);
            vir = self.next_left(vir);
            vol = self.next_left(vol);
            vor = self.next_right(vor);
            self.ancestor[vor] = v;
            let shift =
                (self.prelim[vil] + sil) - (self.prelim[vir] + sir) + self.distance(vil, vir);
            if shift > 0.0 {
                let from = if self.parent[self.ancestor[vil]] == self.parent[v] {
                    self.ancestor[vil]
                } else {
                    default
                };
                self.move_subtree(from, v, shift);
                sir += shift;
                sor += shift;
            }
            sil += self.modifier[vil];
            sir += self.modifier[vir];
            sol += self.modifier[vol];
            sor += self.modifier[vor];
        }
        if self.next_right(vil) != NONE && self.next_right(vor) == NONE {
            self.thread[vor] = self.next_right(vil);
            self.modifier[vor] += sil - sor;
        }
        if self.next_left(vir) != NONE && self.next_left(vol) == NONE {
            self.thread[vol] = self.next_left(vir);
            self.modifier[vol] += sir - sol;
            default = v;
        }
        default
    }

    #[allow(clippy::cast_precision_loss, reason = "sibling counts are small")]
    fn move_subtree(&mut self, left: usize, right: usize, shift: f64) {
        let subtrees = (self.number[right] - self.number[left]) as f64;
        self.change[right] -= shift / subtrees;
        self.shift[right] += shift;
        self.change[left] += shift / subtrees;
        self.prelim[right] += shift;
        self.modifier[right] += shift;
    }

    fn execute_shifts(&mut self, v: usize) {
        let (mut shift, mut change) = (0.0, 0.0);
        for i in (0..self.kids(v).len()).rev() {
            let w = self.kids(v)[i] as usize;
            self.prelim[w] += shift;
            self.modifier[w] += shift;
            change += self.change[w];
            shift += self.shift[w] + change;
        }
    }

    /// The second walk in pre-order: each node at its preliminary x plus the sum of its ancestors' modifiers.
    fn second_walk(&self, root: usize) -> Vec<f64> {
        let mut x = vec![0.0; self.children.len()];
        let mut stack = vec![(root, 0.0)];
        while let Some((v, m)) = stack.pop() {
            x[v] = self.prelim[v] + m;
            for &c in self.kids(v) {
                stack.push((c as usize, m + self.modifier[v]));
            }
        }
        x
    }
}
