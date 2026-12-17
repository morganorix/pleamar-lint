//! What is remembered between runs, under git's data folder: clean results and the last run.
//! Every write goes through a temporary file then a rename, so that two runs cannot mix.
//! The cache only saves time: a failed write is ignored.

use std::fs;
use std::path::{Path, PathBuf};

/// Clean results kept: each changed content adds one, and none is removed one by one.
const CLEAN_LIMIT: usize = 10_000;

/// The remembered state of one worktree.
#[derive(Debug, Clone)]
pub struct Cache {
    folder: PathBuf,
}

/// What the last run left.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LastRun {
    /// Fingerprint of the binary.
    pub binary: String,
    /// Fingerprint of the configuration.
    pub configuration: String,
    /// `(rule, file)` of each finding.
    pub failures: Vec<(String, String)>,
}

impl Cache {
    /// The cache of the repository whose data folder is `data_folder`.
    #[must_use]
    pub fn new(data_folder: &Path) -> Self {
        Self { folder: data_folder.join("pleamar-lint") }
    }

    /// Whether the result of `key` was clean.
    #[must_use]
    pub fn is_clean(&self, key: &str) -> bool {
        self.folder.join("clean").join(key).is_file()
    }

    /// Remembers that the result of `key` is clean.
    pub fn remember_clean(&self, key: &str) {
        write(&self.folder.join("clean"), key, "");
    }

    /// The last run, if one was recorded.
    #[must_use]
    pub fn last_run(&self) -> Option<LastRun> {
        let text = fs::read_to_string(self.folder.join("last-run")).ok()?;
        let mut last = LastRun::default();
        for line in text.lines() {
            match line.split_once(' ') {
                Some(("binary", value)) => value.clone_into(&mut last.binary),
                Some(("configuration", value)) => value.clone_into(&mut last.configuration),
                Some(("failed", value)) => {
                    let (rule, path) = value.split_once(' ')?;
                    last.failures.push((rule.to_owned(), path.to_owned()));
                }
                _ => return None,
            }
        }
        Some(last)
    }

    /// Records `last` as the last run. Forgets the clean results once they pile up.
    pub fn record(&self, last: &LastRun) {
        let clean = self.folder.join("clean");
        if fs::read_dir(&clean).is_ok_and(|entries| entries.count() > CLEAN_LIMIT) {
            // Only costs one complete check.
            let _ = fs::remove_dir_all(&clean);
        }
        let mut text = format!("binary {}\nconfiguration {}\n", last.binary, last.configuration);
        for (rule, path) in &last.failures {
            text.extend(["failed ", rule, " ", path, "\n"]);
        }
        write(&self.folder, "last-run", &text);
    }
}

fn write(folder: &Path, name: &str, text: &str) {
    let temporary = folder.join(format!("{name}.{}.temporary", std::process::id()));
    let written = fs::create_dir_all(folder).and_then(|()| fs::write(&temporary, text));
    if written.and_then(|()| fs::rename(&temporary, folder.join(name))).is_err() {
        // Nothing to do: the next run checks again.
        let _ = fs::remove_file(&temporary);
    }
}
