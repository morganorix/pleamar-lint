//! What `--fix` must know of each line: where its comment starts, and which lines are part of a text.

use crate::core::luau::{Piece, is_block_comment, pieces};
use crate::core::plm::text_length;
use crate::core::script::shell_lines;

/// The syntax of a file that can be corrected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    /// `.plm`.
    Scene,
    /// `.luau`.
    Luau,
    /// A shell script.
    Shell,
}

/// One line of a file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Layout {
    /// Byte of the line where its comment starts; `None` without a comment that may be removed.
    pub comment: Option<usize>,
    /// The line starts inside a text or a comment opened above.
    pub starts_inside: bool,
    /// The end of the line is part of a text, or cannot be told: it must stay as it is.
    pub keeps_end: bool,
}

/// The layout of each line of `text`, one per `\n`-separated line.
#[must_use]
pub fn layout(syntax: Syntax, text: &str) -> Vec<Layout> {
    let mut lines = vec![Layout::default(); text.split('\n').count()];
    match syntax {
        Syntax::Shell => {
            for (line, (comment, keeps_end)) in lines.iter_mut().zip(shell_lines(text)) {
                (line.comment, line.keeps_end) = (comment, keeps_end);
            }
        }
        Syntax::Luau => {
            let parts = pieces(text).map(|(kind, piece)| {
                let is_comment = kind == Piece::Comment;
                let is_text = matches!(kind, Piece::LongText | Piece::QuotedText) || piece.starts_with('`');
                (piece, is_comment && !is_block_comment(piece), is_text)
            });
            mark(&mut lines, parts);
        }
        Syntax::Scene => mark(&mut lines, scene_parts(text)),
    }
    lines
}

/// `(piece, is a line comment, is a text)` of a scene.
fn scene_parts(text: &str) -> impl Iterator<Item = (&str, bool, bool)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let (length, is_comment, is_text) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), true, false)
        } else if first == '"' {
            (text_length(rest), false, true)
        } else {
            (rest.char_indices().nth(1).map_or(rest.len(), |(end, _)| end), false, false)
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        rest = after;
        Some((piece, is_comment, is_text))
    })
}

fn mark<'text>(lines: &mut [Layout], parts: impl Iterator<Item = (&'text str, bool, bool)>) {
    let (mut number, mut column) = (0, 0);
    for (piece, is_line_comment, is_text) in parts {
        if is_line_comment && let Some(line) = lines.get_mut(number) {
            line.comment = Some(column);
        }
        for (index, part) in piece.split('\n').enumerate() {
            if index > 0 {
                if let Some(line) = lines.get_mut(number) {
                    line.keeps_end |= is_text;
                }
                number += 1;
                column = 0;
                if let Some(line) = lines.get_mut(number) {
                    // Only a text or a block comment has a piece longer than the line end.
                    line.starts_inside = piece.len() > 1;
                }
            }
            column += part.len();
        }
    }
}
