//! `--format github`: workflow commands of GitHub Actions, one annotation per finding or group of
//! alike findings, the most serious level first, then the summary of the text output
//! (`docs/output.md`). The faults of rules in report mode are only counted.

use crate::model::arrangement::{Entry, Group, Section, arrange};
use crate::model::finding::Finding;
use crate::view::common::counted;
use crate::view::groups::{file_lines, group_heading};
use crate::view::output::{Check, CheckOutput, Printed};
use crate::view::report::summary_lines;

/// The longest message of an annotation, in UTF-16 units: the runner of GitHub Actions cuts the
/// rest without a word (`_maxIssueMessageLength` in `actions/runner`).
const LONGEST_MESSAGE: usize = 4096;

/// Annotations of GitHub.
#[derive(Debug)]
pub struct GithubOutput {
    /// From the current folder to the project root: empty, or ending with `/`.
    pub folder: String,
}

impl GithubOutput {
    /// One `command` annotation for each entry of `sections`.
    fn annotations<'a>(&'a self, command: &'a str, sections: &'a [Section<'_>]) -> impl Iterator<Item = String> + 'a {
        sections.iter().flat_map(|section| &section.entries).map(move |entry| match entry {
            Entry::One(one) => self.annotation(command, one, &one.message),
            Entry::Group(group) => self.annotation(command, group.first, &group_message(group, &self.folder)),
        })
    }

    fn annotation(&self, command: &str, finding: &Finding, message: &str) -> String {
        format!(
            "::{command} file={},line={},title={}::{}",
            property(&format!("{}{}", self.folder, finding.path)),
            finding.line,
            property(finding.rule),
            data(message),
        )
    }
}

impl CheckOutput for GithubOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        let report = check.report;
        let arranged = arrange(report, check.levels, check.detail);
        let mut output: Vec<String> = self.annotations("error", &arranged.faults).collect();
        output.extend(self.annotations("warning", &arranged.doubts));
        output.extend(check.errors.iter().map(|error| format!("::warning::{}", data(&error.to_string()))));
        output.extend(summary_lines(report, check.levels, check.summary, check.errors.is_empty()));
        Printed { output, errors: Vec::new() }
    }
}

/// The heading of `group`, then its lines by file with `folder` before each path, cut before the
/// range that would pass [`LONGEST_MESSAGE`].
fn group_message(group: &Group<'_>, folder: &str) -> String {
    let heading = group_heading(group);
    let listed = |room: usize| {
        let mut used = length(&heading);
        let (lines, shown) = file_lines(group, folder, |added| {
            used += length(added);
            used <= room
        });
        ([vec![heading.clone()], lines].concat().join("\n"), shown)
    };
    let total = group.files.iter().map(|file| file.places.len()).sum();
    let (whole, shown) = listed(LONGEST_MESSAGE);
    if shown == total {
        return whole;
    }
    let note = |places| format!("\n{} not shown", counted(places, "place"));
    let (mut message, shown) = listed(LONGEST_MESSAGE.saturating_sub(length(&note(total))));
    message.push_str(&note(total - shown));
    message
}

/// Length of `text` as the runner counts it.
fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The message of a workflow command.
fn data(text: &str) -> String {
    text.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A")
}

/// A property of a workflow command: its separators are escaped too.
fn property(text: &str) -> String {
    data(text).replace(':', "%3A").replace(',', "%2C")
}
