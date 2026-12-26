//! Tokens of a `.plm` scene: the words and marks, with the reads made inside the holes of texts.
//!
//! [`tokens`] cuts a scene like the engine does; [`tree`] builds on it. [`split_tokens`] is the cut of the
//! readers that count on `.7`, `$` and `win[i].screen` coming as several words: the same words otherwise.

pub mod tree;

use crate::core::luau::Piece;
use std::ops::Range;

/// What a token is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// A name, dots included (`label.width`).
    Name(String),
    /// A text between quotes.
    Text {
        /// What is between the quotes, as written.
        written: String,
        /// The tokens written in its holes (`{n}`).
        holes: Vec<Token>,
    },
    /// `#fff`, as written.
    Colour(String),
    /// `12`, `250ms`, `50%`, as written.
    Number(String),
    /// An operator or a mark.
    Mark(&'static str),
    /// The end of a line.
    Line,
    /// A character the engine refuses, kept so that nothing of the text is lost.
    Other(char),
}

/// A token and the line it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: Kind,
    /// Its line, from 1.
    pub line: usize,
}

/// The marks, the longest first.
const MARKS: &[&str] = &[
    "==", "!=", "<=", ">=", "&&", "||", "..", "->", "{", "}", "(", ")", "[", "]", ",", ";", ":", "=", "~", "+", "-",
    "*", "/", "%", "<", ">", "!", "?", "|", "&", ".",
];

/// The name that `token` is.
#[must_use]
pub fn name_of(token: Option<&Token>) -> Option<&str> {
    match token.map(|found| &found.kind) {
        Some(Kind::Name(name)) => Some(name),
        _ => None,
    }
}

/// Whether `token` is `mark`.
#[must_use]
pub fn is_mark(token: Option<&Token>, mark: &str) -> bool {
    matches!(token.map(|found| &found.kind), Some(Kind::Mark(found)) if *found == mark)
}

/// What is written between the quotes of `token`.
#[must_use]
pub fn written(token: Option<&Token>) -> Option<&str> {
    match token.map(|found| &found.kind) {
        Some(Kind::Text { written, .. }) => Some(written),
        _ => None,
    }
}

