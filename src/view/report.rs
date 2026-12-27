//! Lines printed for a report or an error.

use crate::core::alignment::{Stretch, align};
use crate::model::arrangement::{Arrangement, Detail, Entry, arrange};
use crate::model::finding::{Finding, Report};
use crate::model::level::Levels;
use crate::model::plan::PlanEntry;
use crate::model::proof::{Deviation, Proof};
use crate::model::rename::Renaming;
use crate::model::scope::Summary;
use crate::view::common::counted;
use crate::view::groups::{group_lines, option_lines};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::iter;
use std::path::{Path, PathBuf};

/// The unified diff of each `(path, before, after)` of `changes`, three lines of context.
#[must_use]
pub fn diff_lines(changes: &[(String, String, String)]) -> Vec<String> {
    const CONTEXT: usize = 3;
    let mut shown = Vec::new();
    for (path, before, after) in changes {
        let old: Vec<&str> = before.split_inclusive('\n').collect();
        let new: Vec<&str> = after.split_inclusive('\n').collect();
        shown.extend([format!("--- a/{path}"), format!("+++ b/{path}")]);
        let stretches = align(&old, &new);
        // Changes closer than their contexts make one hunk.
        let mut hunks: Vec<Vec<&Stretch>> = Vec::new();
        let mut reached = 0;
        for stretch in stretches.iter().filter(|stretch| !stretch.equal) {
            match hunks.last_mut() {
                Some(hunk) if stretch.first.start <= reached + 2 * CONTEXT => hunk.push(stretch),
                _ => hunks.push(vec![stretch]),
            }
            reached = stretch.first.end;
        }
        for hunk in hunks {
            let (Some(first), Some(last)) = (hunk.first(), hunk.last()) else { continue };
            let lead = first.first.start.min(CONTEXT);
            let trail = (old.len() - last.first.end).min(CONTEXT);
            let header = |start: usize, end: usize| {
                let count = end + trail - (start - lead);
                format!("{},{count}", start - lead + usize::from(count > 0))
            };
            shown.push(format!(
                "@@ -{} +{} @@",
                header(first.first.start, last.first.end),
                header(first.second.start, last.second.end)
            ));
            let mut kept = first.first.start - lead;
            for stretch in hunk {
                shown.extend(marked(' ', old.get(kept..stretch.first.start)));
                shown.extend(marked('-', old.get(stretch.first.clone())));
                shown.extend(marked('+', new.get(stretch.second.clone())));
                kept = stretch.first.end;
            }
            shown.extend(marked(' ', old.get(kept..kept + trail)));
        }
    }
    shown
}

/// Each of `lines` behind `mark`, as `diff` writes them.
fn marked<'lines>(mark: char, lines: Option<&'lines [&str]>) -> impl Iterator<Item = String> + 'lines {
    lines.unwrap_or_default().iter().flat_map(move |line| {
        let whole = line.strip_suffix('\n');
        let ended = format!("{mark}{}", whole.unwrap_or(line));
        [Some(ended), whole.is_none().then(|| "\\ No newline at end of file".to_owned())].into_iter().flatten()
    })
}

/// One line per file that `--fix` left as it was.
#[must_use]
pub fn left_lines(left: &[(String, String)]) -> Vec<String> {
    left.iter().map(|(path, reason)| format!("pleamar-lint: not fixed: {path}: {reason}")).collect()
}

/// The line that counts what `--fix` corrected.
#[must_use]
pub fn fixed_line(faults: usize, files: usize, dry_run: bool) -> String {
    let dry = if dry_run { " (dry run, nothing written)" } else { "" };
    format!("pleamar-lint: fixed: {} in {}{dry}", counted(faults, "fault"), counted(files, "file"))
}

/// [`levelled_lines`] with no level known: every finding is medium.
#[must_use]
pub fn report_lines(report: &Report) -> Vec<String> {
    levelled_lines(report, &Levels::default())
}

