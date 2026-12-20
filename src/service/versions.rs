//! A version of the project: a git reference, or the working copy with its untracked files.

use crate::model::error::Error;
use crate::service::files::{is_plain_file, is_present, read_bytes};
use crate::service::git::Repository;
use std::collections::BTreeMap;
use std::path::Path;

/// Folders of working notes, never read nor written.
const SKIPPED: [&str; 3] = [".git", ".tache", ".claude"];

/// Whether `path` is out of every folder of working notes.
#[must_use]
pub fn is_project_path(path: &str) -> bool {
    !path.split('/').any(|part| SKIPPED.contains(&part))
}

/// One version of the project at `root`.
#[derive(Debug, Clone, Copy)]
pub struct Version<'run> {
    /// Project root.
    pub root: &'run Path,
    /// Its repository.
    pub repository: &'run Repository,
    /// Git reference; the working copy when absent.
    pub revision: Option<&'run str>,
}

impl Version<'_> {
    /// Its files, each with the identifier of its content when git gives one.
    ///
    /// # Errors
    ///
    /// [`Error::Command`] when git refuses.
    pub fn files(&self) -> Result<BTreeMap<String, Option<String>>, Error> {
        let mut files: BTreeMap<String, Option<String>> = if let Some(revision) = self.revision {
            let tree = self.repository.tree(revision).map_err(Error::Command)?;
            tree.into_iter().map(|(path, content)| (path, Some(content))).collect()
        } else {
            let listed = self.repository.files().map_err(Error::Command)?;
            // A deleted file is still listed; a folder here is a submodule.
            let mut present = BTreeMap::new();
            for path in listed {
                if is_present(&self.root.join(&path))? {
                    present.insert(path, None);
                }
            }
            present
        };
        files.retain(|path, _| is_project_path(path));
        Ok(files)
    }

    /// The text of one of its files; of a symbolic link, the path it names, as git keeps it.
    ///
    /// # Errors
    ///
    /// [`Error::Read`] or [`Error::Command`] when it cannot be read exactly.
    pub fn text(&self, path: &str) -> Result<String, Error> {
        if let Some(revision) = self.revision {
            return self.repository.text_in(revision, path).map_err(Error::Command);
        }
        let file = self.root.join(path);
        if !is_plain_file(self.root, path)?
            && let Ok(target) = std::fs::read_link(&file)
        {
            return Ok(target.to_string_lossy().into_owned());
        }
        String::from_utf8(read_bytes(&file)?).map_err(|_| Error::Command(format!("`{path}` is not UTF-8")))
    }
}
