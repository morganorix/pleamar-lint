//! A scene as a tree with no meaning yet, like the one the engine builds: elements with their header and
//! their block, and properties `name: value`. It keeps everything written: words as they are, their
//! places and the comments.
//!
//! The entries are one list in the order of the text, each naming its parent: nothing here goes down a
//! level by calling itself, so a block opened thousands of times cannot end the program.

use super::{Cut, Kind, Token, is_mark, lex, name_of, split_tokens};
use std::ops::Range;

/// What an entry is; the ranges are positions in [`Tree::words`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// `name: value`.
    Property {
        /// The word of the name.
        name: usize,
        /// The words of the value.
        value: Range<usize>,
    },
    /// Anything else: a header, and a block when there is a brace.
    Element {
        /// What goes before the brace.
        head: Range<usize>,
        /// What follows the block of a `mount … of { … }` on its line, part of its header.
        tail: Range<usize>,
        /// Whether it has a block.
        has_block: bool,
    },
}

/// A property or an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// What it is.
    pub shape: Shape,
    /// The element whose block holds it, by position in [`Tree::entries`].
    pub parent: Option<usize>,
}

/// What is badly written, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// Its line, from 1.
    pub line: usize,
    /// What is wrong.
    pub what: &'static str,
}

/// A scene read once. What is badly written leaves a partial tree and its [`Fault`]s.
#[derive(Debug)]
pub struct Tree<'text> {
    /// The text read.
    pub text: &'text str,
    /// The words, without the ends of line that end nothing.
    pub words: Vec<Token>,
    /// Where each word is, in bytes.
    pub spans: Vec<Range<usize>>,
    /// Where each comment is, in bytes.
    pub comments: Vec<Range<usize>>,
    /// The properties and elements, each before what its block holds.
    pub entries: Vec<Entry>,
    /// What is badly written, by line.
    pub faults: Vec<Fault>,
    line_starts: Vec<usize>,
}

impl<'text> Tree<'text> {
    /// Reads `text`.
    #[must_use]
    pub fn read(text: &'text str) -> Self {
        let lexed = lex(text, Cut::Engine);
        let line_starts = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
        let mut tree = Self {
            text,
            words: Vec::new(),
            spans: Vec::new(),
            comments: lexed.comments,
            entries: Vec::new(),
            faults: Vec::new(),
            line_starts,
        };
        tree.faults.extend(
            lexed
                .unclosed
                .iter()
                .filter_map(|&word| lexed.words.get(word))
                .map(|word| Fault { line: word.line, what: "this text is not closed" }),
        );
        tree.keep(lexed.words, lexed.spans);
        tree.parse();
        tree.faults.sort_by_key(|fault| fault.line);
        tree
    }

    /// The line and the column (in characters) of the byte `offset`, both from 1.
    #[must_use]
    pub fn place(&self, offset: usize) -> (usize, usize) {
        let line = self.line_starts.partition_point(|&start| start <= offset);
        let start = line.checked_sub(1).and_then(|index| self.line_starts.get(index)).copied().unwrap_or_default();
        let column = self.text.get(start..offset).map_or(0, |before| before.chars().count());
        (line, column + 1)
    }

    /// The words as [`split_tokens`] cuts them, from the words already read: only those the two
    /// cuts see differently (`$`, `.7`, `].x`, holes, refused characters) are cut again.
    #[must_use]
    pub fn split_words(&self) -> Vec<Token> {
        let mut found = Vec::with_capacity(self.words.len());
        for (word, span) in self.words.iter().zip(&self.spans) {
            let differs = match &word.kind {
                Kind::Name(name) => name.starts_with('.') || name.contains('$'),
                Kind::Number(number) => number.starts_with('.'),
                Kind::Text { written, .. } => written.contains('{'),
                Kind::Other(_) => true,
                Kind::Colour(_) | Kind::Mark(_) | Kind::Line => false,
            };
            if !differs {
                found.push(word.clone());
                continue;
            }
            for mut token in split_tokens(self.text.get(span.clone()).unwrap_or_default()) {
                token.line = word.line;
                if let Kind::Text { holes, .. } = &mut token.kind {
                    for hole in holes {
                        hole.line = word.line;
                    }
                }
                found.push(token);
            }
        }
        found
    }

