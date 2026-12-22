//! The baseline: faults noted once so that they stay quiet, in `.pleamar-lint/baseline.toml`.
//! A fault is recognised by its rule, its file and the text of its line, not by its line number:
//! moving a line changes nothing. Pure logic: the text of the file comes from outside.

use crate::model::finding::Finding;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// File of the baseline, relative to the project root.
pub const FILE: &str = ".pleamar-lint/baseline.toml";

/// Name given to the findings about the baseline itself (a stale entry).
pub const RULE: &str = "baseline";

const HEADER: &str = "# Faults noted by `pleamar-lint --write-baseline`: they stay quiet until they change.\n";

/// One noted fault.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Rule that finds the fault.
    pub rule: String,
    /// File, relative to the project root.
    pub file: String,
    /// Text of the faulty line without its edge spaces.
    pub line: String,
    /// How many identical faults the file has.
    pub count: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    entry: Vec<Entry>,
}

/// Why a baseline is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Line of the error in the file, when known.
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

/// The noted faults of a project, with the line of each one in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Baseline {
    entries: Vec<(Entry, usize)>,
}

/// What the baseline leaves of a list of findings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    /// Findings not noted, plus one per stale entry.
    pub findings: Vec<Finding>,
    /// Findings kept quiet.
    pub muted: usize,
}

impl Baseline {
    /// Reads the baseline from its TOML `text`.
    ///
    /// # Errors
    ///
    /// Malformed TOML, an unknown key, a wrong type or an entry whose `count` is 0.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let document: Document = toml::from_str(text).map_err(|error| ParseError {
            line: error.span().map(|span| line_at(text, span.start)),
            message: error.message().to_owned(),
        })?;
        let headers: Vec<usize> =
            text.lines().enumerate().filter(|(_, line)| is_entry_header(line)).map(|(index, _)| index + 1).collect();
        let inline = text
            .lines()
            .position(|line| {
                line.trim_start().strip_prefix("entry").is_some_and(|rest| rest.trim_start().starts_with('='))
            })
            .map(|index| index + 1);
        let mut entries = Vec::new();
        for (index, entry) in document.entry.into_iter().enumerate() {
            let line = headers.get(index).copied().or(inline).unwrap_or(1);
            if entry.count == 0 {
                return Err(ParseError { line: Some(line), message: "`count` must be at least 1".to_owned() });
            }
            entries.push((entry, line));
        }
        Ok(Self { entries })
    }

    /// The entries, in file order.
    #[must_use]
    pub fn entries(&self) -> Vec<Entry> {
        self.entries.iter().map(|(entry, _)| entry.clone()).collect()
    }

    /// Keeps quiet the noted findings of `findings` (sorted): for each entry, as many as its
    /// `count`, the first ones; the others stay. An entry that no longer matches all its noted
    /// faults is a stale finding, but only when `judged` holds its `(rule, file)`: the rule read
    /// the whole file in this run.
    #[must_use]
    pub fn apply(&self, findings: Vec<Finding>, judged: &BTreeSet<(String, String)>) -> Applied {
        let mut noted: BTreeMap<(&str, &str, &str), (usize, usize)> = BTreeMap::new();
        for (entry, line) in &self.entries {
            let slot = noted.entry((&entry.rule, &entry.file, &entry.line)).or_insert((0, *line));
            slot.0 += entry.count;
        }
        let mut seen: BTreeMap<(String, String, String), usize> = BTreeMap::new();
        let mut kept = Vec::new();
        let mut muted = 0;
        for finding in findings {
            let used = seen.entry((finding.rule.to_owned(), finding.path.clone(), finding.source.clone())).or_insert(0);
            let key = (finding.rule, finding.path.as_str(), finding.source.as_str());
            if noted.get(&key).is_some_and(|(count, _)| *used < *count) {
                *used += 1;
                muted += 1;
            } else {
                kept.push(finding);
            }
        }
        for ((rule, file, text), (count, line)) in &noted {
            let found = seen.get(&((*rule).to_owned(), (*file).to_owned(), (*text).to_owned())).copied().unwrap_or(0);
            if found < *count && judged.contains(&((*rule).to_owned(), (*file).to_owned())) {
                kept.push(Finding {
                    path: FILE.to_owned(),
                    line: *line,
                    rule: RULE,
                    message: format!("stale entry: rule `{rule}` finds {found} of {count} noted in `{file}`: `{text}`"),
                    source: String::new(),
                    doubt: false,
                });
            }
        }
        kept.sort();
        Applied { findings: kept, muted }
    }
}

