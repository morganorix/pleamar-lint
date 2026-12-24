//! Tokens of a `.plm` scene: the words and marks, with the reads made inside the holes of texts.

use crate::core::luau::Piece;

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
    /// `12`, `250ms`, as written.
    Number(String),
    /// An operator or a mark.
    Mark(&'static str),
    /// The end of a line.
    Line,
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

fn is_name_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

/// The tokens of `text`, without its `//` comments.
#[must_use]
pub fn tokens(text: &str) -> Vec<Token> {
    let mut found = Vec::new();
    let mut rest = text;
    let mut line = 1;
    while let Some(first) = rest.chars().next() {
        let written_to = |length: usize| rest.get(..length).unwrap_or_default().to_owned();
        let (length, kind) = if first == '\n' {
            (1, Some(Kind::Line))
        } else if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), None)
        } else if first == '"' {
            let length = text_length(rest);
            let quoted = rest.get(..length).unwrap_or_default();
            let written = quoted.trim_matches('"').to_owned();
            (length, Some(Kind::Text { written, holes: holes(quoted, line) }))
        } else if first == '#' {
            let length = word_length(rest, 1);
            (length, Some(Kind::Colour(written_to(length))))
        } else if first.is_ascii_digit() {
            let length = number_length(rest);
            (length, Some(Kind::Number(written_to(length))))
        } else if is_name_letter(first) {
            let length = dotted_length(rest);
            (length, rest.get(..length).map(|name| Kind::Name(name.to_owned())))
        } else {
            match MARKS.iter().find(|mark| rest.starts_with(**mark)) {
                Some(mark) => (mark.len(), Some(Kind::Mark(mark))),
                None => (first.encode_utf8(&mut [0; 4]).len(), None),
            }
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        if let Some(kind) = kind {
            found.push(Token { kind, line });
        }
        line += piece.matches('\n').count();
        rest = after;
    }
    found
}

/// Length of the letters of a name that starts `text` at byte `from`.
fn word_length(text: &str, from: usize) -> usize {
    text.get(from..).and_then(|rest| rest.find(|letter| !is_name_letter(letter))).map_or(text.len(), |end| from + end)
}

/// Length of the number that starts `text`, its unit and decimals included, but not a range (`0..3`).
fn number_length(text: &str) -> usize {
    let whole = word_length(text, 0);
    match text.get(whole..).and_then(|rest| rest.strip_prefix('.')) {
        Some(decimals) if decimals.starts_with(|letter: char| letter.is_ascii_digit()) => word_length(text, whole + 1),
        _ => whole,
    }
}

/// Length of the name that starts `text`, with its parts after a dot.
fn dotted_length(text: &str) -> usize {
    let mut length = word_length(text, 0);
    while text
        .get(length..)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|part| part.starts_with(is_name_letter))
    {
        length = word_length(text, length + 1);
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

/// Length of the text between quotes that starts `text`, to its end when it is not closed.
fn text_length(text: &str) -> usize {
    let mut escaped = false;
    for (position, letter) in text.char_indices().skip(1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return position + 1,
            _ => {}
        }
    }
    text.len()
}

/// The tokens of the holes of `quoted`: `{n}` and `{?…{n}…}`, not the braces written twice.
fn holes(quoted: &str, line: usize) -> Vec<Token> {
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
        found.extend(tokens(hole).into_iter().map(|token| Token { line, ..token }));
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
    fn names_are_read_outside_comments_and_in_holes_only() {
        let found = names(&tokens("a.b: 1.5 // c\nx \"y {z} {{w}} {? {v}}\" #fff 0..n\n"));
        let found: Vec<(usize, &str)> = found.iter().map(|(line, name)| (*line, name.as_str())).collect();
        assert_eq!(found, [(1, "a.b"), (2, "x"), (2, "z"), (2, "v"), (2, "n")]);
    }
}