    /// As the engine does, drops the ends of line inside parentheses and those before a `{`.
    fn keep(&mut self, words: Vec<Token>, spans: Vec<Range<usize>>) {
        let mut parentheses = 0_usize;
        for (word, span) in words.into_iter().zip(spans) {
            match word.kind {
                Kind::Line if parentheses > 0 => continue,
                Kind::Mark("(") => parentheses += 1,
                Kind::Mark(")") => parentheses = parentheses.saturating_sub(1),
                Kind::Mark("{") => {
                    while self.words.last().is_some_and(|last| last.kind == Kind::Line) {
                        self.words.pop();
                        self.spans.pop();
                    }
                }
                _ => {}
            }
            self.words.push(word);
            self.spans.push(span);
        }
    }

    fn is(&self, at: usize, mark: &str) -> bool {
        is_mark(self.words.get(at), mark)
    }

    fn ends_statement(&self, at: usize) -> bool {
        self.words.get(at).is_none_or(|word| word.kind == Kind::Line) || self.is(at, ";") || self.is(at, "}")
    }

    /// The first position from `at` that ends a statement, or a `{` when `before_block`.
    fn end_of(&self, mut at: usize, before_block: bool) -> usize {
        while !(self.ends_statement(at) || before_block && self.is(at, "{")) {
            at += 1;
        }
        at
    }

    fn fault(&mut self, at: usize, what: &'static str) {
        let line = self.words.get(at).or_else(|| self.words.last()).map_or(1, |word| word.line);
        self.faults.push(Fault { line, what });
    }

    fn parse(&mut self) {
        // The elements whose block is open.
        let mut open: Vec<usize> = Vec::new();
        let mut at = 0;
        while at < self.words.len() {
            if self.is(at, "}") {
                if let Some(closed) = open.pop() {
                    at = self.take_tail(closed, at + 1);
                } else {
                    self.fault(at, "this `}` closes nothing");
                    at += 1;
                }
            } else if self.ends_statement(at) {
                at += 1;
            } else if name_of(self.words.get(at)).is_some() && self.is(at + 1, ":") {
                let end = self.end_of(at + 2, false);
                if end == at + 2 {
                    self.fault(at, "this property has no value");
                }
                let shape = Shape::Property { name: at, value: at + 2..end };
                self.entries.push(Entry { shape, parent: open.last().copied() });
                at = end;
            } else {
                let end = self.end_of(at, true);
                let has_block = self.is(end, "{");
                let shape = Shape::Element { head: at..end, tail: end..end, has_block };
                self.entries.push(Entry { shape, parent: open.last().copied() });
                if has_block {
                    open.push(self.entries.len() - 1);
                }
                at = end + usize::from(has_block);
            }
        }
        if !open.is_empty() {
            self.fault(self.words.len(), "a `}` is missing: a block is left open");
        }
    }

