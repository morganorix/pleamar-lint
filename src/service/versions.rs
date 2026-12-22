//! A version of the project: a git reference, or the working copy with its untracked files.

use crate::model::configuration::Ignored;
use crate::model::error::Error;
use crate::service::files::{is_plain_file, is_present, read_bytes, read_start};
use crate::service::git::Repository;
use std::collections::BTreeMap;
use std::path::Path;

/// One version of the project at `root`.
#[derive(Debug, Clone, Copy)]
pub struct Version<'run> {
    /// Project root.
    pub root: &'run Path,
    /// Its repository.
    pub repository: &'run Repository,
    /// Git reference; the working copy when absent.
    pub revision: Option<&'run str>,
    /// What is never read.
    pub ignored: &'run Ignored,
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
        files.retain(|path, _| !self.ignored.contains(path));
        Ok(files)
    }

    /// Whether one of its files starts with `#!`, whatever the rest holds.
    ///
    /// # Errors
    ///
    /// [`Error::Read`] or [`Error::Command`] when it cannot be read.
    pub fn starts_as_script(&self, path: &str) -> Result<bool, Error> {
        let content = if let Some(revision) = self.revision {
            self.repository.bytes_in(revision, path).map_err(Error::Command)?
        } else if is_plain_file(self.root, path)? {
            read_start(&self.root.join(path), 2)?
        } else {
            return Ok(false);
        };
        Ok(content.starts_with(b"#!"))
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
