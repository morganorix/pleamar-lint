//! How the files of a rule are joined: which one a path written in another means.

use crate::core::path::parent_folder;
use crate::model::installed::Installed;
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};

/// How the files of the rule are joined.
pub(in crate::model) struct Links<'files> {
    pub(in crate::model) files: Vec<Source<'files>>,
    numbers: BTreeMap<&'files str, usize>,
    installed: Installed,
}

/// How a path names what the engine carries, which is no file of the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) enum EngineLibrary {
    /// `ui`.
    Short,
    /// `pleamar:name`.
    Prefixed,
}

/// Whether `path` names a library the engine carries, and how.
pub(in crate::model) fn engine_library(path: &str) -> Option<EngineLibrary> {
    if path == "ui" {
        Some(EngineLibrary::Short)
    } else {
        path.starts_with("pleamar:").then_some(EngineLibrary::Prefixed)
    }
}

/// `path`, written in `from`, from the root of the project; `None` when it leaves it.
fn joined(from: &str, path: &str) -> Option<String> {
    let mut steps: Vec<&str> = Vec::new();
    for step in parent_folder(from).split('/').chain(path.split('/')) {
        match step {
            "" | "." => {}
            ".." => {
                steps.pop()?;
            }
            step => steps.push(step),
        }
    }
    Some(steps.join("/"))
}

impl<'files> Links<'files> {
    /// Those of `files`, some of which take another place once `installed`.
    pub(in crate::model) fn new(files: &[Source<'files>], installed: &Installed) -> Self {
        let numbers = files.iter().enumerate().map(|(number, source)| (source.path, number)).collect();
        Self { files: files.to_vec(), numbers, installed: installed.clone() }
    }

    /// `start` and the files reached from it by the paths that `paths` gives for each file, the
    /// nearest first.
    pub(in crate::model) fn walk<'paths, Paths>(&self, start: usize, paths: impl Fn(usize) -> Paths) -> Vec<usize>
    where
        Paths: IntoIterator<Item = &'paths str>,
    {
        self.follow(start, |file| paths(file).into_iter().flat_map(move |path| self.found(file, path)))
    }

    /// `start` and the files reached from it when `next` gives those that follow each file, the
    /// nearest first; a circle is walked once.
    pub(in crate::model) fn follow<Next>(&self, start: usize, next: impl Fn(usize) -> Next) -> Vec<usize>
    where
        Next: IntoIterator<Item = usize>,
    {
        let mut is_seen = vec![false; self.files.len()];
        let mut reached = vec![start];
        let mut at = 0;
        while let Some(&file) = reached.get(at) {
            at += 1;
            for found in std::iter::once(file).chain(next(file)) {
                let Some(seen) = is_seen.get_mut(found) else { continue };
                if !std::mem::replace(seen, true) && found != start {
                    reached.push(found);
                }
            }
        }
        reached
    }

    /// The files of `walk`, without their order.
    pub(in crate::model) fn closure<'paths, Paths>(
        &self,
        start: usize,
        paths: impl Fn(usize) -> Paths,
    ) -> BTreeSet<usize>
    where
        Paths: IntoIterator<Item = &'paths str>,
    {
        self.walk(start, paths).into_iter().collect()
    }

    /// The number of the file `path`, or else of the one that is there once installed.
    pub(in crate::model) fn number(&self, path: &str) -> Option<usize> {
        let kept = |path: &str| self.numbers.get(path).copied();
        kept(path).or_else(|| self.installed.others(path).iter().find_map(|other| kept(other)))
    }

    /// How to name the file that `path`, written in the file `from`, means when it is not given to
    /// the rule: its path from the root of the project, or `path` itself when there is none.
    pub(in crate::model) fn named(&self, from: usize, path: &str) -> String {
        let written = || path.to_owned();
        if path.starts_with("lib:") { written() } else { self.path_from(from, path).unwrap_or_else(written) }
    }

    /// The path from the root of the project that `path`, written in the file `from`, means, from the place that
    /// file takes once installed when it takes one; nothing when it leaves the project.
    pub(in crate::model) fn path_from(&self, from: usize, path: &str) -> Option<String> {
        self.paths_from(from, path).pop()
    }

    /// Each path from the root of the project that `path`, written in the file `from`, may mean: from where that
    /// file is kept, then from each place it takes once installed: the last one is the one to name.
    pub(in crate::model) fn paths_from(&self, from: usize, path: &str) -> Vec<String> {
        let Some(from) = self.files.get(from).map(|source| source.path) else { return Vec::new() };
        let places = self.installed.places(from).filter_map(|place| joined(&place, path));
        joined(from, path).into_iter().chain(places).collect()
    }

    /// The files that `path`, written in the file `from`, means: none when they are not given to
    /// the rule. An installed library (`lib:name/file`) is found when the project carries it.
    pub(in crate::model) fn found(&self, from: usize, path: &str) -> Vec<usize> {
        if let Some(installed) = path.strip_prefix("lib:") {
            let ending = format!("{installed}.plm");
            let is_it = |path: &str| {
                path.strip_suffix(&ending).is_some_and(|folder| folder.is_empty() || folder.ends_with('/'))
            };
            return self.numbers.iter().filter(|(path, _)| is_it(path)).map(|(_, number)| *number).collect();
        }
        let paths = self.paths_from(from, path);
        let exact = paths.iter().find_map(|path| self.numbers.get(path.as_str()).copied());
        exact.or_else(|| paths.iter().find_map(|path| self.number(path))).into_iter().collect()
    }
}