/// Lines of `report`: `pleamar-lint: ok (N files, M rules)` when clean; otherwise, for each level
/// present, the most serious first, a `critical:` title then one `path:line: rule: message` line
/// per finding or group of alike findings ([`arrangement`](crate::model::arrangement)), and last
/// `pleamar-lint: N findings (2 critical, 1 low; M rules)`. Doubts come
/// after the findings, the most serious first, as `to verify (critical): path:line: rule: message`;
/// the last line counts them (`M rules, 3 to verify`) and the repeats written once.
#[must_use]
pub fn levelled_lines(report: &Report, levels: &Levels) -> Vec<String> {
    detailed_lines(report, levels, Detail::Grouped)
}

/// [`levelled_lines`], grouped or one line per finding as `detail` says.
fn detailed_lines(report: &Report, levels: &Levels, detail: Detail) -> Vec<String> {
    let arranged = arrange(report, levels, detail);
    let mut rules = counted(report.rule_count, "rule");
    if report.baselined > 0 {
        rules = format!("{rules}, {} baselined", report.baselined);
    }
    if !report.doubts.is_empty() {
        rules = format!("{rules}, {} to verify", report.doubts.len());
    }
    if arranged.repeated > 0 {
        rules = format!("{rules}, {}", repeats(arranged.repeated));
    }
    let mut lines: Vec<String> = Vec::new();
    let mut counts = Vec::new();
    for section in &arranged.faults {
        counts.push(format!("{} {}", section.count, section.level.name()));
        lines.push(format!("{}:", section.level.name()));
        lines.extend(section.entries.iter().flat_map(|entry| entry_lines(entry, "")));
    }
    lines.extend(asked_lines(&arranged));
    lines.extend(hidden_line(&arranged));
    if report.is_clean() {
        lines.push(format!("pleamar-lint: ok ({}, {rules})", counted(report.file_count, "file")));
    } else {
        let total = counted(report.findings.len(), "finding");
        lines.push(format!("pleamar-lint: {total} ({}; {rules})", counts.join(", ")));
    }
    lines.extend(reported_line(report));
    lines
}

/// Only the doubts of `report`, then how many repeats were written once.
fn detailed_doubt_lines(report: &Report, levels: &Levels, detail: Detail) -> Vec<String> {
    let arranged = arrange(report, levels, detail);
    let mut lines = asked_lines(&arranged);
    lines.extend(hidden_line(&arranged));
    if arranged.repeated > 0 {
        lines.push(format!("pleamar-lint: {}", repeats(arranged.repeated)));
    }
    lines
}

/// What the repeated findings come to.
fn repeats(count: usize) -> String {
    format!("{count} repeated written once")
}

fn asked_lines(arranged: &Arrangement<'_>) -> Vec<String> {
    arranged
        .doubts
        .iter()
        .flat_map(|section| {
            let before = format!("to verify ({}): ", section.level.name());
            section.entries.iter().flat_map(move |entry| entry_lines(entry, &before))
        })
        .collect()
}

/// The lines of `entry`, the first one behind `before`.
fn entry_lines(entry: &Entry<'_>, before: &str) -> Vec<String> {
    let mut lines = match entry {
        Entry::One(one) => {
            let told = format!("{}:{}: {}: {}", one.path, one.line, one.rule, one.message);
            iter::once(told).chain(option_lines(one)).collect()
        }
        Entry::Group(group) => group_lines(group),
    };
    if let Some(first) = lines.first_mut() {
        *first = format!("{before}{first}");
    }
    lines
}

/// Where to read the varying parts that the groups do not show, when there are some.
fn hidden_line(arranged: &Arrangement<'_>) -> Option<String> {
    let mut entries = arranged.faults.iter().chain(&arranged.doubts).flat_map(|section| &section.entries);
    entries
        .any(|entry| matches!(entry, Entry::Group(group) if group.hidden))
        .then(|| "pleamar-lint: other varying parts not shown: --each".to_owned())
}

