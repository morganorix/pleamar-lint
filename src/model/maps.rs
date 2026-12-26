//! The maps built during one run: the rules that judge exactly the same files share one map, and
//! what is read on it. Above `structure`, which builds them.

use crate::core::parallel::map_all;
use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::files::Files;
use crate::model::source::Source;
use crate::model::structure::{Construction, construction};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// The maps of one run, each built when first asked for.
#[derive(Default)]
pub struct Maps<'files> {
    kept: Mutex<Vec<Arc<Mapped<'files>>>>,
    /// Each file as read, by path and content.
    read: Mutex<BTreeMap<(&'files str, &'files str), Arc<ReadFile<'files>>>>,
}

/// What is built from one set of files and library folders.
pub(in crate::model) struct Mapped<'files> {
    sources: Vec<Source<'files>>,
    reads: Vec<Arc<ReadFile<'files>>>,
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

    /// The files `sources` as read, each one once in the run.
    pub(in crate::model) fn read(&self, sources: &[Source<'files>]) -> Vec<Arc<ReadFile<'files>>> {
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        let of = |source: &Source<'files>| {
            let file = read.entry((source.path, source.text));
            Arc::clone(file.or_insert_with(|| Arc::new(ReadFile::new(source.path, source.text))))
        };
        sources.iter().map(of).collect()
    }

    /// The Luau files of `sources` with their index, their words cut side by side.
    pub(in crate::model) fn logic(&self, sources: &[Source<'files>]) -> Vec<(usize, Arc<ReadFile<'files>>)> {
        let mut logic: Vec<_> = self.read(sources).into_iter().enumerate().collect();
        logic.retain(|(_, file)| extension(file.source().path) == Some("luau"));
        map_all(&logic, |(_, file)| {
            file.code();
        });
        logic
    }

    /// What is built from `sources`, paths and contents, and `libraries`.
    pub(in crate::model) fn of(&self, sources: &[Source<'files>], libraries: &BTreeSet<String>) -> Arc<Mapped<'files>> {
        let reads = self.read(sources);
        // Held to find or add the entry only: nothing is built under it.
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.iter().find(|one| one.sources == sources && one.libraries == *libraries) {
            return Arc::clone(found);
        }
        let added = Arc::new(Mapped {
            sources: sources.to_vec(),
            reads,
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
        self.map.get_or_init(|| construction(&self.reads, &self.libraries))
    }

    /// What each of the files writes.
    pub(in crate::model) fn files(&self) -> &Files<'files> {
        self.files.get_or_init(|| Files::new(&self.reads, self.map()))
    }
}
