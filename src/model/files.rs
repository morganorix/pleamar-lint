//! What each file of a project writes, read once: what the steps that judge the values, the
//! drawings and the instruction share.

use crate::core::parallel::map_all;
use crate::model::ReadFile;
use crate::model::drawings::{Drawn, drawn_by};
use crate::model::facts::links::Links;
use crate::model::source::Source;
use crate::model::structure::{Construction, UnitKind};
use crate::model::values::{Written, written_by};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// What the files of a project write, under their paths.
pub(in crate::model) struct Files<'files> {
    pub by_path: BTreeMap<&'files str, Written>,
    /// The shapes and animations of each file, from the same reading.
    pub drawn: BTreeMap<&'files str, Drawn>,
    pub(in crate::model) links: Links<'files>,
    /// The files that a `mount` brings.
    pub(in crate::model) mounted: BTreeSet<String>,
}

impl<'files> Files<'files> {
    pub(in crate::model) fn new(reads: &[Arc<ReadFile<'files>>], map: &Construction) -> Self {
        let components: BTreeSet<&str> = map
            .units
            .iter()
            .filter(|unit| matches!(unit.kind, UnitKind::Component(_)))
            .map(|unit| unit.name.as_str())
            .collect();
        let each = map_all(reads, |read| (written_by(read, &components), drawn_by(read)));
        let (mut by_path, mut drawn) = (BTreeMap::new(), BTreeMap::new());
        for (read, (values, shapes)) in reads.iter().zip(each) {
            by_path.insert(read.source().path, values);
            drawn.insert(read.source().path, shapes);
        }
        let sources: Vec<Source<'files>> = reads.iter().map(|read| read.source()).collect();
        Self { by_path, drawn, links: Links::new(&sources, &map.installed), mounted: map.mounted.clone() }
    }
}