/// The one line for every rule in report mode: `pleamar-lint: 42 in report (naming 30, abbreviation 12): --plan`;
/// the rules with the most faults first. None when they found nothing.
fn reported_line(report: &Report) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in &report.reported {
        *counts.entry(finding.rule).or_default() += 1;
    }
    let mut counts: Vec<(&str, usize)> = counts.into_iter().collect();
    counts.sort_by_key(|&(_, count)| std::cmp::Reverse(count));
    let rules: Vec<String> = counts.iter().map(|(rule, count)| format!("{rule} {count}")).collect();
    (!counts.is_empty())
        .then(|| format!("pleamar-lint: {} in report ({}): --plan", report.reported.len(), rules.join(", ")))
}

/// The refusals of a renaming, or what it replaced.
#[must_use]
pub fn rename_lines(renaming: &Renaming, dry_run: bool) -> Vec<String> {
    if !renaming.refusals.is_empty() {
        let mut lines = renaming.refusals.clone();
        lines.push(format!("pleamar-lint: {}, nothing written", counted(renaming.refusals.len(), "refusal")));
        return lines;
    }
    let note = if dry_run { " (dry run, nothing written)" } else { "" };
    let mut lines = Vec::new();
    if renaming.chained > 0 {
        let names = counted(renaming.chained, "name");
        lines.push(format!("pleamar-lint: warning: the map has {names} both old and new: do not run it twice"));
    }
    if !renaming.unread.is_empty() {
        let files = renaming.unread.join(", ");
        lines.push(format!("pleamar-lint: warning: not read, an old name is in: {files}"));
    }
    lines.push(format!(
        "pleamar-lint: {} in {}{note}",
        counted(renaming.replacements, "replacement"),
        counted(renaming.changed.len(), "file")
    ));
    lines
}

/// One `path:line: genre: message` line per deviation, then whether the proof holds.
#[must_use]
pub fn proof_lines(proof: Proof, deviations: &[Deviation], files: usize) -> Vec<String> {
    let mut lines: Vec<String> = deviations
        .iter()
        .map(|deviation| {
            let place = match (deviation.path.as_str(), deviation.line) {
                ("", _) => String::new(),
                (path, None) => format!("{path}: "),
                (path, Some(line)) => format!("{path}:{line}: "),
            };
            format!("{place}{}: {}", deviation.genre.name(), deviation.message)
        })
        .collect();
    let failing = deviations.iter().filter(|deviation| deviation.fails).count();
    let shown = deviations.len() - failing;
    let verdict = if failing == 0 { "proven" } else { "not proven" };
    lines.push(format!(
        "pleamar-lint: {} {verdict} ({}, {}, {shown} only shown)",
        proof.name(),
        counted(files, "file"),
        counted(failing, "deviation"),
    ));
    lines
}

/// The plan, in Markdown: a summary by rule, then the faults of each file.
#[must_use]
pub fn plan_lines(entries: &[PlanEntry], doubts: &[Finding]) -> Vec<String> {
    let mut lines = vec!["# Plan of the rules in report mode".to_owned(), String::new()];
    if entries.is_empty() {
        lines.push("No fault.".to_owned());
    } else {
        lines.extend(fault_tables(entries));
    }
    if !doubts.is_empty() {
        lines.extend([String::new(), "## To verify".to_owned(), String::new()]);
        lines.extend(doubts.iter().map(|one| format!("- {}:{}: {}: {}", one.path, one.line, one.rule, one.message)));
    }
    lines
}

