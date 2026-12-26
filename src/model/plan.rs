//! The plan of `--plan`: what the rules in report mode found, one entry per fault, with the name to
//! change, the name proposed and how many files hold that name.

use crate::core::words::words;
use crate::model::finding::Finding;
use crate::model::rules::read_naming_message;
use std::collections::{BTreeMap, BTreeSet};

/// One fault of a rule in report mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanEntry {
    /// Rule that found it.
    pub rule: &'static str,
    /// File, relative to the project root.
    pub path: String,
    /// Line, from 1.
    pub line: usize,
    /// The name to change (the whole message when the rule gave no name).
    pub name: String,
    /// The name proposed, when the conversion is sure.
    pub proposed: Option<String>,
    /// How many files hold the name.
    pub files: usize,
}

/// Which files hold which names: the identifiers of each text, kept once.
#[derive(Debug, Default)]
pub struct Occurrences {
    texts: Vec<String>,
    files_of_word: BTreeMap<String, Vec<usize>>,
}

impl Occurrences {
    /// Remembers the content of one more file.
    pub fn add(&mut self, text: &str) {
        let file = self.texts.len();
        for word in words(text).collect::<BTreeSet<_>>() {
            match self.files_of_word.get_mut(word) {
                Some(files) => files.push(file),
                None => {
                    self.files_of_word.insert(word.to_owned(), vec![file]);
                }
            }
        }
        self.texts.push(text.to_owned());
    }

    /// How many files hold `name`, as a whole word; a dotted name (`panel.x`) must be written whole.
    #[must_use]
    pub fn files_with(&self, name: &str) -> usize {
        let first = name.split('.').next().unwrap_or(name);
        let Some(files) = self.files_of_word.get(first) else { return 0 };
        if first == name {
            return files.len();
        }
        files.iter().filter(|file| self.texts.get(**file).is_some_and(|text| holds_whole(text, name))).count()
    }
}

/// Whether `text` writes `name` between two characters that cannot be part of a name.
fn holds_whole(text: &str, name: &str) -> bool {
    let part_of_name = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '.';
    text.match_indices(name).any(|(start, _)| {
        let before = text.get(..start).and_then(|head| head.chars().next_back());
        let after = text.get(start + name.len()..).and_then(|tail| tail.chars().next());
        !before.is_some_and(part_of_name) && !after.is_some_and(part_of_name)
    })
}

/// The entries of `findings` (sorted by file, then line), counting the files that hold each name in `occurrences`.
#[must_use]
pub fn entries_of(findings: &[Finding], occurrences: &Occurrences) -> Vec<PlanEntry> {
    let mut counted: BTreeMap<String, usize> = BTreeMap::new();
    findings
        .iter()
        .map(|finding| {
            let (name, proposed) = read_naming_message(&finding.message).unwrap_or((finding.message.clone(), None));
            let files = *counted.entry(name.clone()).or_insert_with(|| occurrences.files_with(&name));
            PlanEntry { rule: finding.rule, path: finding.path.clone(), line: finding.line, name, proposed, files }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(path: &str, line: usize, message: &str) -> Finding {
        Finding {
            path: path.to_owned(),
            line,
            rule: "naming",
            message: message.to_owned(),
            source: String::new(),
            doubt: false,
            options: Vec::new(),
        }
    }

    #[test]
    fn entries_give_the_name_the_proposal_and_the_files_holding_it() {
        let mut occurrences = Occurrences::default();
        occurrences.add("let page_height = 1\n");
        occurrences.add("x: page_height\n");
        occurrences.add("let page_heights = 1\n");
        let findings = [
            finding("a.plm", 1, "name: `page_height` (proposed `pageHeight`)"),
            finding("b.plm", 2, "name: `page_heights`"),
            finding("c.plm", 3, "some other message"),
        ];
        let entries = entries_of(&findings, &occurrences);
        let summary: Vec<(&str, Option<&str>, usize)> =
            entries.iter().map(|entry| (entry.name.as_str(), entry.proposed.as_deref(), entry.files)).collect();
        assert_eq!(
            summary,
            [("page_height", Some("pageHeight"), 2), ("page_heights", None, 1), ("some other message", None, 0)]
        );
    }

    #[test]
    fn dotted_name_counts_only_files_that_write_it_whole() {
        let mut occurrences = Occurrences::default();
        occurrences.add("text net.dns = \"\"\n");
        occurrences.add("net.dns_extra\n");
        occurrences.add("net\n");
        assert_eq!(occurrences.files_with("net.dns"), 1);
    }
}
