//! The statements of a scene: its words grouped as written, a line that goes on joined to the next
//! and what is between brackets kept whole, which the entries of the tree do not do.

use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token, split_tokens};

/// The words of one statement, with the mark that ends it: `{`, `}`, or nothing.
pub(in crate::model) type Statement = (Vec<Token>, Option<&'static str>);

/// The statements of `all`, each with the mark that ends it: `{`, `}`, or nothing (`;`, a line).
pub(in crate::model) fn statements(all: &[Token]) -> Vec<Statement> {
    let mut found = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    let mut depth = 0_usize;
    for (position, token) in all.iter().enumerate() {
        match &token.kind {
            Kind::Mark(mark @ ("{" | "}")) if depth == 0 => {
                found.push((std::mem::take(&mut current), Some(*mark)));
            }
            Kind::Mark(";") if depth == 0 => found.push((std::mem::take(&mut current), None)),
            Kind::Line => {
                let next = all.iter().skip(position + 1).find(|later| later.kind != Kind::Line);
                let goes_on = |mark: &Kind| matches!(mark, Kind::Mark(mark) if !matches!(*mark, ")" | "]" | "{" | "}" | ";" | "~"));
                // `->` closes the declaration of an event: nothing follows it.
                let open = current.last().is_some_and(|last| goes_on(&last.kind) && last.kind != Kind::Mark("->"))
                    || next.is_some_and(|later| goes_on(&later.kind) || later.kind == Kind::Mark("{"));
                if depth == 0 && !open {
                    found.push((std::mem::take(&mut current), None));
                }
            }
            kind => {
                match kind {
                    Kind::Mark("(" | "[") => depth += 1,
                    Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
                    _ => {}
                }
                current.push(token.clone());
            }
        }
    }
    found.push((current, None));
    found
}

/// The words of `tree` as [`split_tokens`] cuts them.
pub(in crate::model) fn split_words(tree: &Tree<'_>) -> Vec<Token> {
    let mut found = Vec::with_capacity(tree.words.len());
    for (word, written) in tree.words_by_line() {
        split_word(word, written, &mut found);
    }
    found
}

/// Adds `word` of a tree, written `written`, to `found` as [`split_tokens`] cuts it: only those the two
/// cuts see differently (`$`, `.7`, `].x`, holes, refused characters) are cut again.
pub(in crate::model) fn split_word(word: Token, written: &str, found: &mut Vec<Token>) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(single_lines(split_words(&Tree::read(text))), single_lines(split_tokens(text)), "{text}");
        }
    }
}
