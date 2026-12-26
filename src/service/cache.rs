//! What is remembered between runs, under git's data folder: the results of the rules, what
//! `--structure` answered, and the last run.
//! Every write goes through a temporary file then a rename, so that two runs cannot mix.
//! The cache only saves time: a failed write is ignored.

use crate::core::fingerprint::fingerprint;
use crate::model::exception;
use crate::model::finding::Finding;
use crate::model::syntax;
use crate::model::tool::ToolOutput;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The folder of the results of the rules: its name is of the time when only those without a fault were kept.
const RESULTS: &str = "clean";

/// Results kept: each changed content adds one, and none is removed one by one.
const RESULT_LIMIT: usize = 10_000;

/// Files of definitions kept: each changed scene adds one.
const DEFINITIONS_LIMIT: usize = 50;

/// Answers of `--structure` kept: each changed project adds one for each form.
const STRUCTURE_LIMIT: usize = 50;

/// What rules found, and what they asked of the disk to find it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptResult {
    /// The findings, faults and doubts.
    pub findings: Vec<Finding>,
    /// Each path asked about besides the files read, and whether it was a file.
    pub asked: BTreeMap<String, bool>,
}

/// A [`KeptResult`], as it is written.
#[derive(Debug, Serialize, Deserialize)]
struct WrittenResult {
    asked: BTreeMap<String, bool>,
    findings: Vec<WrittenFinding>,
}

/// One finding, as it is written.
#[derive(Debug, Serialize, Deserialize)]
struct WrittenFinding {
    path: String,
    line: usize,
    rule: String,
    message: String,
    source: String,
    doubt: bool,
    #[serde(default)]
    options: Vec<String>,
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

    /// The result of `key`, made by some of `rules`. `None` when nothing was kept or what was kept cannot
    /// be read back whole: the rules must look again.
    #[must_use]
    pub fn result(&self, key: &str, rules: &[&'static str]) -> Option<KeptResult> {
        let body = self.checked(RESULTS, key)?;
        if body.is_empty() {
            return Some(KeptResult::default());
        }
        let written: WrittenResult = toml::from_str(&body).ok()?;
        let read = |one: WrittenFinding| {
            let mut names = rules.iter().copied().chain([exception::RULE, syntax::RULE]);
            let rule = names.find(|rule| *rule == one.rule)?;
            let WrittenFinding { path, line, message, source, doubt, options, .. } = one;
            Some(Finding { path, line, rule, message, source, doubt, options })
        };
        let findings = written.findings.into_iter().map(read).collect::<Option<_>>()?;
        Some(KeptResult { findings, asked: written.asked })
    }

    /// Remembers `result` as the one of `key`.
    pub fn remember(&self, key: &str, result: &KeptResult) {
        let write = |finding: &Finding| WrittenFinding {
            path: finding.path.clone(),
            line: finding.line,
            rule: finding.rule.to_owned(),
            message: finding.message.clone(),
            source: finding.source.clone(),
            doubt: finding.doubt,
            options: finding.options.clone(),
        };
        let body = if *result == KeptResult::default() {
            String::new()
        } else {
            let findings = result.findings.iter().map(write).collect();
            let Ok(body) = toml::to_string(&WrittenResult { asked: result.asked.clone(), findings }) else {
                // Nothing to do: the next run checks again.
                return;
            };
            body
        };
        self.keep(RESULTS, key, &body);
    }

    /// What a tool said for `key`, even when it found faults; `None` when nothing was kept or what was
    /// kept cannot be read back whole.
    #[must_use]
    pub fn output(&self, key: &str) -> Option<ToolOutput> {
        let body = self.checked("output", key)?;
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
        self.keep("output", key, &body);
    }

    /// What `--structure` printed for `key`, line by line; `None` when nothing was kept or what was kept
    /// cannot be read back whole.
    #[must_use]
    pub fn structure(&self, key: &str) -> Option<Vec<String>> {
        Some(self.checked("structure", key)?.split_terminator('\n').map(str::to_owned).collect())
    }

    /// Keeps `lines` as what `--structure` printed for `key`. Forgets all once they pile up: it is
    /// done here because a project that only asks for its structure never records a run.
    pub fn remember_structure(&self, key: &str, lines: &[String]) {
        self.forget_beyond(STRUCTURE_LIMIT, "structure");
        let body: String = lines.iter().flat_map(|line| [line.as_str(), "\n"]).collect();
        self.keep("structure", key, &body);
    }

    /// The text kept in `folder` for `key`; `None` when nothing was kept or it is not whole.
    fn checked(&self, folder: &str, key: &str) -> Option<String> {
        let text = fs::read_to_string(self.folder.join(folder).join(key)).ok()?;
        let (checksum, body) = text.split_once('\n')?;
        (checksum == fingerprint(body.as_bytes())).then(|| body.to_owned())
    }

    /// Keeps `body` in `folder` for `key`, under the checksum that [`Self::checked`] asks for.
    fn keep(&self, folder: &str, key: &str, body: &str) {
        write(&self.folder.join(folder), key, &format!("{}\n{body}", fingerprint(body.as_bytes())));
    }

    /// Empties `folder` once it holds more than `limit` entries: it only costs doing the work again.
    fn forget_beyond(&self, limit: usize, folder: &str) {
        let folder = self.folder.join(folder);
        if fs::read_dir(&folder).is_ok_and(|entries| entries.count() > limit) {
            let _ = fs::remove_dir_all(&folder);
        }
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

    /// Records `last` as the last run. Forgets the results once they pile up.
    pub fn record(&self, last: &LastRun) {
        for (folder, limit) in [
            (RESULTS, RESULT_LIMIT),
            ("output", RESULT_LIMIT),
            ("definitions", DEFINITIONS_LIMIT),
            ("programs", DEFINITIONS_LIMIT),
        ] {
            self.forget_beyond(limit, folder);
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