/// The parts of `list` between its commas, not those inside brackets.
#[must_use]
pub fn between_commas(list: &[Token]) -> Vec<&[Token]> {
    let mut depth = 0_usize;
    list.split(|token| {
        match token.kind {
            Kind::Mark("(" | "[") => depth += 1,
            Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && token.kind == Kind::Mark(",")
    })
    .collect()
}

/// What is between the bracket that starts `list` and the one that closes it.
#[must_use]
pub fn bracketed(list: &[Token]) -> &[Token] {
    let mut depth = 0_usize;
    let closing = list.iter().position(|token| {
        match token.kind {
            Kind::Mark("(" | "[") => depth += 1,
            Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0
    });
    list.get(1..closing.unwrap_or(list.len())).unwrap_or_default()
}

/// A number as written among the words, its `%` apart.
#[must_use]
pub fn spaced(number: &str) -> String {
    number.strip_suffix('%').map_or_else(|| number.to_owned(), |number| format!("{number} %"))
}

fn is_name_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// How the words are cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// As the engine does.
    Engine,
    /// `.7` is a dot and a number, `$` is dropped, the `.screen` of `win[i].screen` is a dot and a name,
    /// a text goes over the ends of lines and an unknown character is dropped.
    Split,
}

impl Cut {
    fn is_letter(self, letter: char) -> bool {
        is_name_letter(letter) || (self == Self::Engine && letter == '$')
    }
}

/// The words of a text with their places: `spans[n]` is where `words[n]` is, in bytes.
#[derive(Debug, Default)]
struct Lexed {
    words: Vec<Token>,
    spans: Vec<Range<usize>>,
    comments: Vec<Range<usize>>,
    /// The words that are a text whose closing quote is missing on their line.
    unclosed: Vec<usize>,
}

/// The tokens of `text` as the engine cuts them, without its `//` comments.
#[must_use]
pub fn tokens(text: &str) -> Vec<Token> {
    lex(text, Cut::Engine).words
}

/// The tokens of `text` with `.7`, `$` and the member after a `]` in several words.
#[must_use]
pub fn split_tokens(text: &str) -> Vec<Token> {
    lex(text, Cut::Split).words
}

fn lex(text: &str, cut: Cut) -> Lexed {
    let mut found = Lexed::default();
    let mut rest = text;
    let mut line = 1;
    // Where the line ends, kept: looking for it at each text would read a long line again and again.
    let mut line_end = 0;
    while let Some(first) = rest.chars().next() {
        let start = text.len() - rest.len();
        if line_end <= start {
            line_end = rest.find('\n').map_or(text.len(), |length| start + length);
        }
        let written_to = |length: usize| rest.get(..length).unwrap_or_default().to_owned();
        let starts_part =
            |part: Option<&str>| part.and_then(|part| part.chars().next()).is_some_and(|letter| cut.is_letter(letter));
        let is_member = cut == Cut::Engine
            && first == '.'
            && is_mark(found.words.last(), "]")
            && starts_part(rest.get(1..))
            && !rest.get(1..).unwrap_or_default().starts_with(|letter: char| letter.is_ascii_digit());
        let is_fraction = cut == Cut::Engine
            && first == '.'
            && rest.get(1..).is_some_and(|after| after.starts_with(|letter: char| letter.is_ascii_digit()));
        let (length, kind) = if first == '\n' {
            (1, Some(Kind::Line))
        } else if rest.starts_with("//") {
            let length = line_end - start;
            found.comments.push(start..start + length);
            (length, None)
        } else if first == '"' {
            let reach = match cut {
                Cut::Engine => line_end - start,
                Cut::Split => rest.len(),
            };
            let within = rest.get(..reach).unwrap_or_default();
            let closed = closing_quote(within);
            if closed.is_none() {
                found.unclosed.push(found.words.len());
            }
            let length = closed.unwrap_or(within.len());
            let quoted = rest.get(..length).unwrap_or_default();
            let written = quoted.trim_matches('"').to_owned();
            (length, Some(Kind::Text { written, holes: holes(quoted, line, cut) }))
        } else if first == '#' {
            let length = word_length(rest, 1, Cut::Split);
            (length, Some(Kind::Colour(written_to(length))))
        } else if first.is_ascii_digit() || is_fraction {
            let length = number_length(rest);
            (length, Some(Kind::Number(written_to(length))))
        } else if cut.is_letter(first) || is_member {
            let length = dotted_length(rest, usize::from(is_member), cut);
            (length, rest.get(..length).map(|name| Kind::Name(name.to_owned())))
        } else if let Some(mark) = MARKS.iter().find(|mark| rest.starts_with(**mark)) {
            (mark.len(), Some(Kind::Mark(mark)))
        } else {
            let is_kept = cut == Cut::Engine && !first.is_whitespace();
            (first.encode_utf8(&mut [0; 4]).len(), is_kept.then_some(Kind::Other(first)))
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        if let Some(kind) = kind {
            found.words.push(Token { kind, line });
            found.spans.push(start..start + piece.len());
        }
        line += piece.matches('\n').count();
        rest = after;
    }
    found
}

/// Length of the letters of a name that starts `text` at byte `from`.
fn word_length(text: &str, from: usize, cut: Cut) -> usize {
    text.get(from..).and_then(|rest| rest.find(|letter| !cut.is_letter(letter))).map_or(text.len(), |end| from + end)
}

/// Length of the number that starts `text` (`12`, `.7`), its unit and decimals included, but not a range
/// (`0..3`).
fn number_length(text: &str) -> usize {
    let whole = word_length(text, usize::from(text.starts_with('.')), Cut::Split);
    let end = match text.get(whole..).and_then(|rest| rest.strip_prefix('.')) {
        Some(decimals) if decimals.starts_with(|letter: char| letter.is_ascii_digit()) => {
            word_length(text, whole + 1, Cut::Split)
        }
        _ => whole,
    };
    end + usize::from(text.get(end..).is_some_and(|rest| rest.starts_with('%')))
}

/// Length of the name that starts `text`, with its parts after a dot; its first letter is at byte `from`.
fn dotted_length(text: &str, from: usize, cut: Cut) -> usize {
    let mut length = word_length(text, from, cut);
    while text
        .get(length..)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|part| part.starts_with(|letter| cut.is_letter(letter)))
    {
        length = word_length(text, length + 1, cut);
    }
    length
}

/// The pieces of a scene: its `//` comments, its texts between quotes and the rest.
pub fn scene_pieces(text: &str) -> impl Iterator<Item = (Piece, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let (kind, length) = if rest.is_empty() {
            return None;
        } else if rest.starts_with("//") {
            (Piece::Comment, rest.find('\n').unwrap_or(rest.len()))
        } else if rest.starts_with('"') {
            (Piece::QuotedText, text_length(rest))
        } else {
            let quote = rest.find('"').unwrap_or(rest.len());
            (Piece::Code, rest.find("//").map_or(quote, |comment| comment.min(quote)))
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        rest = after;
        Some((kind, piece))
    })
}