/// The summary of `entries` by rule, then a table per file.
fn fault_tables(entries: &[PlanEntry]) -> Vec<String> {
    let mut by_rule: BTreeMap<&str, (usize, BTreeSet<&str>)> = BTreeMap::new();
    for entry in entries {
        let (faults, files) = by_rule.entry(entry.rule).or_default();
        *faults += 1;
        files.insert(&entry.path);
    }
    let mut lines = vec!["| Rule | Faults | Files |".to_owned(), "|---|---|---|".to_owned()];
    lines.extend(by_rule.iter().map(|(rule, (faults, files))| format!("| {rule} | {faults} | {} |", files.len())));
    let mut path = "";
    for entry in entries {
        if entry.path != path {
            path = &entry.path;
            lines.extend([
                String::new(),
                format!("## {path}"),
                String::new(),
                "| Line | Rule | Current | Proposed | Files |".to_owned(),
                "|---|---|---|---|---|".to_owned(),
            ]);
        }
        let proposed = entry.proposed.as_ref().map_or_else(|| "-".to_owned(), |name| format!("`{name}`"));
        lines.push(format!("| {} | {} | `{}` | {proposed} | {} |", entry.line, entry.rule, entry.name, entry.files));
    }
    lines
}

/// The line printed after `--write-baseline`.
#[must_use]
pub fn written_line(added: usize, removed: usize, total: usize) -> String {
    let entries = if total == 1 { "1 entry".to_owned() } else { format!("{total} entries") };
    format!("pleamar-lint: baseline written ({added} added, {removed} removed, {entries})")
}

/// The line printed after `--init`.
#[must_use]
pub fn started_line(configuration: &Path) -> String {
    format!("pleamar-lint: {} written: adapt it to the project, then run with --all", configuration.display())
}

