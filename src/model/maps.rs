//! The maps built during one run: the rules that judge exactly the same files share one map, and
//! what is read on it. Above `structure`, which builds them.

use crate::core::parallel::map_all;
use crate::model::ReadFile;
use crate::model::files::Files;
use crate::model::source::Source;
use crate::model::structure::{Construction, construction};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Whether a path of the project is a file, read by the run or not.
type IsFile<'files> = Box<dyn Fn(&str) -> bool + Send + Sync + 'files>;

/// The maps of one run, each built when first asked for.
#[derive(Default)]
pub struct Maps<'files> {
    kept: Mutex<Vec<Arc<Mapped<'files>>>>,
    /// Each file as read, by path and content.
    read: Mutex<BTreeMap<(&'files str, &'files str), Arc<ReadFile<'files>>>>,
    /// Without it, no file is known but those read.
    is_file: Option<IsFile<'files>>,
    /// The rules that judged by a file that the run does not read.
    beyond: Mutex<BTreeSet<&'static str>>,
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
    /// The maps of a run where `is_file` tells whether a path of the project is a file: a symbolic
    /// link, an excluded file and an ignored one exist without being read.
    #[must_use]
    pub fn beside(is_file: impl Fn(&str) -> bool + Send + Sync + 'files) -> Self {
        Self { is_file: Some(Box::new(is_file)), ..Self::default() }
    }

    /// Whether `path`, that the rule `name` was not given, is a file all the same.
    pub(in crate::model) fn is_unread_file(&self, name: &'static str, path: &str) -> bool {
        let is_there = self.is_file.as_ref().is_some_and(|is_file| is_file(path));
        if is_there {
            self.beyond.lock().unwrap_or_else(PoisonError::into_inner).insert(name);
        }
        is_there
    }

    /// Whether the rule `name` judged by a file that the run does not read: its result then depends
    /// on more than the files it was given, and is not to be cached.
    #[must_use]
    pub fn has_looked_beyond(&self, name: &str) -> bool {
        self.beyond.lock().unwrap_or_else(PoisonError::into_inner).contains(name)
    }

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

    /// The files `sources` as read, the scenes and the Luau cut side by side. The longest first: begun
    /// last, it would run alone while the other cores wait.
    pub(in crate::model) fn cut(&self, sources: &[Source<'files>]) -> Vec<Arc<ReadFile<'files>>> {
        let reads = self.read(sources);
        let mut longest_first: Vec<&Arc<ReadFile<'files>>> = reads.iter().collect();
        longest_first.sort_by_key(|file| Reverse(file.source().text.len()));
        map_all(&longest_first, |file| file.cut());
        reads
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

/// The Luau files among `reads`, with their index.
pub(in crate::model) fn logic<'reads, 'files>(
    reads: &'reads [Arc<ReadFile<'files>>],
) -> Vec<(usize, &'reads ReadFile<'files>)> {
    reads.iter().map(Arc::as_ref).enumerate().filter(|(_, file)| file.is_logic()).collect()
}