/// The entries that note `findings`: one per rule, file and line text, in a stable order.
#[must_use]
pub fn entries_of(findings: &[Finding]) -> Vec<Entry> {
    let mut counts: BTreeMap<(&str, &str, &str), usize> = BTreeMap::new();
    for finding in findings.iter().filter(|finding| finding.rule != RULE) {
        *counts.entry((&finding.path, finding.rule, &finding.source)).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .map(|((file, rule, line), count)| Entry {
            rule: rule.to_owned(),
            file: file.to_owned(),
            line: line.to_owned(),
            count,
        })
        .collect()
}

/// `(added, removed)`: the entries of `new` that `old` lacks, and those of `old` that `new` lacks.
#[must_use]
pub fn changes(old: &[Entry], new: &[Entry]) -> (usize, usize) {
    let before: BTreeSet<&Entry> = old.iter().collect();
    let after: BTreeSet<&Entry> = new.iter().collect();
    (after.difference(&before).count(), before.difference(&after).count())
}

/// The TOML text of `entries`.
#[must_use]
pub fn render(entries: &[Entry]) -> String {
    let mut text = HEADER.to_owned();
    for entry in entries {
        text.extend([
            "\n[[entry]]\nrule = ",
            &quoted(&entry.rule),
            "\nfile = ",
            &quoted(&entry.file),
            "\nline = ",
            &quoted(&entry.line),
            "\ncount = ",
            &entry.count.to_string(),
            "\n",
        ]);
    }
    text
}

/// `text` as a TOML basic string.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\t' => out += "\\t",
            other if other.is_control() => out.extend(format!("\\u{:04X}", u32::from(other)).chars()),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn line_at(text: &str, offset: usize) -> usize {
    text.bytes().take(offset).filter(|byte| *byte == b'\n').count() + 1
}

/// Whether `line` opens an entry: `[[entry]]`, with a comment after it or not.
fn is_entry_header(line: &str) -> bool {
    line.trim()
        .strip_prefix("[[entry]]")
        .is_some_and(|rest| rest.trim().is_empty() || rest.trim_start().starts_with('#'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(rule: &'static str, line: usize, source: &str) -> Finding {
        Finding {
            path: "a.sh".to_owned(),
            line,
            rule,
            message: "m".to_owned(),
            source: source.to_owned(),
            doubt: false,
        }
    }

    fn entry(count: usize) -> String {
        format!("[[entry]]\nrule = \"whitespace\"\nfile = \"a.sh\"\nline = \"x \"\ncount = {count}\n")
    }

    fn judged() -> BTreeSet<(String, String)> {
        BTreeSet::from([("whitespace".to_owned(), "a.sh".to_owned())])
    }

    #[test]
    fn noted_fault_is_quiet_wherever_its_line_moves() {
        let baseline = Baseline::parse(&entry(1)).unwrap();
        let applied = baseline.apply(vec![finding("whitespace", 40, "x ")], &judged());
        assert_eq!((applied.findings, applied.muted), (Vec::new(), 1));
    }

    #[test]
    fn one_more_occurrence_or_another_fault_stays() {
        let baseline = Baseline::parse(&entry(1)).unwrap();
        let found =
            vec![finding("whitespace", 1, "x "), finding("whitespace", 2, "x "), finding("whitespace", 3, "y ")];
        let applied = baseline.apply(found, &judged());
        assert_eq!(applied.muted, 1);
        let lines: Vec<usize> = applied.findings.iter().map(|found| found.line).collect();
        assert_eq!(lines, [2, 3]);
    }

    #[test]
    fn entry_without_fault_is_stale_only_when_judged() {
        let baseline = Baseline::parse(&entry(2)).unwrap();
        let stale = baseline.apply(vec![finding("whitespace", 1, "x ")], &judged());
        assert_eq!((stale.findings.len(), stale.findings[0].rule, stale.findings[0].line), (1, RULE, 1));
        assert!(stale.findings[0].message.starts_with("stale entry"));
        let not_read = baseline.apply(Vec::new(), &BTreeSet::new());
        assert_eq!(not_read, Applied::default());
    }

    #[test]
    fn the_line_of_an_entry_is_found_with_a_comment_or_in_the_inline_form() {
        let commented = "# note\n[[entry]] # why\nrule = \"a\"\nfile = \"b\"\nline = \"c\"\ncount = 0\n";
        assert_eq!(Baseline::parse(commented).unwrap_err().line, Some(2));
        let inline = "\nentry = [{ rule = \"a\", file = \"b\", line = \"c\", count = 0 }]\n";
        assert_eq!(Baseline::parse(inline).unwrap_err().line, Some(2));
    }

    #[test]
    fn unknown_key_zero_count_and_bad_toml_are_refused() {
        assert!(
            Baseline::parse("[[entry]]\nrule = \"a\"\nfile = \"b\"\nline = \"c\"\ncount = 1\nextra = 1\n").is_err()
        );
        assert_eq!(Baseline::parse(&entry(0)).unwrap_err().line, Some(1));
        assert!(Baseline::parse("[[entry\n").is_err());
    }

    #[test]
    fn written_text_reads_back_and_counts_changes() {
        let found = vec![finding("whitespace", 1, "say \"hi\"\t\\"), finding("whitespace", 2, "say \"hi\"\t\\")];
        let entries = entries_of(&found);
        assert_eq!(entries.iter().map(|entry| entry.count).collect::<Vec<_>>(), [2]);
        let text = render(&entries);
        assert_eq!(Baseline::parse(&text).unwrap().entries(), entries);
        assert_eq!(changes(&entries, &[]), (0, 1));
        assert_eq!(changes(&[], &entries), (1, 0));
    }
}
