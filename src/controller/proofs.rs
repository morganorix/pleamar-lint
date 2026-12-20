//! `--same-names`, `--same-logic`, `--same-code`: reads two versions and compares their files.

use crate::model::error::Error;
use crate::model::logic::{self, Renamed};
use crate::model::proof::{Deviation, Proof, admitted_names, same_code, same_names};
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

/// Compares `base` with `after` (the working copy when absent).
///
/// # Errors
///
/// When a reference is unknown, a file cannot be read or the compiler is missing or fails:
/// nothing is then proven.
pub fn run(root: &Path, proof: Proof, base: &str, after: Option<&str>) -> Result<Proven, Error> {
    let repository = Repository::open(root).map_err(Error::Command)?;
    for revision in [Some(base), after].into_iter().flatten() {
        repository.verify(revision).map_err(Error::Command)?;
    }
    let compiler = (proof == Proof::SameLogic).then(Compiler::find).transpose().map_err(Error::Command)?;
    let admitted = admitted_names(&read_text_if_present(&root.join(ADMITTED))?.unwrap_or_default());
    let old = Version { root, repository: &repository, revision: Some(base) };
    let new = Version { root, repository: &repository, revision: after };
    let (old_files, new_files) = (old.files()?, new.files()?);
    let paths: BTreeSet<&String> = old_files.keys().chain(new_files.keys()).filter(|path| proof.reads(path)).collect();
    let mut renamed = Renamed::default();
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
        if before == after {
            continue;
        }
        match (proof, &compiler) {
            (Proof::SameNames, _) => proven.deviations.extend(same_names(path, &before, &after, &admitted)),
            (Proof::SameCode, _) => proven.deviations.extend(same_code(path, &before, &after)),
            (Proof::SameLogic, Some(compiler)) => {
                let listing = |source: &str| {
                    compiler.instructions(source).map_err(|message| Error::Command(format!("{path}: {message}")))
                };
                let (before, after) = (listing(&before)?, listing(&after)?);
                proven.deviations.extend(logic::compare(path, &before, &after, &mut renamed));
            }
            // Found above for this proof.
            (Proof::SameLogic, None) => return Err(Error::Command("no compiler".to_owned())),
        }
    }
    proven.deviations.extend(renamed.deviations());
    Ok(proven)
}
