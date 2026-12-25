//! What `redrawn-shape` and `redrawn-motion` share.

use crate::model::drawings::Candidate;
use crate::model::finding::LineFinding;
use crate::model::rule::Source;
use serde::Deserialize;

/// Neither rule has an option.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoOptions {}

/// The components of `originals`, as a message names them.
pub(super) fn named<'candidates>(originals: impl Iterator<Item = &'candidates Candidate>) -> String {
    let each: Vec<String> = originals.map(|one| format!("`{}` ({}:{})", one.name, one.path, one.line)).collect();
    each.join(" or ")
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
