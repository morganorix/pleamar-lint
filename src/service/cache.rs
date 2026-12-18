//! What is remembered between runs, under git's data folder: clean results and the last run.
//! Every write goes through a temporary file then a rename, so that two runs cannot mix.
//! The cache only saves time: a failed write is ignored.

use crate::core::fingerprint::fingerprint;
use crate::model::tool::ToolOutput;
use std::fs;
use std::path::{Path, PathBuf};

/// Clean results kept: each changed content adds one, and none is removed one by one.
const CLEAN_LIMIT: usize = 10_000;

/// Files of definitions kept: each changed scene adds one.
const DEFINITIONS_LIMIT: usize = 50;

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

    /// What a tool said for `key`, even when it found faults; `None` when nothing was kept or what was
    /// kept cannot be read back whole.
    #[must_use]
    pub fn output(&self, key: &str) -> Option<ToolOutput> {
        let text = fs::read_to_string(self.folder.join("output").join(key)).ok()?;
        let (checksum, body) = text.split_once('\n')?;
        if checksum != fingerprint(body.as_bytes()) {
            return None;
        }
        let (code, rest) = body.split_once('\n')?;
        let (length, texts) = rest.split_once('\n')?;
        let (stdout, stderr) = texts.split_at_checked(length.parse().ok()?)?;
        let code = match code {
            "none" => None,
            number => Some(number.parse().ok()?),
        };
        Some(ToolOutput { code, stdout: stdout.to_owned(), stderr: stderr.to_owned() })
    }

    /// Remembers what a tool said for `key`.
    pub fn remember_output(&self, key: &str, output: &ToolOutput) {
        let code = output.code.map_or_else(|| "none".to_owned(), |code| code.to_string());
        let body = format!("{code}\n{}\n{}{}", output.stdout.len(), output.stdout, output.stderr);
        write(&self.folder.join("output"), key, &format!("{}\n{body}", fingerprint(body.as_bytes())));
    }

    /// The fingerprint kept for the program whose state is `stamp`; `None` when it is not 64 hexadecimal characters.
    #[must_use]
    pub fn program_fingerprint(&self, stamp: &str) -> Option<String> {
        let text = fs::read_to_string(self.folder.join("programs").join(fingerprint(stamp.as_bytes()))).ok()?;
        let found = text.trim_end();
        (found.len() == 64 && found.chars().all(|character| character.is_ascii_hexdigit())).then(|| found.to_owned())
    }

    /// Keeps `found` as the fingerprint of the program whose state is `stamp`.
    pub fn remember_program_fingerprint(&self, stamp: &str, found: &str) {
        write(&self.folder.join("programs"), &fingerprint(stamp.as_bytes()), found);
    }

    /// The file of definitions made for `key`, if it is there.
    #[must_use]
    pub fn definitions(&self, key: &str) -> Option<PathBuf> {
        let path = self.folder.join("definitions").join(format!("{key}.d.luau"));
        fs::metadata(&path).ok().filter(|found| found.len() > 0).map(|_| path)
    }

    #[must_use]
    /// Keeps `text` as the definitions made for `key`; the file when it could be written.
    pub fn remember_definitions(&self, key: &str, text: &str) -> Option<PathBuf> {
        write(&self.folder.join("definitions"), &format!("{key}.d.luau"), text);
        self.definitions(key)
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
        for (folder, limit) in [
            (clean, CLEAN_LIMIT),
            (self.folder.join("output"), CLEAN_LIMIT),
            (self.folder.join("definitions"), DEFINITIONS_LIMIT),
            (self.folder.join("programs"), DEFINITIONS_LIMIT),
        ] {
            if fs::read_dir(&folder).is_ok_and(|entries| entries.count() > limit) {
                // Only costs one complete check.
                let _ = fs::remove_dir_all(&folder);
            }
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
