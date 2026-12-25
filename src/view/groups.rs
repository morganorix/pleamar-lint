//! The lines of an arranged group ([`arrangement`](crate::model::arrangement)).

use crate::model::arrangement::{FilePlaces, Group, Piece, Place};
use crate::view::common::counted;

/// `path:line: rule: message (N places, M files)` at the first finding, then one indented line of
/// line numbers per file.
pub(crate) fn group_lines(group: &Group<'_>) -> Vec<String> {
    let message: String = group
        .message
        .iter()
        .map(|piece| match *piece {
            Piece::Shared(text) => text,
            Piece::Varying => "…",
        })
        .collect();
    let first = group.first;
    let places = counted(group.count, "place");
    let files = counted(group.files.len(), "file");
    let mut lines = vec![format!("{}:{}: {}: {message} ({places}, {files})", first.path, first.line, first.rule)];
    lines.extend(group.files.iter().map(file_line));
    lines
}

/// `  path: 1-3 part, 7 part part`: lines that follow each other and show the same parts make one range.
fn file_line(file: &FilePlaces<'_>) -> String {
    let ranges: Vec<String> = file
        .places
        .chunk_by(|one, next| one.line + 1 == next.line && one.parts == next.parts)
        .filter_map(|run| {
            let (first, last): (&Place<'_>, &Place<'_>) = (run.first()?, run.last()?);
            let mut range = first.line.to_string();
            if last.line != first.line {
                range = format!("{range}-{}", last.line);
            }
            for part in &first.parts {
                range = format!("{range} {part}");
            }
            Some(range)
        })
        .collect();
    format!("  {}: {}", file.path, ranges.join(", "))
}
