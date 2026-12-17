//! Lines printed for a report or an error.

use crate::model::error::Error;
use crate::model::finding::Report;

/// Lines of `report`: `pleamar-lint: ok (N files, M rules)` when clean; otherwise one
/// `path:line: rule: message` line per finding, then `pleamar-lint: N findings (M rules)`.
#[must_use]
pub fn report_lines(report: &Report) -> Vec<String> {
    let rules = counted(report.rule_count, "rule");
    if report.is_clean() {
        return vec![format!("pleamar-lint: ok ({}, {rules})", counted(report.file_count, "file"))];
    }
    let mut lines: Vec<String> = report
        .findings
        .iter()
        .map(|finding| format!("{}:{}: {}: {}", finding.path, finding.line, finding.rule, finding.message))
        .collect();
    lines.push(format!("pleamar-lint: {} ({rules})", counted(report.findings.len(), "finding")));
    lines
}

/// The single line printed for `error`.
#[must_use]
pub fn error_line(error: &Error) -> String {
    format!("pleamar-lint: error: {error}")
}

fn counted(count: usize, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::finding::Finding;

    #[test]
    fn clean_report_is_one_line() {
        let report = Report { findings: Vec::new(), file_count: 12, rule_count: 3 };
        assert_eq!(report_lines(&report), ["pleamar-lint: ok (12 files, 3 rules)"]);
    }

    #[test]
    fn findings_are_one_line_each_then_a_summary() {
        let finding =
            Finding { path: "a.sh".to_owned(), line: 4, rule: "whitespace", message: "tab character".to_owned() };
        let report = Report { findings: vec![finding], file_count: 1, rule_count: 1 };
        assert_eq!(report_lines(&report), ["a.sh:4: whitespace: tab character", "pleamar-lint: 1 finding (1 rule)"]);
    }
}
