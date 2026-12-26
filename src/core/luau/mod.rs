//! Reading of Luau code: its pieces without the texts here, its tree in [`tree`].

mod fault;
pub mod tree;

/// Words that follow a value: a `const` before one of them is a name.
const AFTER_VALUE: &[&str] = &["and", "do", "else", "elseif", "end", "or", "then", "until"];

/// What a piece of Luau source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// `--...` or `--[[...]]`.
    Comment,
    /// `[[...]]` or `[=[...]=]`.
    LongText,
    /// `"..."` or `'...'`.
    QuotedText,
    /// The rest, interpolated strings included, since they hold code.
    Code,
}

/// `text` with the content of its strings (`"..."`, `'...'`, `[[...]]`, `[=[...]=]`) and of its comments
/// (`--...`, `--[[...]]`) replaced by spaces: what is left is code. Lines keep their numbers. An
/// interpolated string is left as it is, since it holds code.
#[must_use]
pub fn code_only(text: &str) -> String {
    masked(text, |piece| piece != Piece::Code)
}

/// `text` with its long strings and its block comments replaced by spaces, as in [`code_only`], and its
/// other comments removed, so that two lines that differ by their comment are the same; the strings
/// between quotes stay.
#[must_use]
pub fn without_long_texts(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    for (kind, piece) in pieces(text) {
        match kind {
            Piece::Comment if !is_block_comment(piece) => {}
            Piece::Comment | Piece::LongText => push_spaces(&mut code, piece),
            Piece::QuotedText | Piece::Code => code.push_str(piece),
        }
    }
    code
}

/// Whether the comment `piece` is a `--[[...]]` one.
#[must_use]
pub fn is_block_comment(piece: &str) -> bool {
    piece.strip_prefix("--").and_then(long_bracket_length).is_some()
}

/// Whether `piece` is a text, interpolated ones included: its spaces and line ends count.
#[must_use]
pub fn is_text(kind: Piece, piece: &str) -> bool {
    matches!(kind, Piece::LongText | Piece::QuotedText) || (kind == Piece::Code && piece.starts_with('`'))
}

/// Whether `word` starts as a name does.
fn starts_name(word: &str) -> bool {
    word.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_')
}

/// Places, among the `words` of a code, of each `const` that opens a declaration, which is read like
/// `local`. `const` stays a name elsewhere: `t.const`, `const and x`.
#[must_use]
pub fn constant_declarations<'text>(words: impl IntoIterator<Item = &'text str>) -> Vec<usize> {
    let mut found = Vec::new();
    let (mut before, mut last) = ("", "");
    for (index, word) in words.into_iter().enumerate() {
        if last == "const" && !matches!(before, "." | ":") && starts_name(word) && !AFTER_VALUE.contains(&word) {
            found.push(index - 1);
        }
        (before, last) = (last, word);
    }
    found
}

/// `text` with its block comments written as line comments, so that each of their lines is read as one.
/// The code that follows a block comment on its last line is left out: it is no comment.
#[must_use]
pub fn with_line_comments(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    let mut after_block = false;
    for (kind, piece) in pieces(text) {
        if kind != Piece::Comment || !is_block_comment(piece) {
            if after_block && kind != Piece::Comment {
                push_spaces(&mut code, piece);
            } else {
                code.push_str(piece);
            }
            after_block = after_block && !piece.contains('\n');
            continue;
        }
        after_block = true;
        let opened = piece.trim_start_matches('-').trim_start_matches('[').trim_start_matches('=');
        let body = opened.strip_prefix('[').unwrap_or(opened);
        let closed = body.strip_suffix(']').map(|rest| rest.trim_end_matches('='));
        let body = closed.and_then(|rest| rest.strip_suffix(']')).unwrap_or(body);
        code.push_str("-- ");
        code.push_str(&body.replace('\n', "\n-- "));
    }
    code
}

/// Adds to `code` as many spaces as `piece` has letters, its line ends kept.
fn push_spaces(code: &mut String, piece: &str) {
    code.extend(piece.chars().map(|letter| if letter == '\n' { '\n' } else { ' ' }));
}

