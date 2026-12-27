//! Whose permissions the logic runs with: the scene, or the library with a logic of its own, that a
//! file belongs to, and the files that may use what its `permissions` allow.

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::facts::links::{Links, engine_library};
use crate::model::facts::requires::Requires;
use crate::model::facts::said::Said;
use crate::model::maps::{Maps, logic};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The path of the file `file` of `reads`.
fn path_of<'files>(reads: &[Arc<ReadFile<'files>>], file: usize) -> &'files str {
    reads.get(file).map_or("", |read| read.source().path)
}

/// The files of the rule, read, and how they are joined.
pub(in crate::model) struct Scope<'run, 'files> {
    links: &'run Links<'files>,
    reads: &'run [Arc<ReadFile<'files>>],
    requires: BTreeMap<usize, Vec<usize>>,
    /// The logics that ask for a module not found, or whose name is not written.
    lost: BTreeSet<usize>,
    /// For each file, the scenes that bring its text into theirs.
    bringing: Vec<Vec<usize>>,
    maps: &'run Maps<'files>,
}

/// Where a permission may be used.
#[derive(Default)]
pub(in crate::model) struct Reached<'files> {
    pub scenes: BTreeSet<usize>,
    pub logics: BTreeSet<usize>,
    /// The first file that could not be read.
    pub unread: Option<&'files str>,
}

impl<'run, 'files> Scope<'run, 'files> {
    pub(in crate::model) fn new(
        links: &'run Links<'files>,
        reads: &'run [Arc<ReadFile<'files>>],
        maps: &'run Maps<'files>,
    ) -> Self {
        let scenes = (0..reads.len()).filter(|&file| extension(path_of(reads, file)) == Some("plm"));
        let starts: Vec<usize> = scenes.filter_map(|scene| links.number(&logic_path(path_of(reads, scene))?)).collect();
        let found = Requires::new(links, reads, &starts);
        let mut requires: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for link in &found.links {
            requires.entry(link.from).or_default().push(link.to);
        }
        let lost = found.missing.iter().map(|one| one.file).chain(found.unread).collect();
        let mut scope = Self { links, reads, requires, lost, bringing: Vec::new(), maps };
        let mut bringing = vec![Vec::new(); reads.len()];
        for file in 0..reads.len() {
            for (path, _) in scope.paths(file).filter(|(_, is_brought)| *is_brought) {
                for brought in links.found(file, path) {
                    if let Some(all) = bringing.get_mut(brought) {
                        all.push(file);
                    }
                }
            }
        }
        scope.bringing = bringing;
        scope
    }

    pub(in crate::model) fn path(&self, file: usize) -> &'files str {
        path_of(self.reads, file)
    }

    pub(in crate::model) fn said(&self, file: usize) -> Option<&'run Said> {
        let read = self.reads.get(file)?;
        (extension(read.source().path) == Some("plm")).then(|| read.said())
    }

    /// The paths of what `scene` joins and mounts, and whether each brings its text here.
    fn paths(&self, scene: usize) -> impl Iterator<Item = (&'run str, bool)> {
        let said = self.said(scene);
        let joins = said.into_iter().flat_map(|said| &said.joins);
        let joins = joins.map(|one| (one.path.as_str(), one.head != "uses" && !one.is_scene));
        joins.chain(said.into_iter().flat_map(|said| &said.mounts).map(|(path, _)| (path.as_str(), false)))
    }

    /// `scene`, and the scenes that bring its text into theirs: they share its permissions. Those of
    /// a library are its own.
    fn hosts(&self, scene: usize) -> Vec<usize> {
        if self.said(scene).is_some_and(|said| said.library.is_some()) {
            return vec![scene];
        }
        self.links.follow(scene, |brought| self.bringing.get(brought).cloned().unwrap_or_default())
    }

    /// Whether `file` runs with permissions of its own: a scene, a library with its logic, or a part
    /// with its logic that another file mounts. Those of an included part are its scene's.
    pub(in crate::model) fn is_owner(&self, file: usize) -> bool {
        let Some(said) = self.said(file) else { return false };
        let has_logic = || logic_path(self.path(file)).is_some_and(|path| self.links.number(&path).is_some());
        said.is_scene || (has_logic() && (said.library.is_some() || self.hosts(file).len() == 1))
    }

    /// `owner` and the files that bring their text into it, the libraries among them included.
    pub(in crate::model) fn texts(&self, owner: usize) -> BTreeSet<usize> {
        let brought = |file: usize| self.paths(file).filter(|(_, is_brought)| *is_brought).map(|(path, _)| path);
        self.links.closure(owner, brought)
    }

    /// The first file that one of `files` includes and that is not found.
    pub(in crate::model) fn missing(&self, files: &BTreeSet<usize>) -> Option<&'run str> {
        let joins = files
            .iter()
            .flat_map(|&file| self.said(file).into_iter().flat_map(|said| &said.joins).map(move |join| (file, join)));
        let mut lost = joins.filter(|(file, join)| join.head == "include" && self.is_lost(*file, &join.path));
        lost.next().map(|(_, join)| join.path.as_str())
    }

    /// Whether `path`, written in `file`, is neither found nor a library of the engine.
    fn is_lost(&self, file: usize, path: &str) -> bool {
        engine_library(path).is_none() && self.links.found(file, path).is_empty()
    }

    /// The logic beside `owner` and the modules it asks for, those that are found.
    pub(in crate::model) fn logics(&self, owner: usize) -> BTreeSet<usize> {
        let start = logic_path(self.path(owner)).and_then(|path| self.links.number(&path));
        let next = |file: usize| self.requires.get(&file).into_iter().flatten().copied();
        start.into_iter().flat_map(|start| self.links.follow(start, next)).collect()
    }

    /// The files that may use the permissions of `scene`.
    pub(in crate::model) fn reached(&self, scene: usize) -> Reached<'run>
    where
        'files: 'run,
    {
        let mut reached = Reached::default();
        for host in self.hosts(scene) {
            reached.scenes.extend(self.links.closure(host, |file| self.paths(file).map(|(path, _)| path)));
            let Some(path) = logic_path(self.path(host)) else { continue };
            if self.links.number(&path).is_some() {
                reached.logics.extend(self.logics(host));
            } else if self.maps.is_unread_file(&path) {
                reached.unread = Some(self.path(host));
            }
        }
        // A module that cannot be followed may be any of them.
        if !reached.logics.is_disjoint(&self.lost) {
            reached.logics = logic(self.reads).into_iter().map(|(file, _)| file).collect();
        }
        let lost = reached.scenes.iter().flat_map(|&file| self.paths(file).map(move |(path, _)| (file, path)));
        reached.unread =
            reached.unread.or(lost.filter(|&(file, path)| self.is_lost(file, path)).map(|(_, path)| path).next());
        reached
    }
}

/// The logic beside the scene `path`.
pub(in crate::model) fn logic_path(path: &str) -> Option<String> {
    Some(format!("{}luau", path.strip_suffix("plm")?))
}

/// `audio` for `audio.volume`, `say` for `say:bar`.
pub(in crate::model) fn service_of(name: &str) -> &str {
    name.split(['.', ':']).next().unwrap_or(name)
}
