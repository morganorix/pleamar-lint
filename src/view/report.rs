//! Lines printed for a report or an error.

use crate::model::finding::Report;
use crate::model::scope::Summary;
use std::fmt::Display;

/// Lines of `report`: `pleamar-lint: ok (N files, M rules)` when clean; otherwise one
/// `path:line: rule: message` line per finding, then `pleamar-lint: N findings (M rules)`.
#[must_use]
pub fn report_lines(report: &Report) -> Vec<String> {
    let mut rules = counted(report.rule_count, "rule");
    if report.baselined > 0 {
        rules = format!("{rules}, {} baselined", report.baselined);
    }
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

/// The line printed after `--write-baseline`.
#[must_use]
pub fn written_line(added: usize, removed: usize, total: usize) -> String {
    let entries = if total == 1 { "1 entry".to_owned() } else { format!("{total} entries") };
    format!("pleamar-lint: baseline written ({added} added, {removed} removed, {entries})")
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
        let report = Report { findings: Vec::new(), file_count: 12, rule_count: 3, baselined: 0 };
        assert_eq!(report_lines(&report), ["pleamar-lint: ok (12 files, 3 rules)"]);
    }

    #[test]
    fn baselined_findings_are_counted_when_there_are_some() {
        let report = Report { findings: Vec::new(), file_count: 12, rule_count: 3, baselined: 2 };
        assert_eq!(report_lines(&report), ["pleamar-lint: ok (12 files, 3 rules, 2 baselined)"]);
        assert_eq!(written_line(1, 0, 1), "pleamar-lint: baseline written (1 added, 0 removed, 1 entry)");
        assert_eq!(written_line(2, 1, 3), "pleamar-lint: baseline written (2 added, 1 removed, 3 entries)");
    }

    #[test]
    fn findings_are_one_line_each_then_a_summary() {
        let finding = Finding {
            path: "a.sh".to_owned(),
            line: 4,
            rule: "whitespace",
            message: "tab character".to_owned(),
            source: "a\tb".to_owned(),
        };
        let report = Report { findings: vec![finding], file_count: 1, rule_count: 1, baselined: 0 };
        assert_eq!(report_lines(&report), ["a.sh:4: whitespace: tab character", "pleamar-lint: 1 finding (1 rule)"]);
    }
}
