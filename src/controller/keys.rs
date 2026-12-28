//! What the kept result of a file, or of a rule comparing several files, depends on: its key in the cache.
//! A part left out of a key is a stale result shown as true: `tests/cache_settings.rs` changes them one by one.

use crate::core::fingerprint::{Fingerprints, fingerprint, joined};
use crate::model::installed::Installed;
use crate::model::rules::ActiveRule;
use crate::model::source::Source;
use std::collections::BTreeMap;

/// The keys of the results of one run.
pub(super) struct Keys<'run> {
    /// Fingerprint of the program, of the names of all the rules, which an exception may give, and of the folders
    /// that take another place once installed.
    common: String,
    /// Fingerprint of each rule: its settings, and what it declares reading besides its files.
    rules: BTreeMap<&'static str, String>,
    /// The reference files of the rules.
    references: &'run [Source<'run>],
    /// The fingerprints of the texts of the run.
    fingerprints: &'run Fingerprints<'run>,
}

impl<'run> Keys<'run> {
    /// Those of a run of `rules` by the program whose fingerprint is `program`, in a project where `known_rules`
    /// are configured and where some folders take another place once `installed`.
    pub(super) fn new(
        program: &str,
        known_rules: &[&str],
        installed: &Installed,
        rules: &[ActiveRule],
        references: &'run [Source<'run>],
        fingerprints: &'run Fingerprints<'run>,
    ) -> Self {
        let mut common: Vec<String> =
            std::iter::once(&program).chain(known_rules).map(|&part| part.to_owned()).collect();
        common.push("installed".to_owned());
        common.extend(installed.settings());
        Self {
            common: fingerprint(joined(&common).as_bytes()),
            rules: rules.iter().map(|rule| (rule.name(), fingerprint_of(rule))).collect(),
            references,
            fingerprints,
        }
    }

    /// The key of what those of `rules` that check one file find in `text`, read at `path`. They are part of it:
    /// in another scope, others may read the file.
    pub(super) fn of_file(&self, path: &str, text: &str, rules: &[ActiveRule]) -> String {
        let mut parts = vec!["one file".to_owned(), self.common.clone()];
        parts.extend([path.to_owned(), self.fingerprints.of(path, text)]);
        for rule in rules.iter().filter(|rule| !rule.rule().several_files()) {
            self.add(rule, &mut parts);
        }
        fingerprint(joined(&parts).as_bytes())
    }

    /// The key of what `rule`, comparing several files, finds in `files`. `None` when it does not declare its
    /// inputs: it is not cached.
    pub(super) fn of_rule(&self, rule: &ActiveRule, files: &[Source<'_>]) -> Option<String> {
        rule.rule().cache_inputs()?;
        let mut parts = vec!["several files".to_owned(), self.common.clone()];
        self.add(rule, &mut parts);
        for source in files {
            parts.extend([source.path.to_owned(), self.fingerprints.of(source.path, source.text)]);
        }
        Some(fingerprint(joined(&parts).as_bytes()))
    }

    /// Adds `rule` and its own reference files to `parts`.
    fn add(&self, rule: &ActiveRule, parts: &mut Vec<String>) {
        parts.push(rule.name().to_owned());
        parts.extend(self.rules.get(rule.name()).cloned());
        for source in self.references.iter().filter(|source| rule.refers_to(source.path)) {
            parts.extend([source.path.to_owned(), self.fingerprints.of(source.path, source.text)]);
        }
        parts.push("end of the rule".to_owned());
    }
}

/// The fingerprint of the settings of `rule` and of what it declares reading besides its files (`Rule::cache_inputs`).
fn fingerprint_of(rule: &ActiveRule) -> String {
    let mut parts = vec![rule.settings().to_owned()];
    parts.extend(rule.rule().cache_inputs().unwrap_or_default());
    fingerprint(joined(&parts).as_bytes())
}