/// What `--trust` shows before the question: the `files` of the crate of rules `folder`, then what `cargo` follows
/// elsewhere.
#[must_use]
pub fn trust_lines(folder: &Path, files: &[String], followed: &[PathBuf]) -> Vec<String> {
    let mut lines =
        vec![format!("`{}` is a program, built with cargo, then run at each check. Its files:", folder.display())];
    lines.extend(files.iter().map(|file| format!("  {file}")));
    if !followed.is_empty() {
        lines.push("Elsewhere, cargo also follows:".to_owned());
        lines.extend(followed.iter().map(|path| format!("  {}", path.display())));
    }
    lines.push("Your agreement also covers its later changes, and the worktrees of its repository.".to_owned());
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
pub fn scoped_lines(report: &Report, levels: &Levels, summary: &Summary) -> Vec<String> {
    detailed_scoped_lines(report, levels, summary, Detail::Grouped)
}

/// [`scoped_lines`], grouped or one line per finding as `detail` says.
fn detailed_scoped_lines(report: &Report, levels: &Levels, summary: &Summary, detail: Detail) -> Vec<String> {
    let mut lines = detailed_lines(report, levels, detail);
    let note = match summary {
        Summary::Asked => return lines,
        Summary::All(reason) => format!("scope: all ({reason})"),
        Summary::Targeted { changed, dependents, added } => {
            let total = counted(changed + dependents + added, "file");
            let extra = if *added == 0 { String::new() } else { format!(", {added} added") };
            format!("scope: {total} ({changed} changed, {}{extra})", counted(*dependents, "dependent"))
        }
    };
    // The green line comes after the doubts.
    let green = lines.iter_mut().find(|line| report.is_clean() && line.starts_with("pleamar-lint: ok ("));
    match green {
        Some(line) => {
            let open = line.strip_suffix(')').unwrap_or(line).to_owned();
            *line = format!("{open}; {note})");
        }
        None => lines.insert(0, note),
    }
    lines
}

/// Lines of a check for a person: those of [`scoped_lines`], `detail` choosing between groups and
/// one line per finding; when a rule did not run (not `complete`) and nothing was found, only the
/// doubts, never a green line.
#[must_use]
pub fn check_lines(report: &Report, levels: &Levels, summary: &Summary, complete: bool, detail: Detail) -> Vec<String> {
    if complete || !report.is_clean() {
        detailed_scoped_lines(report, levels, summary, detail)
    } else {
        detailed_doubt_lines(report, levels, detail)
    }
}

/// The [`check_lines`] that sum the check up, without one line per finding.
#[must_use]
pub fn summary_lines(report: &Report, levels: &Levels, summary: &Summary, complete: bool) -> Vec<String> {
    let mut lines = check_lines(report, levels, summary, complete, Detail::Grouped);
    lines.retain(|line| line.starts_with("pleamar-lint: "));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::finding::Finding;

    #[test]
    fn clean_report_is_one_line() {
        let report = Report {
            findings: Vec::new(),
            file_count: 12,
            rule_count: 3,
            baselined: 0,
            reported: Vec::new(),
            doubts: Vec::new(),
        };
        assert_eq!(report_lines(&report), ["pleamar-lint: ok (12 files, 3 rules)"]);
    }

    #[test]
    fn baselined_findings_are_counted_when_there_are_some() {
        let report = Report {
            findings: Vec::new(),
            file_count: 12,
            rule_count: 3,
            baselined: 2,
            reported: Vec::new(),
            doubts: Vec::new(),
        };
        assert_eq!(report_lines(&report), ["pleamar-lint: ok (12 files, 3 rules, 2 baselined)"]);
        assert_eq!(written_line(1, 0, 1), "pleamar-lint: baseline written (1 added, 0 removed, 1 entry)");
        assert_eq!(written_line(2, 1, 3), "pleamar-lint: baseline written (2 added, 1 removed, 3 entries)");
    }

    fn reported(rule: &'static str, line: usize) -> crate::model::finding::Finding {
        crate::model::finding::Finding {
            path: "a.plm".to_owned(),
            line,
            rule,
            message: "name: `x_y`".to_owned(),
            source: String::new(),
            doubt: false,
            options: Vec::new(),
        }
    }

    #[test]
    fn rules_in_report_give_one_closing_line_with_the_largest_first() {
        let found = vec![reported("abbreviation", 1), reported("naming", 2), reported("naming", 3)];
        let report = Report { file_count: 1, rule_count: 2, reported: found, ..Report::default() };
        assert_eq!(
            report_lines(&report),
            ["pleamar-lint: ok (1 file, 2 rules)", "pleamar-lint: 3 in report (naming 2, abbreviation 1): --plan"]
        );
    }

    #[test]
    fn plan_is_a_summary_then_a_table_per_file() {
        let entry = |path: &str, line, proposed: Option<&str>| PlanEntry {
            rule: "naming",
            path: path.to_owned(),
            line,
            name: "x_y".to_owned(),
            proposed: proposed.map(str::to_owned),
            files: 2,
        };
        let lines = plan_lines(&[entry("a.plm", 1, Some("xY")), entry("a.plm", 4, None), entry("b.plm", 2, None)], &[]);
        assert_eq!(lines[2..5], ["| Rule | Faults | Files |", "|---|---|---|", "| naming | 3 | 2 |"]);
        assert!(lines.contains(&"| 1 | naming | `x_y` | `xY` | 2 |".to_owned()));
        assert!(lines.contains(&"| 4 | naming | `x_y` | - | 2 |".to_owned()));
        assert_eq!(lines.iter().filter(|line| line.starts_with("## ")).count(), 2);
        assert_eq!(plan_lines(&[], &[]), ["# Plan of the rules in report mode", "", "No fault."]);
    }

    #[test]
    fn findings_are_one_line_each_then_a_summary() {
        let finding = Finding {
            path: "a.sh".to_owned(),
            line: 4,
            rule: "whitespace",
            message: "tab character".to_owned(),
            source: "a\tb".to_owned(),
            doubt: false,
            options: Vec::new(),
        };
        let report = Report {
            findings: vec![finding],
            file_count: 1,
            rule_count: 1,
            baselined: 0,
            reported: Vec::new(),
            doubts: Vec::new(),
        };
        assert_eq!(
            report_lines(&report),
            ["medium:", "a.sh:4: whitespace: tab character", "pleamar-lint: 1 finding (1 medium; 1 rule)"]
        );
    }
}
