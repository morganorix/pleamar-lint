//! What `redrawn-shape` and `redrawn-motion` share.

use crate::model::drawings::{Candidate, Spot};
use crate::model::finding::LineFinding;
use crate::model::layers::{Folder, layers, rank_against, stages};
use crate::model::maps::Maps;
use crate::model::source::Source;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// The components of `originals`, as a message names them.
pub(super) fn named<'candidates>(originals: impl Iterator<Item = &'candidates Candidate>) -> String {
    let each: Vec<String> = originals.map(|one| format!("`{}` ({}:{})", one.name, one.path, one.line)).collect();
    each.join(" or ")
}

/// The layers of the scenes, looked at only when something is found.
pub(super) struct Layers<'run, 'files> {
    maps: &'run Maps<'files>,
    scenes: &'run [Source<'files>],
    folders: OnceLock<Vec<Folder>>,
}

impl<'run, 'files> Layers<'run, 'files> {
    pub(super) fn new(maps: &'run Maps<'files>, scenes: &'run [Source<'files>]) -> Self {
        Self { maps, scenes, folders: OnceLock::new() }
    }

    /// `finding`, on a line of the file `path`, with its ways out: its message says to call one of
    /// `originals`, so those that are above `path` are told, then the exception to write.
    pub(super) fn with_ways_out<'candidates>(
        &self,
        finding: LineFinding,
        path: &str,
        originals: impl Iterator<Item = &'candidates Candidate>,
    ) -> LineFinding {
        let folders = self.folders.get_or_init(|| layers(self.maps.of(self.scenes, &BTreeSet::new()).map(), &[]));
        let above = originals.filter(|one| rank_against(folders, path, &one.path) == Some(Ordering::Less));
        let told = above.filter_map(|one| {
            let (_, own, other) = stages(path, &one.path)?;
            Some(format!("before calling `{}`, move it down: `{other}` is above `{own}`", one.name))
        });
        finding.with_options(told.collect()).or_allowed()
    }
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