/// `text` with its strings replaced by spaces, as in [`code_only`]; the comments stay.
#[must_use]
pub fn without_strings(text: &str) -> String {
    masked(text, |piece| matches!(piece, Piece::LongText | Piece::QuotedText))
}

/// `text` with its long texts (`[[...]]`) replaced by spaces; the rest stays, the comments too.
#[must_use]
pub fn without_long_text_values(text: &str) -> String {
    masked(text, |piece| piece == Piece::LongText)
}

/// `text` with the pieces that `hides` accepts replaced by spaces. Lines keep their numbers.
fn masked(text: &str, hides: impl Fn(Piece) -> bool) -> String {
    let mut code = String::with_capacity(text.len());
    for (kind, piece) in pieces(text) {
        if hides(kind) {
            push_spaces(&mut code, piece);
        } else {
            code.push_str(piece);
        }
    }
    code
}

/// `text` cut into comments, strings and code, in order; code comes one character at a time,
/// interpolated strings in one piece.
pub fn pieces(text: &str) -> impl Iterator<Item = (Piece, &str)> {
    cut(text, |rest| rest.char_indices().nth(1).map_or(rest.len(), |(position, _)| position))
}

/// Like [`pieces`], but code comes in runs, which end at the latest where a comment or a string may start.
pub(crate) fn runs(text: &str) -> impl Iterator<Item = (Piece, &str)> {
    cut(text, |rest| {
        let end = rest.bytes().skip(1).position(|byte| matches!(byte, b'-' | b'[' | b'"' | b'\'' | b'`'));
        end.map_or(rest.len(), |position| position + 1)
    })
}

/// `text` cut into comments, strings and code; `code_length` tells how much of the code that starts a text to take.
fn cut(text: &str, code_length: impl Fn(&str) -> usize) -> impl Iterator<Item = (Piece, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let first = rest.chars().next()?;
        let (length, kind) = match first {
            '-' if rest.starts_with("--") => (comment_length(rest), Piece::Comment),
            '[' => long_bracket_length(rest).map_or((1, Piece::Code), |length| (length, Piece::LongText)),
            '"' | '\'' => (quoted_length(rest, first), Piece::QuotedText),
            '`' => (interpolated_length(rest), Piece::Code),
            _ => (code_length(rest), Piece::Code),
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        rest = after;
        Some((kind, piece))
    })
}

/// Length of the comment that starts `text`.
fn comment_length(text: &str) -> usize {
    let block = text.strip_prefix("--").and_then(long_bracket_length).map(|length| length + 2);
    block.unwrap_or_else(|| text.find('\n').unwrap_or(text.len()))
}

/// Length of the `[[...]]` or `[=[...]=]` that starts `text`, to the end of `text` when it is not closed;
/// `None` when a lone `[` starts it.
fn long_bracket_length(text: &str) -> Option<usize> {
    let after = text.strip_prefix('[')?;
    let content = after.trim_start_matches('=').strip_prefix('[')?;
    let opening = text.len() - content.len();
    let closing = format!("]{}]", "=".repeat(opening - 2));
    Some(content.find(&closing).map_or(text.len(), |position| opening + position + closing.len()))
}

/// Length of the string between two `quote` that starts `text`, which ends with its line when it is not closed.
fn quoted_length(text: &str, quote: char) -> usize {
    let (mut escaped, mut skipping) = (false, false);
    for (position, letter) in text.char_indices().skip(1) {
        match letter {
            // `\z` skips the spaces and line ends that follow it.
            _ if skipping && letter.is_whitespace() => continue,
            'z' if escaped => {
                (escaped, skipping) = (false, true);
                continue;
            }
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' => return position,
            _ if letter == quote => return position + 1,
            _ => {}
        }
        skipping = false;
    }
    text.len()
}

