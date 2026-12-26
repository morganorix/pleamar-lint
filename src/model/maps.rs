//! The maps built during one run: the rules that judge exactly the same files share one map, and
//! what is read on it. Above `structure`, which builds them.

use crate::model::files::Files;
use crate::model::source::Source;
use crate::model::structure::{Construction, construction};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The maps of one run, each built when first asked for.
#[derive(Default)]
pub struct Maps<'files> {
    kept: Mutex<Vec<Arc<Mapped<'files>>>>,
}

/// What is built from one set of files and library folders.
pub(in crate::model) struct Mapped<'files> {
    sources: Vec<Source<'files>>,
    libraries: BTreeSet<String>,
    map: OnceLock<Construction>,
    files: OnceLock<Files<'files>>,
}

impl<'files> Maps<'files> {
    /// How many different sets of files and library folders were asked for.
    #[must_use]
    pub fn count(&self) -> usize {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// What is built from `sources`, paths and contents, and `libraries`.
    pub(in crate::model) fn of(&self, sources: &[Source<'files>], libraries: &BTreeSet<String>) -> Arc<Mapped<'files>> {
        // Held to find or add the entry only: nothing is built under it.
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.iter().find(|one| one.sources == sources && one.libraries == *libraries) {
            return Arc::clone(found);
        }
        let added = Arc::new(Mapped {
            sources: sources.to_vec(),
            libraries: libraries.clone(),
            map: OnceLock::new(),
            files: OnceLock::new(),
        });
        kept.push(Arc::clone(&added));
        added
    }
}

impl<'files> Mapped<'files> {
    /// The map of the files.
    pub(in crate::model) fn map(&self) -> &Construction {
        self.map.get_or_init(|| construction(&self.sources, &self.libraries))
    }

    /// What each of the files writes.
    pub(in crate::model) fn files(&self) -> &Files<'files> {
        self.files.get_or_init(|| Files::new(&self.sources, self.map()))
    }
}
