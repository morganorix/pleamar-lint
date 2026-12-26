//! What each file of a project writes, read once: what the steps that judge the values, the
//! drawings and the instruction share.

use crate::core::plm::split_tokens;
use crate::model::drawings::{Drawn, drawn_by};
use crate::model::facts::links::Links;
use crate::model::facts::scenes::statements;
use crate::model::source::Source;
use crate::model::structure::{Construction, UnitKind};
use crate::model::values::{Written, written_by};
use std::collections::{BTreeMap, BTreeSet};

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
    pub(in crate::model) fn new(sources: &'files [Source<'files>], map: &Construction) -> Self {
        let components: BTreeSet<&str> = map
            .units
            .iter()
            .filter(|unit| matches!(unit.kind, UnitKind::Component(_)))
            .map(|unit| unit.name.as_str())
            .collect();
        let (mut by_path, mut drawn) = (BTreeMap::new(), BTreeMap::new());
        for source in sources {
            let cut = statements(&split_tokens(source.text));
            by_path.insert(source.path, written_by(source.text, &cut, &components));
            drawn.insert(source.path, drawn_by(&cut));
        }
        Self { by_path, drawn, links: Links::new(sources), mounted: map.mounted.clone() }
    }
}
