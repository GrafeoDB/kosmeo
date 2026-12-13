//! Sorts shared by every caller: each `slice::sort_by` with a comparison of its own is 8 KB of code in the WASM module,
//! so the sorts whose speed doesn't matter go through these. They are stable.

use std::cmp::Ordering;
use std::collections::BTreeSet;

/// Sorts node numbers by `compare`.
pub fn nodes(list: &mut [usize], compare: &mut dyn FnMut(usize, usize) -> Ordering) {
    list.sort_by(|&a, &b| compare(a, b));
}

/// Sorts 32-bit node or edge numbers by `compare`.
pub fn ids(list: &mut [u32], compare: &mut dyn FnMut(u32, u32) -> Ordering) {
    list.sort_by(|&a, &b| compare(a, b));
}

/// Sorts pairs of nodes. Every sort of them goes through here: a second one (`sort_unstable` beside the stable sort the
/// ordered sets use) is 10 KB of code.
pub fn pairs(list: &mut [[u32; 2]]) {
    list.sort_by(Ord::cmp);
}

/// The set of `items`, put in one by one: collecting a set sorts first, which is 3.5 KB of code per type.
pub fn set<T: Ord>(items: impl IntoIterator<Item = T>) -> BTreeSet<T> {
    let mut set = BTreeSet::new();
    set.extend(items);
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_ones_keep_their_order() {
        let mut list: Vec<usize> = (0..100).collect();
        nodes(&mut list, &mut |a, b| (b % 3).cmp(&(a % 3)));
        let want: Vec<usize> = [2, 1, 0]
            .iter()
            .flat_map(|r| (*r..100).step_by(3))
            .collect();
        assert_eq!(list, want);
        let mut list: Vec<u32> = (0..100).collect();
        ids(&mut list, &mut |a, b| (b % 3).cmp(&(a % 3)));
        assert!(list.iter().zip(&want).all(|(&a, &b)| a as usize == b));
    }
}
