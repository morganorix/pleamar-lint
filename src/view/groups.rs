//! The lines of an arranged group ([`arrangement`](crate::model::arrangement)).

use crate::model::arrangement::{FilePlaces, Group, Piece, Place};
use crate::view::common::counted;

/// `path:line: rule: message (N findings, M files)` at the first finding, then one indented line of
/// line numbers per file.
pub(crate) fn group_lines(group: &Group<'_>) -> Vec<String> {
    let first = group.first;
    let mut lines = vec![format!("{}:{}: {}: {}", first.path, first.line, first.rule, group_heading(group))];
    lines.extend(group.files.iter().map(file_line));
    lines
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

/// `  path: ranges`.
fn file_line(file: &FilePlaces<'_>) -> String {
    let ranges: Vec<String> = file_ranges(file).into_iter().map(|(range, _)| range).collect();
    format!("{}{}", file_start(file.path), ranges.join(RANGE_SEPARATOR))
}

/// What the line of a file starts with.
pub(crate) fn file_start(path: &str) -> String {
    format!("  {path}: ")
}

/// Between two ranges of a file.
pub(crate) const RANGE_SEPARATOR: &str = ", ";

/// `1-3 part`, `7 part part`, each with its number of places: lines that follow each other and show
/// the same parts make one range. A bare number is written between parentheses, not to be read as a
/// line number.
pub(crate) fn file_ranges(file: &FilePlaces<'_>) -> Vec<(String, usize)> {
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
