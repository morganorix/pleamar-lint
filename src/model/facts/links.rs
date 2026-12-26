//! How the files of a rule are joined: which one a path written in another means.

use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};

/// How the files of the rule are joined.
pub(in crate::model) struct Links<'files> {
    pub(in crate::model) files: Vec<Source<'files>>,
    numbers: BTreeMap<&'files str, usize>,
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
    let folder = from.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut steps: Vec<&str> = Vec::new();
    for step in folder.split('/').chain(path.split('/')) {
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
    pub(in crate::model) fn new(files: &[Source<'files>]) -> Self {
        let numbers = files.iter().enumerate().map(|(number, source)| (source.path, number)).collect();
        Self { files: files.to_vec(), numbers }
    }

    /// `start` and the files reached from it by the paths that `paths` gives for each file, the
    /// nearest first; a circle is walked once. The only walk of the imports.
    pub(in crate::model) fn walk<'paths, Paths>(&self, start: usize, paths: impl Fn(usize) -> Paths) -> Vec<usize>
    where
        Paths: IntoIterator<Item = &'paths str>,
    {
        let mut reached = vec![start];
        let mut next = 0;
        while let Some(&file) = reached.get(next) {
            next += 1;
            for found in paths(file).into_iter().flat_map(|path| self.found(file, path)) {
                if !reached.contains(&found) {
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

    /// The number of the file `path`.
    pub(in crate::model) fn number(&self, path: &str) -> Option<usize> {
        self.numbers.get(path).copied()
    }

    /// How to name the file that `path`, written in the file `from`, means when it is not given to
    /// the rule: its path from the root of the project, or `path` itself when there is none.
    pub(in crate::model) fn named(&self, from: usize, path: &str) -> String {
        let from = self.files.get(from).map_or("", |source| source.path);
        let written = || path.to_owned();
        if path.starts_with("lib:") { written() } else { joined(from, path).unwrap_or_else(written) }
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
        let from = self.files.get(from).map_or("", |source| source.path);
        joined(from, path).and_then(|path| self.numbers.get(path.as_str())).copied().into_iter().collect()
    }
}
