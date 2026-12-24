//! How the files of a rule are joined: which one a path written in another means.

use crate::model::rule::Source;
use std::collections::BTreeMap;

/// How the files of the rule are joined.
pub(in crate::model) struct Links<'files> {
    pub(in crate::model) files: &'files [Source<'files>],
    numbers: BTreeMap<&'files str, usize>,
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
    pub(in crate::model) fn new(files: &'files [Source<'files>]) -> Self {
        Self { files, numbers: files.iter().enumerate().map(|(number, source)| (source.path, number)).collect() }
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