/// Where the text between quotes that starts `text` ends, after its closing quote.
fn closing_quote(text: &str) -> Option<usize> {
    let mut escaped = false;
    for (position, letter) in text.char_indices().skip(1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(position + 1),
            _ => {}
        }
    }
    None
}

/// Length of the text between quotes that starts `text`, to its end when it is not closed.
fn text_length(text: &str) -> usize {
    closing_quote(text).unwrap_or(text.len())
}

/// The tokens of the holes of `quoted`: `{n}` and `{?…{n}…}`, not the braces written twice.
fn holes(quoted: &str, line: usize, cut: Cut) -> Vec<Token> {
    let mut found = Vec::new();
    let mut rest = quoted;
    while let Some(start) = rest.find('{') {
        rest = rest.get(start + 1..).unwrap_or_default();
        if let Some(after) = rest.strip_prefix('{').or_else(|| rest.strip_prefix('?')) {
            // A real brace, or an optional span: its holes are found by the next turns.
            rest = after;
            continue;
        }
        let Some(end) = rest.find('}') else { break };
        let (hole, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
        found.extend(lex(hole, cut).words.into_iter().map(|token| Token { line, ..token }));
        rest = after;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tokens: &[Token]) -> Vec<(usize, String)> {
        tokens
            .iter()
            .flat_map(|token| match &token.kind {
                Kind::Name(name) => vec![(token.line, name.clone())],
                Kind::Text { holes, .. } => names(holes),
                _ => Vec::new(),
            })
            .collect()
    }

    #[test]
    fn numbers_and_colours_keep_what_is_written() {
        for (first, second) in [("456, 64", "456, 36"), ("2 * A", "3 * A"), ("~0ms", "~400ms"), ("#fff", "#ff0")] {
            assert_ne!(tokens(first), tokens(second), "{first} and {second}");
        }
    }

    #[test]
    fn words_are_cut_like_the_engine_does() {
        let words = |text: &str| tokens(text).into_iter().map(|token| token.kind).collect::<Vec<_>>();
        assert_eq!(words("50% .7"), [Kind::Number("50%".into()), Kind::Number(".7".into())]);
        assert_eq!(words("ws.$i.a $b"), [Kind::Name("ws.$i.a".into()), Kind::Name("$b".into())]);
        assert_eq!(words("w[i].screen.x").last(), Some(&Kind::Name(".screen.x".into())));
        assert_eq!(words("0..7")[1], Kind::Mark(".."));
    }

    #[test]
    fn the_split_cut_keeps_fractions_holes_and_members_apart() {
        let words = |text: &str| split_tokens(text).into_iter().map(|token| token.kind).collect::<Vec<_>>();
        assert_eq!(words("50% .7"), [Kind::Number("50%".into()), Kind::Mark("."), Kind::Number("7".into())]);
        assert_eq!(words("$b"), [Kind::Name("b".into())]);
        assert_eq!(words("] .screen")[1..], [Kind::Mark("."), Kind::Name("screen".into())]);
    }

    #[test]
    fn names_are_read_outside_comments_and_in_holes_only() {
        let found = names(&tokens("a.b: 1.5 // c\nx \"y {z} {{w}} {? {v}}\" #fff 0..n\n"));
        let found: Vec<(usize, &str)> = found.iter().map(|(line, name)| (*line, name.as_str())).collect();
        assert_eq!(found, [(1, "a.b"), (2, "x"), (2, "z"), (2, "v"), (2, "n")]);
    }
}
