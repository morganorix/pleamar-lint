//! What becomes of the sequences of stage 3: told, folded into another one, set aside as strokes
//! only or left on purpose (`docs/structure.md`). The only place where one is dropped.

use crate::core::plm::{Token, name_of};
use crate::model::ReadFile;
use crate::model::answer::COMMON;
use crate::model::blocks::{Reader, Sites, Written, walk};
use crate::model::drawings::Spot;
use crate::model::exception::{Exceptions, REPEATED_SEQUENCE};
use crate::model::sequence::Sequence;
use crate::model::structure::Construction;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The words of the language that draw a stroke (`docs/11-language-reference.md`, "Drawing").
const STROKES: [&str; 3] = ["arc", "line", "path"];

/// The steps of a `path`. `close` fills it: it is not one of them.
const PATH_STEPS: [&str; 3] = ["move", "line", "curve"];

/// One call of a run: the number of the run and the position in it.
pub(in crate::model) type Position = (usize, usize);

/// A sequence before it is sorted.
#[derive(Debug)]
pub(in crate::model) struct Found {
    pub sequence: Sequence,
    /// The calls of each place.
    pub places: Vec<Vec<Position>>,
    pub is_strokes_only: bool,
    /// The scenes that write it.
    pub scenes: BTreeSet<usize>,
}

/// A sequence that a comment leaves as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOnPurpose {
    /// The components called, in order.
    pub calls: Vec<String>,
    /// The line of the first call of each place.
    pub places: Vec<Spot>,
    /// The calls of the other cuts of the same lines, told here only.
    pub folded: Vec<Vec<String>>,
    /// Why, as the comment writes it.
    pub reason: String,
    /// The comment.
    pub marker: Spot,
}

/// The sequences once sorted.
#[derive(Debug, Default)]
pub(in crate::model) struct Sorted {
    /// The told ones, in order, each with the scenes that write it or one folded into it.
    pub told: Vec<(Sequence, BTreeSet<usize>)>,
    pub strokes_only: usize,
    pub left_on_purpose: Vec<LeftOnPurpose>,
    /// The comments that left a sequence.
    pub used: BTreeSet<Spot>,
}

/// The order in which sequences are told: the most places, then the longest.
pub(in crate::model) fn order(first: &Sequence, second: &Sequence) -> std::cmp::Ordering {
    let counts = second.places.len().cmp(&first.places.len()).then(second.calls.len().cmp(&first.calls.len()));
    counts.then_with(|| first.places.cmp(&second.places)).then_with(|| first.calls.cmp(&second.calls))
}

/// The comments of each file that may leave a sequence.
pub(in crate::model) fn markers_of<'source>(reads: &[Arc<ReadFile<'source>>]) -> BTreeMap<&'source str, Exceptions> {
    let sources = reads.iter().map(|read| read.source());
    sources.map(|source| (source.path, Exceptions::scan(source.text, "//", &[]).0)).collect()
}

/// The comments that left no sequence.
pub(in crate::model) fn unused(markers: &BTreeMap<&str, Exceptions>, used: &BTreeSet<Spot>) -> Vec<Spot> {
    let each = markers
        .iter()
        .flat_map(|(path, one)| one.lines_of(REPEATED_SEQUENCE).map(|line| Spot { path: (*path).to_owned(), line }));
    each.filter(|spot| !used.contains(spot)).collect()
}

/// Sets strokes aside, folds the cuts of the same lines, then leaves what a comment asks to.
pub(in crate::model) fn sorted(mut found: Vec<Found>, markers: &BTreeMap<&str, Exceptions>) -> Sorted {
    let mut result = Sorted::default();
    found.sort_by(|first, second| order(&first.sequence, &second.sequence));
    // Each kept one with the calls of its places.
    let mut kept: Vec<(Found, BTreeSet<Position>)> = Vec::new();
    let nothing = BTreeSet::new();
    for one in found {
        if one.is_strokes_only {
            result.strokes_only += 1;
            continue;
        }
        // One with an original is only folded into one that has an original: the call is not lost.
        let blockers: Vec<&BTreeSet<Position>> = kept
            .iter()
            .map(|(other, positions)| {
                let is_lost = one.sequence.original.is_some() && other.sequence.original.is_none();
                if is_lost { &nothing } else { positions }
            })
            .collect();
        let overlaps = |place: &[Position], taken: &BTreeSet<Position>| place.iter().any(|at| taken.contains(at));
        let free = one.places.iter().filter(|place| !blockers.iter().any(|taken| overlaps(place, taken))).count();
        // The one that shares the most places, the first told of them.
        let mut shared: Vec<(usize, usize)> = blockers
            .iter()
            .map(|taken| one.places.iter().filter(|place| overlaps(place, taken)).count())
            .enumerate()
            .filter(|&(_, count)| count > 0)
            .collect();
        shared.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
        let holder = shared.first().filter(|_| free < COMMON);
        if let Some((holder, _)) = holder.and_then(|&(number, _)| kept.get_mut(number)) {
            holder.sequence.folded.push(one.sequence.calls);
            holder.scenes.extend(one.scenes);
        } else {
            let positions = one.places.iter().flatten().copied().collect();
            kept.push((one, positions));
        }
    }
    for (one, _) in kept {
        let mut reason = None;
        for spot in &one.sequence.places {
            let Some(exceptions) = markers.get(spot.path.as_str()) else { continue };
            for line in exceptions.markers_covering(spot.line, REPEATED_SEQUENCE) {
                let marker = Spot { path: spot.path.clone(), line };
                result.used.insert(marker.clone());
                let why = exceptions.reason(line, REPEATED_SEQUENCE).unwrap_or_default().to_owned();
                reason.get_or_insert((why, marker));
            }
        }
        match reason {
            Some((reason, marker)) => {
                let Sequence { calls, places, folded, .. } = one.sequence;
                result.left_on_purpose.push(LeftOnPurpose { calls, places, folded, reason, marker });
            }
            None => result.told.push((one.sequence, one.scenes)),
        }
    }
    result
}

