//! The imports that serve no scene: the library gives names, and nothing reads them.
//!
//! The names of a library are seen in the whole scene, not only in the file that imports it: an
//! import is judged in every scene that reaches it.

use crate::core::path::extension;
use crate::core::plm::tree::Tree;
use crate::model::ReadFile;
use crate::model::facts::links::{Links, engine_library};
use crate::model::facts::said::{Joined, Said};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The files that the scene `text` joins or mounts, as it writes them; those that the engine carries are left out.
#[must_use]
pub fn joined_files(text: &str) -> Vec<String> {
    let said = Said::read(&Tree::read(text));
    let paths = said.joins.into_iter().map(|joined| joined.path).chain(said.mounts.into_iter().map(|(path, _)| path));
    paths.filter(|path| engine_library(path).is_none()).collect()
}

/// An import, by its file and its place among what that file joins.
type Place = (usize, usize);

/// What the files write and join, for the question asked here.
struct Project<'reads> {
    links: &'reads Links<'reads>,
    said: Vec<Option<&'reads Said>>,
    /// The files that read each name.
    readers: BTreeMap<&'reads str, BTreeSet<usize>>,
}

/// Whether the names of what is joined are then seen in the scene.
fn gives_names(joined: &Joined) -> bool {
    joined.head != "uses" && !joined.is_scene
}

/// The words that `said` reads, those that only declare left out.
fn words_read(said: &Said) -> impl Iterator<Item = &str> {
    let declaring: BTreeSet<usize> = said.declarations.iter().map(|one| one.first).collect();
    let read = said.cited.iter().filter(move |(_, position)| !declaring.contains(position));
    read.flat_map(|(word, _)| word.split('.'))
}

impl<'reads> Project<'reads> {
    fn new(links: &'reads Links<'reads>, reads: &'reads [Arc<ReadFile<'_>>]) -> Self {
        let is_scene = |file: &&'reads Arc<ReadFile<'_>>| extension(file.source().path) == Some("plm");
        let said: Vec<Option<&Said>> =
            reads.iter().map(|file| Some(file).filter(is_scene).map(|file| file.said())).collect();
        let mut readers: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        for (file, said) in said.iter().enumerate() {
            for word in said.iter().flat_map(|said| words_read(said)) {
                readers.entry(word).or_default().insert(file);
            }
        }
        Self { links, said, readers }
    }

    fn said(&self, file: usize) -> Option<&'reads Said> {
        self.said.get(file).copied().flatten()
    }

    /// What `file` joins, each with its place.
    fn joins(&self, file: usize) -> impl Iterator<Item = (Place, &'reads Joined)> {
        self.said(file).into_iter().flat_map(|said| &said.joins).enumerate().map(move |(at, one)| ((file, at), one))
    }

    /// The files whose names `start` sees, `without` one import.
    fn seen(&self, start: usize, without: Option<Place>) -> BTreeSet<usize> {
        let next = |file: usize| {
            let joins = self.joins(file).filter(move |(place, joined)| Some(*place) != without && gives_names(joined));
            joins.flat_map(move |(_, joined)| self.links.found(file, &joined.path))
        };
        self.links.follow(start, next).into_iter().collect()
    }

    /// Every file of the scene `start`, those mounted included; `None` when one of them was not given.
    fn whole(&self, start: usize) -> Option<BTreeSet<usize>> {
        let paths = |file: usize| {
            let mounts = self.said(file).into_iter().flat_map(|said| &said.mounts).map(|(path, _)| path.as_str());
            self.joins(file).map(|(_, joined)| joined.path.as_str()).chain(mounts)
        };
        let files = self.links.closure(start, paths);
        let is_known = |file: usize| {
            paths(file).all(|path| engine_library(path).is_some() || !self.links.found(file, path).is_empty())
        };
        files.iter().all(|&file| is_known(file)).then_some(files)
    }

    /// Whether the scene made of the files `whole` needs one of `lost`: a name of theirs is read
    /// elsewhere, or one of them does something without being named.
    fn needs(&self, whole: &BTreeSet<usize>, lost: &BTreeSet<usize>) -> bool {
        lost.iter().any(|&file| {
            let Some(given) = self.said(file).and_then(|said| said.given.as_ref()) else { return true };
            let path = self.links.files.get(file).map_or("", |source| source.path);
            let has_logic =
                path.strip_suffix("plm").is_some_and(|path| self.links.number(&format!("{path}luau")).is_some());
            let mut readers = given.iter().filter_map(|name| self.readers.get(name.as_str())).flatten();
            has_logic || readers.any(|reader| whole.contains(reader) && !lost.contains(reader))
        })
    }
}

/// The imports of `reads` that no scene needs, by file; `starts` are the scenes and the mounted files.
pub(in crate::model) fn unused_imports<'reads>(
    links: &'reads Links<'reads>,
    reads: &'reads [Arc<ReadFile<'_>>],
    starts: &BTreeSet<usize>,
) -> Vec<(usize, &'reads Joined)> {
    let project = Project::new(links, reads);
    // Whether each import judged so far serves a scene.
    let mut judged: BTreeMap<Place, (&Joined, bool)> = BTreeMap::new();
    for &start in starts {
        let whole = project.whole(start);
        let seen = project.seen(start, None);
        let imports = seen.iter().flat_map(|&file| project.joins(file));
        for (place, joined) in imports.filter(|(_, joined)| joined.head == "import" && gives_names(joined)) {
            let state = judged.entry(place).or_insert((joined, false));
            if state.1 {
                continue;
            }
            let brought: BTreeSet<usize> = links.found(place.0, &joined.path).into_iter().collect();
            state.1 = whole.as_ref().is_none_or(|whole| {
                brought.is_empty() || project.needs(whole, &brought) || {
                    let kept = project.seen(start, Some(place));
                    let lost = seen.difference(&kept).chain(&brought).copied().collect();
                    project.needs(whole, &lost)
                }
            });
        }
    }
    judged.into_iter().filter(|(_, (_, is_used))| !is_used).map(|((file, _), (joined, _))| (file, joined)).collect()
}
