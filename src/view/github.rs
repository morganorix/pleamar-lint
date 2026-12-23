//! `--format github`: workflow commands of GitHub Actions, then the summary line of the text
//! output (`docs/output.md`). The faults of rules in report mode are not annotated.

use crate::model::finding::Finding;
use crate::view::output::{Check, CheckOutput, Printed};
use crate::view::report::scoped_lines;

/// Annotations of GitHub.
#[derive(Debug)]
pub struct GithubOutput {
    /// From the current folder to the project root: empty, or ending with `/`.
    pub folder: String,
}

impl GithubOutput {
    fn annotation(&self, command: &str, finding: &Finding) -> String {
        format!(
            "::{command} file={},line={},title={}::{}",
            property(&format!("{}{}", self.folder, finding.path)),
            finding.line,
            property(finding.rule),
            data(&finding.message),
        )
    }
}

impl CheckOutput for GithubOutput {
    fn printed(&self, check: &Check<'_>) -> Printed {
        let report = check.report;
        let mut output: Vec<String> = report.findings.iter().map(|one| self.annotation("error", one)).collect();
        output.extend(report.doubts.iter().map(|one| self.annotation("warning", one)));
        output.extend(check.errors.iter().map(|error| format!("::warning::{}", data(&error.to_string()))));
        // Never a green line when a rule did not run.
        if check.errors.is_empty() || !report.is_clean() {
            let lines = scoped_lines(report, check.levels, check.summary);
            output.extend(lines.into_iter().find(|line| line.starts_with("pleamar-lint: ")));
        }
        Printed { output, errors: Vec::new() }
    }
}

/// The message of a workflow command.
fn data(text: &str) -> String {
    text.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A")
}

/// A property of a workflow command: its separators are escaped too.
fn property(text: &str) -> String {
    data(text).replace(':', "%3A").replace(',', "%2C")
}
