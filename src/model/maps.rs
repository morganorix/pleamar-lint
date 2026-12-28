//! The maps built during one run: the rules that judge exactly the same files share one map, and
//! what is read on it. Above `structure`, which builds them.

use crate::core::parallel::map_longest_first;
use crate::model::ReadFile;
use crate::model::files::Files;
use crate::model::installed::Installed;
use crate::model::source::Source;
use crate::model::structure::{Construction, construction};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Whether a path of the project is a file, read by the run or not.
type IsFile<'files> = Box<dyn Fn(&str) -> bool + Send + Sync + 'files>;

/// The maps of one run, each built when first asked for, and what the rule they are given to asks of the disk.
#[derive(Default)]
pub struct Maps<'files> {
    shared: Arc<Shared<'files>>,
    installed: Installed,
    /// Each path asked about besides the files given to the rule, and whether it is a file.
    asked: Mutex<BTreeMap<String, bool>>,
}

/// What every rule of the run shares.
#[derive(Default)]
struct Shared<'files> {
    kept: Mutex<Vec<Arc<Mapped<'files>>>>,
    /// Each file as read, by path and content.
    read: Mutex<BTreeMap<(&'files str, &'files str), Arc<ReadFile<'files>>>>,
    /// Without it, no file is known but those read.
    is_file: Option<IsFile<'files>>,
}

/// What is built from one set of files and library folders.
pub(in crate::model) struct Mapped<'files> {
    sources: Vec<Source<'files>>,
    reads: Vec<Arc<ReadFile<'files>>>,
    libraries: BTreeSet<String>,
    installed: Installed,
    map: OnceLock<Construction>,
    files: OnceLock<Files<'files>>,
}

impl<'files> Maps<'files> {
    /// The maps of a run where `is_file` tells whether a path of the project is a file: a symbolic
    /// link, an excluded file and an ignored one exist without being read.
    #[must_use]
    pub fn beside(is_file: impl Fn(&str) -> bool + Send + Sync + 'files) -> Self {
        let shared = Shared { is_file: Some(Box::new(is_file)), ..Shared::default() };
        Self { shared: Arc::new(shared), ..Self::default() }
    }

    /// The same maps, where some folders take another place once `installed`.
    #[must_use]
    pub fn with_installed(self, installed: Installed) -> Self {
        Self { installed, ..self }
    }

    /// The folders that take another place once installed.
    pub(in crate::model) fn installed(&self) -> &Installed {
        &self.installed
    }

    /// The same maps, for one more rule: what it asks is noted apart from the others.
    #[must_use]
    pub fn for_one_rule(&self) -> Self {
        Self { shared: Arc::clone(&self.shared), installed: self.installed.clone(), ..Self::default() }
    }

    /// Whether `path`, that the rule was not given, is a file all the same, there or once installed. The answer is noted: the result of
    /// the rule depends on it ([`Self::asked`]).
    pub(in crate::model) fn is_unread_file(&self, path: &str) -> bool {
        std::iter::once(path.to_owned()).chain(self.installed.others(path)).any(|path| {
            let is_there = self.is_file(&path);
            self.asked.lock().unwrap_or_else(PoisonError::into_inner).insert(path, is_there);
            is_there
        })
    }

    /// Whether the run can tell which files exist besides those the rule is given.
    pub(in crate::model) fn knows_files(&self) -> bool {
        self.shared.is_file.is_some()
    }

    /// Whether `path` of the project is a file, read by the run or not.
    #[must_use]
    pub fn is_file(&self, path: &str) -> bool {
        self.shared.is_file.as_ref().is_some_and(|is_file| is_file(path))
    }

    /// Each path the rule asked about besides the files it was given, and whether it is a file: its result
    /// holds only as long as these answers do.
    #[must_use]
    pub fn asked(&self) -> BTreeMap<String, bool> {
        self.asked.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// How many different sets of files and library folders were asked for.
    #[must_use]
    pub fn count(&self) -> usize {
        self.shared.kept.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// The files `sources` as read, each one once in the run.
    pub(in crate::model) fn read(&self, sources: &[Source<'files>]) -> Vec<Arc<ReadFile<'files>>> {
        let mut read = self.shared.read.lock().unwrap_or_else(PoisonError::into_inner);
        let of = |source: &Source<'files>| {
            let file = read.entry((source.path, source.text));
            Arc::clone(file.or_insert_with(|| Arc::new(ReadFile::new(source.path, source.text))))
        };
        sources.iter().map(of).collect()
    }

    /// The files `sources` as read, the scenes and the Luau cut side by side, the longest first.
    pub(in crate::model) fn cut(&self, sources: &[Source<'files>]) -> Vec<Arc<ReadFile<'files>>> {
        let reads = self.read(sources);
        map_longest_first(&reads, |file| file.source().text.len(), |file| file.cut());
        reads
    }

    /// What is built from `sources`, paths and contents, and `libraries`.
    pub(in crate::model) fn of(&self, sources: &[Source<'files>], libraries: &BTreeSet<String>) -> Arc<Mapped<'files>> {
        let reads = self.read(sources);
        // Held to find or add the entry only: nothing is built under it.
        let mut kept = self.shared.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = kept.iter().find(|one| one.sources == sources && one.libraries == *libraries) {
            return Arc::clone(found);
        }
        let added = Arc::new(Mapped {
            sources: sources.to_vec(),
            reads,
            libraries: libraries.clone(),
            installed: self.installed.clone(),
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
        self.map.get_or_init(|| construction(&self.reads, &self.libraries, &self.installed))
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
