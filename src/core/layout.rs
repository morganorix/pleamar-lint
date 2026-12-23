//! What `--fix` must know of each line: where its comment starts, and which lines are part of a text.

use crate::core::luau::{Piece, is_block_comment, is_text, pieces};
use crate::core::plm::scene_pieces;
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
        Syntax::Luau => mark(&mut lines, pieces(text)),
        Syntax::Scene => mark(&mut lines, scene_pieces(text)),
    }
    lines
}

fn mark<'text>(lines: &mut [Layout], parts: impl Iterator<Item = (Piece, &'text str)>) {
    let (mut number, mut column) = (0, 0);
    for (kind, piece) in parts {
        let is_comment = kind == Piece::Comment;
        let is_text = is_text(kind, piece);
        if is_comment
            && !is_block_comment(piece)
            && let Some(line) = lines.get_mut(number)
        {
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
                    line.starts_inside = is_text || is_comment;
                }
            }
            column += part.len();
        }
    }
}
