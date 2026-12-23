//! `--same-names`, `--same-logic`, `--same-code`: reads two versions and compares their files.

use crate::model::error::Error;
use crate::model::logic::{self, Renamed};
use crate::model::proof::{Deviation, Proof, admitted_names, same_code, same_names};
use crate::service::configuration::ignored_by;
use crate::service::files::read_text_if_present;
use crate::service::git::Repository;
use crate::service::tools::Compiler;
use crate::service::versions::Version;
use std::collections::BTreeSet;
use std::path::Path;

/// The names that may be merged, relative to the root.
const ADMITTED: &str = ".pleamar-lint/admitted-names.txt";

/// What a proof found.
#[derive(Debug, Clone)]
pub struct Proven {
    /// What differs, by file.
    pub deviations: Vec<Deviation>,
    /// Files compared.
    pub files: usize,
}

impl Proven {
    /// Whether nothing prevents the proof.
    #[must_use]
    pub fn holds(&self) -> bool {
        !self.deviations.iter().any(|deviation| deviation.fails)
    }
}

/// How the two texts of a file are compared, with what each proof needs.
pub(super) enum Comparison {
    Names { admitted: BTreeSet<(String, String)> },
    Logic { compiler: Compiler, renamed: Renamed },
    Code,
}

impl Comparison {
    pub(super) fn new(proof: Proof, root: &Path) -> Result<Self, Error> {
        Ok(match proof {
            Proof::SameNames => Self::Names {
                admitted: admitted_names(&read_text_if_present(&root.join(ADMITTED))?.unwrap_or_default()),
            },
            Proof::SameLogic => {
                Self::Logic { compiler: Compiler::find().map_err(Error::Command)?, renamed: Renamed::default() }
            }
            Proof::SameCode => Self::Code,
        })
    }

    /// What differs in the file `path`.
    pub(super) fn compare(&mut self, path: &str, before: &str, after: &str) -> Result<Vec<Deviation>, Error> {
        Ok(match self {
            Self::Names { admitted } => same_names(path, before, after, admitted),
            Self::Logic { compiler, renamed } => {
                let listing = |source: &str| {
                    compiler.instructions(source).map_err(|message| Error::Command(format!("{path}: {message}")))
                };
                logic::compare(path, &listing(before)?, &listing(after)?, renamed)
            }
            Self::Code => same_code(path, before, after).into_iter().collect(),
        })
    }

    /// What differs over the whole project, once every file is compared.
    pub(super) fn conclude(&self) -> Vec<Deviation> {
        match self {
            Self::Logic { renamed, .. } => renamed.deviations(),
            Self::Names { .. } | Self::Code => Vec::new(),
        }
    }
}

/// Compares `base` with `after` (the working copy when absent).
///
/// # Errors
///
/// When a reference is unknown, a file cannot be read or the compiler is missing or fails:
/// nothing is then proven.
pub fn run(root: &Path, configuration: &Path, proof: Proof, base: &str, after: Option<&str>) -> Result<Proven, Error> {
    let ignored = ignored_by(configuration)?;
    let repository = Repository::open(root).map_err(Error::Command)?;
    for revision in [Some(base), after].into_iter().flatten() {
        repository.verify(revision).map_err(Error::Command)?;
    }
    let mut comparison = Comparison::new(proof, root)?;
    let old = Version { root, repository: &repository, revision: Some(base), ignored: &ignored };
    let new = Version { root, repository: &repository, revision: after, ignored: &ignored };
    let (old_files, new_files) = (old.files()?, new.files()?);
    let mut paths: BTreeSet<&String> = old_files.keys().chain(new_files.keys()).collect();
    let mut scripts = BTreeSet::new();
    if proof == Proof::SameCode {
        // Git tells the files that differ from the working copy; two references are compared below.
        let changed = after.is_none().then(|| repository.changed(base)).transpose().map_err(Error::Command)?;
        for &path in paths.iter().filter(|path| !proof.reads(path)) {
            let (before, now) = (old_files.get(path), new_files.get(path));
            // Equal contents cannot differ: no need to read them.
            let is_same = changed.as_ref().map_or_else(|| before == now, |changed| !changed.contains(path));
            if is_same {
                continue;
            }
            if (now.is_some() && new.starts_as_script(path)?) || (before.is_some() && old.starts_as_script(path)?) {
                scripts.insert(path);
            }
        }
    }
    paths.retain(|path| proof.reads(path) || scripts.contains(path));
    let mut proven = Proven { deviations: Vec::new(), files: paths.len() };
    for path in paths {
        let (Some(old_content), Some(new_content)) = (old_files.get(path), new_files.get(path)) else {
            let message = if old_files.contains_key(path) { "file removed" } else { "file added" };
            proven.deviations.push(Deviation::different(path, None, message.to_owned()));
            continue;
        };
        if old_content.is_some() && old_content == new_content {
            continue;
        }
        let (before, after) = (old.text(path)?, new.text(path)?);
        if before != after {
            proven.deviations.extend(comparison.compare(path, &before, &after)?);
        }
    }
    proven.deviations.extend(comparison.conclude());
    Ok(proven)
}
