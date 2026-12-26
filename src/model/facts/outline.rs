//! A scene in the order it is written, from the entries of its tree: each property or element with
//! its words, and where each block closes.

use crate::core::plm::tree::{Shape, Tree};
use crate::core::plm::{Kind, Token, name_of, split_tokens};
use std::collections::BTreeSet;
use std::ops::Range;

/// A property, a header, or what follows the block of a `mount … of { … }`.
#[derive(Debug)]
pub(in crate::model) struct Sentence {
    /// Its words in the tree.
    pub range: Range<usize>,
    /// The same words, cut as [`split_tokens`] does: `.7`, `$` and the member after a `]` apart.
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

/// The words of each part of `range` between its commas, the empty ones included.
pub(in crate::model) fn items_of(tree: &Tree<'_>, range: Range<usize>) -> Vec<Vec<Token>> {
    tree.items(range).into_iter().map(|item| words_of(tree, item)).collect()
}

/// For each of `words`, the name that opens the innermost parentheses around it.
pub(in crate::model) fn callers_of(words: &[Token]) -> Vec<Option<&str>> {
    let mut open: Vec<Option<&str>> = Vec::new();
    let mut found = Vec::with_capacity(words.len());
    for (position, token) in words.iter().enumerate() {
        match token.kind {
            Kind::Mark("(") => {
                open.push(position.checked_sub(1).and_then(|before| name_of(words.get(before))));
            }
            Kind::Mark(")") => {
                open.pop();
            }
            _ => {}
        }
        found.push(open.last().copied().flatten());
    }
    found
}

/// Adds `word` of a tree, written `written`, to `found` as [`split_tokens`] cuts it: only those the two
/// cuts see differently (`$`, `.7`, `].x`, holes, refused characters) are cut again.
fn split_word(word: Token, written: &str, found: &mut Vec<Token>) {
    let differs = match &word.kind {
        Kind::Name(name) => name.starts_with('.') || name.contains('$'),
        Kind::Number(number) => number.starts_with('.'),
        Kind::Text { written, .. } => written.contains('{'),
        Kind::Other(_) => true,
        Kind::Colour(_) | Kind::Mark(_) | Kind::Line => false,
    };
    if !differs {
        found.push(word);
        return;
    }
    for mut token in split_tokens(written) {
        token.line = word.line;
        if let Kind::Text { holes, .. } = &mut token.kind {
            for hole in holes {
                hole.line = word.line;
            }
        }
        found.push(token);
    }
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

    /// `tokens` without the ends of line that follow another one.
    fn single_lines(mut tokens: Vec<Token>) -> Vec<Token> {
        tokens.dedup_by(|next, before| next.kind == Kind::Line && before.kind == Kind::Line);
        tokens
    }

    #[test]
    fn the_words_of_the_tree_are_cut_like_the_text() {
        for text in [
            "let a = .7 + ws.$i.there\n$b $5 a$ 50% .5%",
            "x: win[$i].screen.x + rows[0].label",
            "text \"{rows[i].label} {{no}} {?{$n.a} b}\" #fff",
            "Row(\n  size: 4,\n\n  gap: 2\n)\nwindows as w\n{ skip: x }",
            "a \\ b @ c\n",
            "\n\nbox { }\n",
        ] {
            let tree = Tree::read(text);
            let mut split = Vec::new();
            for (word, written) in tree.words_by_line() {
                split_word(word, written, &mut split);
            }
            assert_eq!(single_lines(split), single_lines(split_tokens(text)), "{text}");
        }
    }

    #[test]
    fn a_word_knows_the_call_around_it() {
        let words = split_tokens("f(a, (b), g(c)) d");
        let found = callers_of(&words);
        let of = |name: &str| {
            let at = words.iter().position(|word| name_of(Some(word)) == Some(name)).unwrap();
            found[at]
        };
        assert_eq!([of("a"), of("b"), of("c"), of("d")], [Some("f"), None, Some("g"), None]);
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
