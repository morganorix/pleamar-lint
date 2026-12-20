//! Alignment of two sequences: the longest common block, then the same on each side of it (the
//! method of Python's `difflib.SequenceMatcher` without junk).

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;
use std::ops::Range;

/// A stretch of both sequences: the same items, or different ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    /// Whether the items of both ranges are the same.
    pub equal: bool,
    /// Positions in the first sequence.
    pub first: Range<usize>,
    /// Positions in the second sequence.
    pub second: Range<usize>,
}

/// A common block: its start in each sequence and its length.
type Block = (usize, usize, usize);

/// The stretches that turn `first` into `second`, in order.
#[must_use]
pub fn align<Item: Eq + Hash>(first: &[Item], second: &[Item]) -> Vec<Stretch> {
    let mut positions: HashMap<&Item, Vec<usize>> = HashMap::new();
    for (position, item) in second.iter().enumerate() {
        positions.entry(item).or_default().push(position);
    }
    let mut blocks: BTreeMap<usize, Block> = BTreeMap::new();
    let mut waiting = vec![(0..first.len(), 0..second.len())];
    while let Some((left, right)) = waiting.pop() {
        let (start, other, length) = longest(first, &positions, &left, &right);
        if length == 0 {
            continue;
        }
        blocks.insert(start, (start, other, length));
        waiting.push((left.start..start, right.start..other));
        waiting.push((start + length..left.end, other + length..right.end));
    }
    let mut joined: Vec<Block> = Vec::new();
    for (start, other, length) in blocks.into_values() {
        match joined.last_mut() {
            Some(last) if last.0 + last.2 == start && last.1 + last.2 == other => last.2 += length,
            _ => joined.push((start, other, length)),
        }
    }
    joined.push((first.len(), second.len(), 0));
    let mut stretches = Vec::new();
    let (mut done, mut other_done) = (0, 0);
    for (start, other, length) in joined {
        if done < start || other_done < other {
            stretches.push(Stretch { equal: false, first: done..start, second: other_done..other });
        }
        if length > 0 {
            stretches.push(Stretch { equal: true, first: start..start + length, second: other..other + length });
        }
        (done, other_done) = (start + length, other + length);
    }
    stretches
}

/// The longest common block within the two ranges, the earliest one when several are as long.
fn longest<Item: Eq + Hash>(
    first: &[Item],
    positions: &HashMap<&Item, Vec<usize>>,
    left: &Range<usize>,
    right: &Range<usize>,
) -> Block {
    let mut best = (left.start, right.start, 0);
    let mut lengths: HashMap<usize, usize> = HashMap::new();
    for position in left.clone() {
        let mut found: HashMap<usize, usize> = HashMap::new();
        let places = first.get(position).and_then(|item| positions.get(item));
        for &place in places.into_iter().flatten() {
            if place < right.start {
                continue;
            }
            if place >= right.end {
                break;
            }
            let length = place.checked_sub(1).and_then(|before| lengths.get(&before)).copied().unwrap_or(0) + 1;
            found.insert(place, length);
            if length > best.2 {
                best = (position + 1 - length, place + 1 - length, length);
            }
        }
        lengths = found;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_follow_the_longest_common_blocks() {
        let found = align(&[1, 2, 3, 4], &[1, 9, 3, 4, 5]);
        let shown: Vec<_> = found.iter().map(|one| (one.equal, one.first.clone(), one.second.clone())).collect();
        assert_eq!(shown, [(true, 0..1, 0..1), (false, 1..2, 1..2), (true, 2..4, 2..4), (false, 4..4, 4..5)]);
        assert_eq!(align::<u8>(&[], &[]), Vec::new());
    }
}
