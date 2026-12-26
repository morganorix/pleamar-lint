//! A scene in the order it is written, from the entries of its tree: each property or element with
//! its words, and where each block closes.

use crate::core::plm::tree::{Shape, Tree};
use crate::core::plm::{Kind, Token};
use crate::model::facts::statements::split_word;
use std::collections::BTreeSet;
use std::ops::Range;

/// A property, a header, or what follows the block of a `mount … of { … }`.
#[derive(Debug)]
pub(in crate::model) struct Sentence {
    /// Its words in the tree.
    pub range: Range<usize>,
    /// The same words, cut as [`split_words`](crate::model::facts::statements::split_words) does.
    pub words: Vec<Token>,
    /// Its first line.
    pub line: usize,
    pub is_property: bool,
    /// Whether a block follows.
    pub opens: bool,
}

#[derive(Debug)]
pub(in crate::model) enum Step {
    Written(Sentence),
    /// The innermost open block is closed by the `}` of this line. A block left open has none.
    Closed(usize),
}

/// The words of `range` of `tree`.
pub(in crate::model) fn words_of(tree: &Tree<'_>, range: Range<usize>) -> Vec<Token> {
    let words = tree.words.get(range.clone()).unwrap_or_default();
    let spans = tree.spans.get(range).unwrap_or_default();
    let mut found = Vec::with_capacity(words.len());
    for (word, span) in words.iter().zip(spans) {
        split_word(word.clone(), tree.text.get(span.clone()).unwrap_or_default(), &mut found);
    }
    found
}

/// How many lines of `tree` hold a word: neither blank nor only a comment.
pub(in crate::model) fn count_code_lines(tree: &Tree<'_>) -> usize {
    let words = tree.words.iter().filter(|word| !matches!(word.kind, Kind::Line | Kind::Other(_)));
    words.map(|word| word.line).collect::<BTreeSet<_>>().len()
}

fn line_of(tree: &Tree<'_>, range: Range<usize>, is_property: bool, opens: bool) -> Step {
    let line = tree.words.get(range.start).map_or(0, |word| word.line);
    Step::Written(Sentence { words: words_of(tree, range.clone()), range, line, is_property, opens })
}

/// Closes the block of the entry `closed`.
fn close(tree: &Tree<'_>, closed: usize, found: &mut Vec<Step>) {
    let Some(Shape::Element { tail, close: Some(at), .. }) = tree.entries.get(closed).map(|entry| &entry.shape) else {
        return;
    };
    found.push(Step::Closed(tree.words.get(*at).map_or(0, |word| word.line)));
    if !tail.is_empty() {
        found.push(line_of(tree, tail.clone(), false, false));
    }
}

/// What `tree` writes, in order.
pub(in crate::model) fn outline(tree: &Tree<'_>) -> Vec<Step> {
    let mut found = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (number, entry) in tree.entries.iter().enumerate() {
        while let Some(&last) = open.last()
            && entry.parent != Some(last)
        {
            open.pop();
            close(tree, last, &mut found);
        }
        match &entry.shape {
            Shape::Property { name, value } => found.push(line_of(tree, *name..value.end, true, false)),
            Shape::Element { head, has_block, .. } => {
                found.push(line_of(tree, head.clone(), false, *has_block));
                if *has_block {
                    open.push(number);
                }
            }
        }
    }
    while let Some(last) = open.pop() {
        close(tree, last, &mut found);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One line per step: the first line of what is written, then its words; the line of a `}`.
    fn steps(text: &str) -> Vec<String> {
        let tree = Tree::read(text);
        let shown = |step: &Step| match step {
            Step::Closed(line) => format!("{line} }}"),
            Step::Written(sentence) => {
                let spans = tree.spans.get(sentence.range.clone()).unwrap();
                let words: Vec<&str> = spans.iter().map(|span| tree.text.get(span.clone()).unwrap()).collect();
                let opens = if sentence.opens { " {" } else { "" };
                format!("{} {}{opens}", sentence.line, words.join(" "))
            }
        };
        outline(&tree).iter().map(shown).collect()
    }

    #[test]
    fn blocks_close_from_the_inside_and_before_what_follows() {
        assert_eq!(steps("a {\n b {\n  c: 1 }\n}\nd"), ["1 a {", "2 b {", "3 c : 1", "3 }", "4 }", "5 d"]);
        assert_eq!(steps("a { }\nb { }"), ["1 a {", "1 }", "2 b {", "2 }"]);
    }

    #[test]
    fn what_follows_the_block_of_a_mount_comes_after_it() {
        assert_eq!(
            steps("mount m.piece of {\n A\n} Piece(room: w)\nb"),
            ["1 mount m.piece of {", "2 A", "3 }", "3 Piece ( room : w )", "4 b"]
        );
    }

    #[test]
    fn a_block_left_open_is_never_closed() {
        assert_eq!(steps("a {\n b { }\n c"), ["1 a {", "2 b {", "2 }", "3 c"]);
        assert_eq!(steps("}\na"), ["2 a"]);
    }

    #[test]
    fn lines_of_code_are_neither_blank_nor_comments() {
        assert_eq!(count_code_lines(&Tree::read("\u{feff}a {\n\n // why\n b: 1 // how\n}\n")), 3);
        assert_eq!(count_code_lines(&Tree::read("\u{feff}// why\n")), 0);
    }
}