/// Length of the interpolated string that starts `text`: the texts inside its `{...}` may hold
/// backquotes too. It ends with its line when it is not closed.
fn interpolated_length(text: &str) -> usize {
    // How many `{` are open in each of the strings open inside one another.
    let mut around = Vec::new();
    let mut depth = 0_usize;
    let mut position = 1;
    let mut escaped = false;
    while let Some(letter) = text.get(position..).and_then(|after| after.chars().next()) {
        let rest = text.get(position..).unwrap_or_default();
        let mut length = rest.char_indices().nth(1).map_or(rest.len(), |(next, _)| next);
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            '`' | '\n' if depth == 0 => {
                // The end of a line ends all the strings that no `{` holds open.
                length = usize::from(letter == '`');
                match around.pop() {
                    Some(outer) => depth = outer,
                    None => return position + length,
                }
            }
            '"' | '\'' if depth > 0 => length = quoted_length(rest, letter),
            '`' => around.push(std::mem::take(&mut depth)),
            _ => {}
        }
        position += length;
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_hold_the_same_code_as_pieces() {
        let joined = |cut: &mut dyn Iterator<Item = (Piece, &'static str)>| {
            let mut found: Vec<(Piece, String)> = Vec::new();
            for (kind, piece) in cut {
                match found.last_mut() {
                    Some((Piece::Code, code)) if kind == Piece::Code => code.push_str(piece),
                    _ => found.push((kind, piece.to_owned())),
                }
            }
            found
        };
        let text = "é = a - b[1] -- é\nc = `{d}'` .. \"-\" --[[ e\n]] f[=[g]=][[h]]'i\n-";
        assert_eq!(joined(&mut runs(text)), joined(&mut pieces(text)));
        assert_eq!(runs("ab = c").count(), 1);
    }

    #[test]
    fn strings_and_comments_become_spaces() {
        assert_eq!(code_only("a = \"x -- y\" b"), format!("a = {} b", " ".repeat(8)));
        assert_eq!(code_only("a = 'it\\'s' b"), format!("a = {} b", " ".repeat(7)));
        assert_eq!(code_only("a -- [[ note\nb"), format!("a {}\nb", " ".repeat(10)));
    }

    #[test]
    fn long_strings_and_block_comments_keep_their_lines() {
        assert_eq!(code_only("a = [[\nM=1\n]] b"), "a =   \n   \n   b");
        assert_eq!(code_only("a = [=[\n]]\n]=] b"), "a =    \n  \n    b");
        assert_eq!(code_only("--[[\nM=1\n]]\nb"), "    \n   \n  \nb");
    }

    #[test]
    fn indexes_interpolated_and_unclosed_texts_are_read() {
        assert_eq!(code_only("a[b[1]] = c"), "a[b[1]] = c");
        assert_eq!(code_only("a = `{_G.x} -- é`"), "a = `{_G.x} -- é`");
        assert_eq!(code_only("a = `{`{`\"`}`}` \"b\"\nc"), "a = `{`{`\"`}`}`    \nc");
        assert_eq!(code_only("a = `{`b\n\"c\"}`\"d\""), "a = `{`b\n\"c\"}`   ");
        let deep = "`{".repeat(200_000);
        assert_eq!(code_only(&deep), deep);
        assert_eq!(code_only("a = \"é\nb"), "a =   \nb");
        assert_eq!(code_only("a = [[é\nb"), "a =    \n ");
    }

    #[test]
    fn const_is_a_name_unless_it_declares() {
        let places = |code: &str| constant_declarations(code.split(' '));
        assert_eq!(places("const x = 1 const function f ( )"), [0, 4]);
        assert_eq!(places("y = t . const z = 1"), Vec::<usize>::new());
        assert_eq!(places("if const then x = const or y end"), Vec::<usize>::new());
    }

    #[test]
    fn block_comments_become_line_comments_without_the_code_after_them() {
        assert_eq!(with_line_comments("a --[[ x\ny ]] b\nc"), "a --  x\n-- y   \nc");
        assert_eq!(with_line_comments("--[=[ x ]=] b -- z"), "--  x    -- z");
        assert_eq!(without_strings(&with_line_comments("--[[x]] [[\ny]] b\nc")), "-- x   \n    b\nc");
    }

    #[test]
    fn each_reading_hides_its_own_pieces() {
        let text = "a = [[x]] .. \"y\" -- z";
        assert_eq!(without_long_texts(text), "a =       .. \"y\" ");
        assert_eq!(without_long_texts("a --[[ x\n]] b"), "a       \n   b");
        assert_eq!(without_strings(text), "a =       ..     -- z");
    }
}
