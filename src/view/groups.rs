//! The lines of an arranged group ([`arrangement`](crate::model::arrangement)).

use crate::model::arrangement::{FilePlaces, Group, Piece, Place};
use crate::model::finding::Finding;
use crate::view::common::counted;

/// `path:line: rule: message (N findings, M files)` at the first finding, then one indented line of
/// line numbers per file, and the ways out.
pub(crate) fn group_lines(group: &Group<'_>) -> Vec<String> {
    let first = group.first;
    let mut lines = vec![format!("{}:{}: {}: {}", first.path, first.line, first.rule, group_heading(group))];
    lines.extend(file_lines(group, "", |_| true).0);
    lines.extend(group_options(group));
    lines
}

/// The ways out of the findings of `group`, one indented line each: those of all when they are the same,
/// else where to read them.
pub(crate) fn group_options(group: &Group<'_>) -> Vec<String> {
    let mut findings = group.files.iter().flat_map(|file| &file.places).flat_map(|place| &place.findings);
    if findings.all(|finding| finding.options == group.first.options) {
        option_lines(group.first)
    } else {
        vec!["  options: not the same for each: --each".to_owned()]
    }
}

/// The ways out of `finding`, one indented line each.
pub(crate) fn option_lines(finding: &Finding) -> Vec<String> {
    finding.options.iter().map(|option| format!("  option: {option}")).collect()
}

/// `message (N findings, M files)`, `…` for each varying part.
pub(crate) fn group_heading(group: &Group<'_>) -> String {
    let message: String = group
        .message
        .iter()
        .map(|piece| match *piece {
            Piece::Shared(text) => text,
            Piece::Varying => "…",
        })
        .collect();
    let findings = counted(group.count, "finding");
    let files = counted(group.files.len(), "file");
    format!("{message} ({findings}, {files})")
}

/// One indented line of ranges per file, `folder` before its path, and the number of places
/// written. `fits` takes each added text, line break included, and the lines stop before the first
/// one it refuses.
pub(crate) fn file_lines(group: &Group<'_>, folder: &str, mut fits: impl FnMut(&str) -> bool) -> (Vec<String>, usize) {
    let mut lines = Vec::new();
    let mut shown = 0;
    for file in &group.files {
        let mut line = String::new();
        let mut before = format!("  {folder}{}: ", file.path);
        for (range, places) in file_ranges(file) {
            let added = format!("{before}{range}");
            let line_break = if line.is_empty() { "\n" } else { "" };
            if !fits(&format!("{line_break}{added}")) {
                lines.extend(Some(line).filter(|line| !line.is_empty()));
                return (lines, shown);
            }
            line.push_str(&added);
            ", ".clone_into(&mut before);
            shown += places;
        }
        lines.push(line);
    }
    (lines, shown)
}

/// `1-3 part`, `7 part part`, each with its number of places: lines that follow each other and show
/// the same parts make one range. A bare number is written between parentheses, not to be read as a
/// line number.
fn file_ranges(file: &FilePlaces<'_>) -> Vec<(String, usize)> {
    file.places
        .chunk_by(|one, next| one.line + 1 == next.line && one.parts == next.parts)
        .filter_map(|run| {
            let (first, last): (&Place<'_>, &Place<'_>) = (run.first()?, run.last()?);
            let mut range = first.line.to_string();
            if last.line != first.line {
                range = format!("{range}-{}", last.line);
            }
            for part in &first.parts {
                let number = part.starts_with(|one: char| one.is_ascii_digit())
                    && part.chars().all(|one| one.is_ascii_digit() || one == '.');
                range = if number { format!("{range} ({part})") } else { format!("{range} {part}") };
            }
            Some((range, run.len()))
        })
        .collect()
}
