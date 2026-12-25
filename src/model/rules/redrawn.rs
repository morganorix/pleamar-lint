//! What `redrawn-shape` and `redrawn-motion` share.

use crate::model::drawings::{Candidate, Spot};
use crate::model::finding::LineFinding;
use crate::model::rule::Source;
use std::collections::BTreeMap;

/// The components of `originals`, as a message names them.
pub(super) fn named<'candidates>(originals: impl Iterator<Item = &'candidates Candidate>) -> String {
    let each: Vec<String> = originals.map(|one| format!("`{}` ({}:{})", one.name, one.path, one.line)).collect();
    each.join(" or ")
}

/// One finding for what a place says, a fault of one scene before a doubt of another.
pub(super) fn one_by_place(
    found: impl Iterator<Item = (LineFinding, (Spot, String))>,
) -> impl Iterator<Item = (String, LineFinding)> {
    let mut held: BTreeMap<(Spot, String), LineFinding> = BTreeMap::new();
    for (finding, place) in found {
        if held.get(&place).is_none_or(|one| one.is_doubt() && !finding.is_doubt()) {
            held.insert(place, finding);
        }
    }
    held.into_iter().map(|((spot, _), finding)| (spot.path, finding))
}

/// Each finding with the index of its file in `files`.
pub(super) fn located(
    files: &[Source<'_>],
    findings: impl Iterator<Item = (String, LineFinding)>,
) -> Vec<(usize, LineFinding)> {
    findings
        .filter_map(|(path, finding)| Some((files.iter().position(|source| source.path == path)?, finding)))
        .collect()
}
