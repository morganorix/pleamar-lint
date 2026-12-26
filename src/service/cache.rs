//! What is remembered between runs, under git's data folder: results without a fault, with their
//! doubts, what `--structure` answered, and the last run.
//! Every write goes through a temporary file then a rename, so that two runs cannot mix.
//! The cache only saves time: a failed write is ignored.

use crate::core::fingerprint::fingerprint;
use crate::model::finding::Finding;
use crate::model::tool::ToolOutput;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Clean results kept: each changed content adds one, and none is removed one by one.
const CLEAN_LIMIT: usize = 10_000;

/// Files of definitions kept: each changed scene adds one.
const DEFINITIONS_LIMIT: usize = 50;

/// Answers of `--structure` kept: each changed project adds one for each form.
const STRUCTURE_LIMIT: usize = 50;

/// The doubts of a result without a fault, as they are written.
#[derive(Debug, Default, Serialize, Deserialize)]
struct KeptDoubts {
    doubts: Vec<KeptDoubt>,
}

/// One doubt, as it is written.
#[derive(Debug, Serialize, Deserialize)]
struct KeptDoubt {
    path: String,
    line: usize,
    rule: String,
    message: String,
    source: String,
}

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

    /// The doubts of the result of `key`, which had no fault, made by some of `rules`. `None` when nothing
    /// was kept or what was kept cannot be read back whole: the rules must look again.
    #[must_use]
    pub fn doubts(&self, key: &str, rules: &[&'static str]) -> Option<Vec<Finding>> {
        let text = fs::read_to_string(self.folder.join("clean").join(key)).ok()?;
        let (checksum, body) = text.split_once('\n')?;
        if checksum != fingerprint(body.as_bytes()) {
            return None;
        }
        if body.is_empty() {
            return Some(Vec::new());
        }
        let kept: KeptDoubts = toml::from_str(body).ok()?;
        let read = |one: KeptDoubt| {
            let rule = rules.iter().copied().find(|rule| *rule == one.rule)?;
            let KeptDoubt { path, line, message, source, .. } = one;
            Some(Finding { path, line, rule, message, source, doubt: true })
        };
        kept.doubts.into_iter().map(read).collect()
    }

    /// Remembers the result of `key` when `findings` holds no fault: the doubts are kept to be shown again.
    pub fn remember_faultless(&self, key: &str, findings: &[Finding]) {
        if findings.iter().any(|finding| !finding.doubt) {
            return;
        }
        let kept = |finding: &Finding| KeptDoubt {
            path: finding.path.clone(),
            line: finding.line,
            rule: finding.rule.to_owned(),
            message: finding.message.clone(),
            source: finding.source.clone(),
        };
        let body = if findings.is_empty() {
            String::new()
        } else {
            let Ok(body) = toml::to_string(&KeptDoubts { doubts: findings.iter().map(kept).collect() }) else {
                // Nothing to do: the next run checks again.
                return;
            };
            body
        };
        write(&self.folder.join("clean"), key, &format!("{}\n{body}", fingerprint(body.as_bytes())));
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

    /// What `--structure` printed for `key`, line by line; `None` when nothing was kept or what was kept
    /// cannot be read back whole.
    #[must_use]
    pub fn structure(&self, key: &str) -> Option<Vec<String>> {
        let text = fs::read_to_string(self.folder.join("structure").join(key)).ok()?;
        let (checksum, body) = text.split_once('\n')?;
        (checksum == fingerprint(body.as_bytes())).then(|| body.split_terminator('\n').map(str::to_owned).collect())
    }

    /// Keeps `lines` as what `--structure` printed for `key`. Forgets all once they pile up: it is
    /// done here because a project that only asks for its structure never records a run.
    pub fn remember_structure(&self, key: &str, lines: &[String]) {
        let folder = self.folder.join("structure");
        if fs::read_dir(&folder).is_ok_and(|entries| entries.count() >= STRUCTURE_LIMIT) {
            // Only costs one complete answer.
            let _ = fs::remove_dir_all(&folder);
        }
        let body: String = lines.iter().flat_map(|line| [line.as_str(), "\n"]).collect();
        write(&folder, key, &format!("{}\n{body}", fingerprint(body.as_bytes())));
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

    /// Keeps `text` as the definitions made for `key`; the file when it could be written.
    #[must_use]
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

/// Two rules may write the same entry at once: each write has a temporary file of its own.
fn write(folder: &Path, name: &str, text: &str) {
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    let number = WRITES.fetch_add(1, Ordering::Relaxed);
    let temporary = folder.join(format!("{name}.{}.{number}.temporary", std::process::id()));
    let written = fs::create_dir_all(folder).and_then(|()| fs::write(&temporary, text));
    if written.and_then(|()| fs::rename(&temporary, folder.join(name))).is_err() {
        // Nothing to do: the next run checks again.
        let _ = fs::remove_file(&temporary);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_of_the_same_entry_at_once_leave_one_whole_text() {
        let folder = std::env::temp_dir().join(format!("pleamar-lint-cache-{}", std::process::id()));
        let texts: Vec<String> = ('a'..='h').map(|letter| letter.to_string().repeat(100_000)).collect();
        std::thread::scope(|threads| {
            for text in &texts {
                threads.spawn(|| {
                    for _ in 0..50 {
                        write(&folder, "entry", text);
                        let read = fs::read_to_string(folder.join("entry")).unwrap();
                        assert!(texts.contains(&read), "{} bytes of a mixed text", read.len());
                    }
                });
            }
        });
        let left: Vec<_> = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        fs::remove_dir_all(&folder).unwrap();
        assert_eq!(left, ["entry"]);
    }
}