/// What the body of one component writes.
#[derive(Debug, Default)]
struct Drawn {
    draws: bool,
    /// Something else than strokes, `let`, `repeat` and calls.
    has_more: bool,
    called: BTreeSet<usize>,
}

/// What an open block is, inside a component.
#[derive(Debug, Clone, Copy)]
enum Block {
    Body,
    Stroke,
    Path,
}

impl Drawn {
    /// Reads one statement written in `block`; `callee` is the component of the project that it calls,
    /// when it calls one.
    fn read(&mut self, block: Block, statement: &[Token], opens: bool, callee: Option<usize>) -> Block {
        let Some(head) = name_of(statement.first()) else {
            self.has_more |= !statement.is_empty();
            return block;
        };
        match block {
            // Inside a stroke, the statements are its properties: a block there is something else.
            Block::Stroke => self.has_more |= opens,
            Block::Path => {
                self.has_more |= head == "close" || (opens && head != "repeat" && !PATH_STEPS.contains(&head));
            }
            Block::Body if STROKES.contains(&head) => {
                self.draws = true;
                return if head == "path" { Block::Path } else { Block::Stroke };
            }
            Block::Body => match (head, callee) {
                ("let", _) => self.has_more |= opens,
                ("repeat", _) => self.has_more |= !opens,
                (_, Some(unit)) if !opens => {
                    self.called.insert(unit);
                }
                _ => self.has_more = true,
            },
        }
        block
    }
}

/// A [`Reader`] of the blocks of the files that keeps, for each component (by its unit number),
/// what the blocks of its body draw and call.
#[derive(Default)]
struct Bodies(BTreeMap<usize, Drawn>);

impl Reader for Bodies {
    /// The component around the block and what the block is.
    type Block = (Option<usize>, Block);

    fn read(&mut self, block: Option<&mut Self::Block>, written: &Written<'_>) -> Self::Block {
        let (around, block) = block.map_or((None, Block::Body), |open| *open);
        let mut inside = block;
        if let Some(unit) = around {
            let body = self.0.entry(unit).or_default();
            inside = body.read(block, written.statement, written.opens, written.site.and_then(|call| call.unit));
        }
        match written.declared {
            Some(unit) => {
                self.0.entry(unit).or_default();
                (Some(unit), Block::Body)
            }
            None => (around, inside),
        }
    }
}

/// What each component of the project writes in its body.
fn drawn(reads: &[Arc<ReadFile<'_>>], map: &Construction, sites: &Sites<'_>) -> BTreeMap<usize, Drawn> {
    let mut found = Bodies::default();
    for read in reads {
        walk(read, map, sites, (None, Block::Body), &mut found);
    }
    found.0
}

/// The components that only draw strokes, the calls of their bodies followed. In doubt, a
/// component is not one of them.
pub(in crate::model) fn stroke_units(
    reads: &[Arc<ReadFile<'_>>],
    map: &Construction,
    sites: &Sites<'_>,
) -> BTreeSet<usize> {
    let bodies = drawn(reads, map, sites);
    // Grows from those that call nothing: a circle of calls is never reached.
    let mut found: BTreeSet<usize> = BTreeSet::new();
    loop {
        let next: Vec<usize> = bodies
            .iter()
            .filter(|(unit, body)| {
                !found.contains(unit)
                    && !body.has_more
                    && (body.draws || !body.called.is_empty())
                    && body.called.iter().all(|called| found.contains(called))
            })
            .map(|(&unit, _)| unit)
            .collect();
        if next.is_empty() {
            return found;
        }
        found.extend(next);
    }
}
