//! A scene as a tree with no meaning yet, like the one the engine builds: elements with their header and
//! their block, and properties `name: value`. It keeps everything written: words as they are, their
//! places and the comments.
//!
//! The entries are one list in the order of the text, each naming its parent: nothing here goes down a
//! level by calling itself, so a block opened thousands of times cannot end the program.

use super::{Cut, Kind, Token, between_commas, bracketed, is_mark, lex, name_of};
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
        /// The word of the `}` that closes its block, when it is written.
        close: Option<usize>,
    },
}

/// The arguments of a call, as ranges of [`Tree::words`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arguments {
    /// Each argument between the parentheses, the empty ones left out.
    pub each: Vec<Range<usize>>,
    /// What is written after the parentheses; all that follows the callee when there are none.
    pub after: Range<usize>,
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

    /// The words with what is written of each, and with the ends of line that [`Self::words`] leaves out,
    /// one [`Kind::Line`] for those between two words: for a reader that counts on the lines.
    #[must_use]
    pub fn words_by_line(&self) -> Vec<(Token, &'text str)> {
        let mut found: Vec<(Token, &'text str)> = Vec::with_capacity(self.words.len());
        for (word, span) in self.words.iter().zip(&self.spans) {
            if let Some((before, _)) = found.last()
                && before.kind != Kind::Line
                && before.line < word.line
            {
                let line = before.line;
                found.push((Token { kind: Kind::Line, line }, "\n"));
            }
            found.push((word.clone(), self.text.get(span.clone()).unwrap_or_default()));
        }
        found
    }

    /// What the call, or declaration, whose name is the first word of `range` is given.
    #[must_use]
    pub fn arguments(&self, range: Range<usize>) -> Arguments {
        let open = range.start + 1;
        if open >= range.end || !self.is(open, "(") {
            return Arguments { each: Vec::new(), after: open.min(range.end)..range.end };
        }
        let inside = self.inside_brackets(open..range.end);
        let after = (inside.end + 1).min(range.end)..range.end;
        let each = self.items(inside).into_iter().filter(|item| !item.is_empty()).collect();
        Arguments { each, after }
    }

    /// What is between the bracket that starts `range` and the one that closes it, to the end of
    /// `range` when none does.
    #[must_use]
    pub fn inside_brackets(&self, range: Range<usize>) -> Range<usize> {
        let inside = bracketed(self.words.get(range.clone()).unwrap_or_default());
        let start = (range.start + 1).min(range.end);
        start..start + inside.len()
    }

    /// The parts of `range` between its commas, not those inside brackets, the empty ones included.
    #[must_use]
    pub fn items(&self, range: Range<usize>) -> Vec<Range<usize>> {
        let mut start = range.start;
        between_commas(self.words.get(range).unwrap_or_default())
            .into_iter()
            .map(|item| {
                let found = start..start + item.len();
                start = found.end + 1;
                found
            })
            .collect()
    }

    /// The first word of `range` that is `mark`, inside brackets or not.
    #[must_use]
    pub fn mark_in(&self, mut range: Range<usize>, mark: &str) -> Option<usize> {
        range.find(|&at| self.is(at, mark))
    }

    /// What follows the first `name:` written in `range`, a property of a header included.
    #[must_use]
    pub fn inline_value(&self, range: Range<usize>, name: &str) -> Option<Range<usize>> {
        let at = range
            .clone()
            .find(|&at| at + 1 < range.end && name_of(self.words.get(at)) == Some(name) && self.is(at + 1, ":"))?;
        Some(at + 2..range.end)
    }

    /// As the engine does, drops the ends of line inside parentheses and those before a `{`.
    fn keep(&mut self, words: Vec<Token>, spans: Vec<Range<usize>>) {
        let mut parentheses = 0_usize;
        for (word, span) in words.into_iter().zip(spans) {
            match word.kind {
                // The byte order mark, which the engine refuses: what it precedes is read all the same.
                Kind::Other('\u{feff}') if span.start == 0 => continue,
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
                    if let Some(Entry { shape: Shape::Element { close, .. }, .. }) = self.entries.get_mut(closed) {
                        *close = Some(at);
                    }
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
                let shape = Shape::Element { head: at..end, tail: end..end, has_block, close: None };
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
                    Shape::Element { head, tail, has_block, .. } => {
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
    fn a_byte_order_mark_hides_nothing() {
        let tree = Tree::read("\u{feff}component X(a: number) {\n}");
        let [Entry { shape: Shape::Element { head, .. }, .. }] = tree.entries.as_slice() else { panic!("one element") };
        assert_eq!(tree.arguments(head.start + 1..head.end).each.len(), 1);
        assert_eq!(outline("\u{feff}width: 12"), ["0 width = 12"]);
    }

    #[test]
    fn a_line_in_parentheses_ends_nothing() {
        assert_eq!(outline("let a = (1,\n 2)\nb: 3"), ["0 let a = ( 1 , 2 )", "0 b = 3"]);
    }

    #[test]
    fn the_ends_of_line_left_out_come_back_once() {
        let kinds = |text: &str| {
            let tree = Tree::read(text);
            tree.words_by_line().iter().map(|(_, written)| (*written).to_owned()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(kinds("f(\n\n a: 1, // why\n b)\nbox\n\n{ }"), "f ( \n a : 1 , \n b ) \n box \n { }");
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
    fn a_block_keeps_where_it_closes() {
        let closes = |text: &str| {
            let tree = Tree::read(text);
            tree.entries
                .iter()
                .filter_map(|entry| match entry.shape {
                    Shape::Element { close, has_block: true, .. } => {
                        Some(close.and_then(|at| tree.words.get(at)).map(|word| word.line))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(closes("a {\n b {\n }\n}"), [Some(4), Some(3)]);
        assert_eq!(closes("a {\n b { }\n"), [None, Some(2)]);
    }

    #[test]
    fn the_arguments_of_a_call_are_cut_at_its_own_commas() {
        let shown = |text: &str| {
            let tree = Tree::read(text);
            let found = tree.arguments(0..tree.words.len());
            let each: Vec<String> = found.each.iter().map(|one| written(&tree, one)).collect();
            (each, written(&tree, &found.after))
        };
        let (each, after) = shown("F(a: (1,\n 2), [3, 4], , é) x: 1");
        assert_eq!(each, ["a : ( 1 , 2 )", "[ 3 , 4 ]", "é"]);
        assert_eq!(after, "x : 1");
        assert_eq!(shown("F x y"), (Vec::new(), "x y".to_owned()));
        assert_eq!(shown("F(a, b"), (vec!["a".to_owned(), "b".to_owned()], String::new()));
        assert_eq!(shown("F"), (Vec::new(), String::new()));
    }

    #[test]
    fn a_list_is_cut_at_its_own_commas_and_keeps_its_empty_items() {
        let tree = Tree::read("\u{feff}é: a, f(b, c), [d, e], ,\n");
        let items = tree.items(2..tree.words.len() - 1);
        let shown: Vec<String> = items.iter().map(|one| written(&tree, one)).collect();
        assert_eq!(shown, ["a", "f ( b , c )", "[ d , e ]", "", ""]);
        assert_eq!(tree.items(0..0), vec![0..0]);
    }

    #[test]
    fn what_is_in_brackets_ends_where_they_close() {
        let tree = Tree::read("(a (b) [c]) d");
        let inside = |range| written(&tree, &tree.inside_brackets(range));
        assert_eq!(inside(0..tree.words.len()), "a ( b ) [ c ]");
        assert_eq!(inside(0..3), "a (");
        assert_eq!(inside(1..tree.words.len()), "");
        assert_eq!(inside(0..0), "");
    }

    #[test]
    fn a_mark_is_the_first_one_written() {
        let tree = Tree::read("prop é = (a = b) ~s");
        let end = tree.words.len();
        assert_eq!(tree.mark_in(0..end, "="), Some(2));
        assert_eq!(tree.mark_in(3..end, "="), Some(5));
        assert_eq!(tree.mark_in(0..2, "="), None);
    }

    #[test]
    fn a_value_written_in_a_header_is_found() {
        let tree = Tree::read("\u{feff}box é show: page == wifi");
        let found = tree.inline_value(0..tree.words.len(), "show").map(|value| written(&tree, &value));
        assert_eq!(found.as_deref(), Some("page == wifi"));
        assert_eq!(tree.inline_value(0..tree.words.len(), "page"), None);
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