    /// A `mount … of { … }` takes what comes after its block on the same line: gives the position after it.
    fn take_tail(&mut self, closed: usize, at: usize) -> usize {
        let Some(Entry { shape: Shape::Element { head, .. }, .. }) = self.entries.get(closed) else { return at };
        let words = self.words.get(head.clone()).unwrap_or_default();
        let is_value_mount =
            name_of(words.first()) == Some("mount") && words.iter().any(|word| name_of(Some(word)) == Some("of"));
        if !is_value_mount {
            return at;
        }
        let end = self.end_of(at, false);
        if let Some(Entry { shape: Shape::Element { tail, .. }, .. }) = self.entries.get_mut(closed) {
            *tail = at..end;
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of `range` as written, one space between them.
    fn written(tree: &Tree<'_>, range: &Range<usize>) -> String {
        let spans = tree.spans.get(range.clone()).unwrap_or_default();
        spans.iter().filter_map(|span| tree.text.get(span.clone())).collect::<Vec<_>>().join(" ")
    }

    /// One line per entry: its depth, then what is written.
    fn outline(text: &str) -> Vec<String> {
        let tree = Tree::read(text);
        tree.entries
            .iter()
            .map(|entry| {
                let depth = std::iter::successors(entry.parent, |&at| tree.entries.get(at)?.parent).count();
                let shown = match &entry.shape {
                    Shape::Property { name, value } => {
                        format!("{} = {}", written(&tree, &(*name..*name + 1)), written(&tree, value))
                    }
                    Shape::Element { head, tail, has_block } => {
                        let block = if *has_block { " {}" } else { "" };
                        format!("{}{block} {}", written(&tree, head), written(&tree, tail)).trim_end().to_owned()
                    }
                };
                format!("{depth} {shown}")
            })
            .collect()
    }

    fn fault_lines(text: &str) -> Vec<usize> {
        Tree::read(text).faults.iter().map(|fault| fault.line).collect()
    }

    #[test]
    fn a_name_and_a_colon_make_a_property_and_anything_else_an_element() {
        assert_eq!(
            outline("box card { width: 0.50; fill: #FFF\n  ~ 320ms\n}"),
            ["0 box card {}", "1 width = 0.50", "1 fill = #FFF", "1 ~ 320ms"]
        );
    }

    #[test]
    fn a_line_in_parentheses_ends_nothing() {
        assert_eq!(outline("let a = (1,\n 2)\nb: 3"), ["0 let a = ( 1 , 2 )", "0 b = 3"]);
    }

    #[test]
    fn a_block_may_open_after_empty_lines_and_comments() {
        assert_eq!(outline("group\n// why\n\n{\n box\n}"), ["0 group {}", "1 box"]);
    }

    #[test]
    fn a_mount_of_takes_what_follows_its_block_on_the_line() {
        assert_eq!(
            outline("mount m.piece of { A B } Piece(room: w) while on\nbox { } x"),
            ["0 mount m.piece of {} Piece ( room : w ) while on", "1 A B", "0 box {}", "0 x"]
        );
    }

    #[test]
    fn places_are_lines_and_columns_in_characters() {
        let tree = Tree::read("été: 1\n  box");
        let places: Vec<(usize, usize)> = tree.spans.iter().map(|span| tree.place(span.start)).collect();
        assert_eq!(places, [(1, 1), (1, 4), (1, 6), (1, 7), (2, 3)]);
    }

    #[test]
    fn a_brace_too_many_is_told_and_the_rest_is_read() {
        assert_eq!(fault_lines("box { }\n}\nb: 1"), [2]);
        assert_eq!(outline("}\nb: 1"), ["0 b = 1"]);
    }

    #[test]
    fn a_missing_brace_is_told() {
        assert_eq!(fault_lines("box {\n  a: 1\n"), [2]);
        assert_eq!(outline("box {\n  a: 1\n"), ["0 box {}", "1 a = 1"]);
    }

    #[test]
    fn a_text_not_closed_is_told_and_stops_at_its_line() {
        assert_eq!(fault_lines("text \"open\nb: 1"), [1]);
        assert_eq!(outline("text \"open\nb: 1"), ["0 text \"open", "0 b = 1"]);
    }

    #[test]
    fn faults_are_told_by_line() {
        assert_eq!(fault_lines("}\ntext \"open\na:\n"), [1, 2, 3]);
    }

    #[test]
    fn a_property_without_value_is_told() {
        assert_eq!(fault_lines("a:\nb: 1"), [1]);
        assert_eq!(outline("a:\nb: 1"), ["0 a = ", "0 b = 1"]);
    }

    #[test]
    fn nothing_but_blanks_and_comments_is_between_two_words() {
        let text = "// a\r\nbox é$ { at: .7, 50% @ ^ \"x {y}\" ; w[i].screen -> } // b\n\t(\n)\n\nlet\n{ }\n\"z";
        let tree = Tree::read(text);
        let mut pieces: Vec<&Range<usize>> = tree.spans.iter().chain(&tree.comments).collect();
        pieces.sort_by_key(|piece| piece.start);
        let mut end = 0;
        for piece in pieces {
            let between = text.get(end..piece.start).unwrap_or("lost");
            assert!(between.chars().all(char::is_whitespace), "{between:?} before byte {}", piece.start);
            end = piece.end;
        }
        assert!(text.get(end..).unwrap_or("lost").chars().all(char::is_whitespace));
    }

    #[test]
    fn a_very_deep_block_is_read() {
        let text = "a {".repeat(100_000);
        assert_eq!(Tree::read(&text).entries.len(), 100_000);
    }
}
