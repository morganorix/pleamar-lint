//! The lines of a Luau file, for the rules that look for a pattern in them: what is code, what is
//! comment, and what is the value of a text. Lines keep their numbers.

use crate::core::luau::{
    Piece, is_block_comment, pieces, with_line_comments, without_long_text_values, without_long_texts, without_strings,
};
use std::collections::BTreeSet;

/// `text` without its long strings and its comments.
pub(in crate::model) fn code_lines(text: &str) -> String {
    without_long_texts(text)
}

/// `text` without its strings, each line of a block comment written as a line comment.
pub(in crate::model) fn comment_lines(text: &str) -> String {
    without_strings(&with_line_comments(text))
}

/// `text` without what its long strings hold.
pub(in crate::model) fn lines_without_values(text: &str) -> String {
    without_long_text_values(text)
}

/// The lines of `text` that its block comments cover, then those that are neither a comment nor code:
/// the lines of its long strings, and of the block comments opened after code.
pub(in crate::model) fn covered_lines(text: &str) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let (mut comments, mut others) = (BTreeSet::new(), BTreeSet::new());
    let mut line = 1;
    let mut after_code = false;
    for (kind, piece) in pieces(text) {
        let last = line + piece.matches('\n').count();
        match kind {
            Piece::Comment if is_block_comment(piece) && !after_code => comments.extend(line..=last),
            Piece::Comment if is_block_comment(piece) => others.extend(line..=last),
            Piece::LongText => others.extend(line..=last),
            Piece::Comment | Piece::QuotedText | Piece::Code => {}
        }
        let end = piece.rsplit('\n').next().unwrap_or_default();
        after_code = (after_code && last == line) || (kind != Piece::Comment && !end.trim().is_empty());
        line = last;
    }
    (comments, others)
}
