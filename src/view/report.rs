//! Lines printed for a report or an error.

use crate::model::finding::Report;
use crate::model::scope::Summary;
use std::fmt::Display;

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
pub fn error_line(error: &dyn Display) -> String {
    format!("pleamar-lint: error: {error}")
}

/// Lines of a run with its scope: a `scope: ...` line before the findings, or between the
/// parentheses of the single green line; nothing when everything was asked for.
#[must_use]
pub fn scoped_lines(report: &Report, summary: &Summary) -> Vec<String> {
    let mut lines = report_lines(report);
    let note = match summary {
        Summary::Asked => return lines,
        Summary::All(reason) => format!("scope: all ({reason})"),
        Summary::Targeted { changed, dependents, added } => {
            let total = counted(changed + dependents + added, "file");
            let extra = if *added == 0 { String::new() } else { format!(", {added} added") };
            format!("scope: {total} ({changed} changed, {}{extra})", counted(*dependents, "dependent"))
        }
    };
    match lines.first_mut() {
        Some(first) if report.is_clean() => {
            let open = first.strip_suffix(')').unwrap_or(first).to_owned();
            *first = format!("{open}; {note})");
        }
        _ => lines.insert(0, note),
    }
    lines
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
