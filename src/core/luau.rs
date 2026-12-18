//! Reading of Luau code without its texts.

/// `text` with the content of its strings (`"..."`, `'...'`, `[[...]]`, `[=[...]=]`) and of its comments
/// (`--...`, `--[[...]]`) replaced by spaces: what is left is code. Lines keep their numbers. An
/// interpolated string is left as it is, since it holds code.
#[must_use]
pub fn code_only(text: &str) -> String {
    let mut code = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let (length, hidden) = match first {
            '-' if rest.starts_with("--") => (comment_length(rest), true),
            '[' => long_bracket_length(rest).map_or((1, false), |length| (length, true)),
            '"' | '\'' => (quoted_length(rest, first), true),
            '`' => (quoted_length(rest, first), false),
            _ => (rest.char_indices().nth(1).map_or(rest.len(), |(position, _)| position), false),
        };
        let (piece, after) = rest.split_at_checked(length).unwrap_or((rest, ""));
        if hidden {
            code.extend(piece.chars().map(|letter| if letter == '\n' { '\n' } else { ' ' }));
        } else {
            code.push_str(piece);
        }
        rest = after;
    }
    code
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
    let mut escaped = false;
    for (position, letter) in text.char_indices().skip(1) {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '\n' => return position,
            _ if letter == quote => return position + 1,
            _ => {}
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(code_only("a = \"é\nb"), "a =   \nb");
        assert_eq!(code_only("a = [[é\nb"), "a =    \n ");
    }
}
