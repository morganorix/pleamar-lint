//! What `--fix` corrects in the text of one file. Pure logic: the proof and the writing are elsewhere.

use crate::core::layout::{Layout, Syntax, layout};
use crate::core::luau::{Piece, pieces};
use crate::model::exception::MARKER;
use std::collections::{BTreeMap, BTreeSet};

/// What `--fix` may correct of the faults of a rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fixer {
    /// Spaces and tabulations at the end of a line.
    TrailingSpace,
    /// Several Luau statements on one line, as `SameLineStatement` says.
    SameLine,
}

/// The faults of one line that may be corrected.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    /// A `whitespace` fault at the end of the line, and whether removing it is enough.
    pub trim: Vec<bool>,
    /// Rules whose exception silences no fault.
    pub useless: BTreeSet<String>,
    /// Number of `SameLineStatement` faults.
    pub split: usize,
}

/// A corrected text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixed {
    /// The new text.
    pub text: String,
    /// Faults corrected.
    pub faults: usize,
}

/// `text` with the faults of `wanted` (by line number, from 1) corrected where it is safe. The
/// lines whose trimmed text is in `noted` (the baseline) keep their code and comment.
#[must_use]
pub fn fixed(syntax: Syntax, text: &str, wanted: &BTreeMap<usize, Wanted>, noted: &BTreeSet<&str>) -> Fixed {
    let layouts = layout(syntax, text);
    let mut result = Fixed { text: String::with_capacity(text.len()), faults: 0 };
    let mut previous = "";
    // Whether the line above, once corrected, still holds an exception.
    let mut marked = false;
    for (number, (whole, at)) in (1..).zip(text.split_inclusive('\n').zip(layouts)) {
        let content = whole.strip_suffix('\n').unwrap_or(whole);
        let content = content.strip_suffix('\r').unwrap_or(content);
        let ending = whole.get(content.len()..).unwrap_or_default();
        let above = std::mem::replace(&mut previous, content);
        let marked_above = std::mem::replace(&mut marked, content.contains(MARKER));
        let Some(wanted) = wanted.get(&number) else {
            result.text.push_str(whole);
            continue;
        };
        let is_noted = noted.contains(content.trim());
        let mut line = content.to_owned();
        if !is_noted && let Some(kept) = without_exception(syntax, content, at, &wanted.useless) {
            // A line after `\` belongs to the command above; under another exception, removing the
            // line would let that exception silence the next one.
            if !kept.is_empty() {
                line = kept;
                result.faults += 1;
            } else if !above.ends_with('\\') && !marked_above {
                result.faults += 1;
                marked = false;
                continue;
            }
        }
        if !wanted.trim.is_empty() && !at.keeps_end {
            let trimmed = line.trim_end_matches([' ', '\t']);
            // Without its space, `\ ` would join the next line.
            let backslashes = trimmed.len() - trimmed.trim_end_matches('\\').len();
            if trimmed.len() < line.len() && backslashes % 2 == 0 {
                line.truncate(trimmed.len());
                result.faults += wanted.trim.iter().filter(|enough| **enough || !line.contains('\t')).count();
            }
        }
        // An exception covers its line and the next one: splitting would move what it covers.
        marked = line.contains(MARKER);
        let is_covered = marked || marked_above;
        if wanted.split > 0 && syntax == Syntax::Luau && !at.starts_inside && !is_noted && !is_covered {
            let (places, is_partial) = statement_starts(&line);
            if !places.is_empty() {
                let indentation: String = line.chars().take_while(|letter| matches!(letter, ' ' | '\t')).collect();
                let newline = if ending == "\r\n" || text.contains("\r\n") { "\r\n" } else { "\n" };
                let mut start = 0;
                for place in places {
                    result.text.push_str(line.get(start..place).unwrap_or_default().trim_end());
                    result.text.push_str(newline);
                    result.text.push_str(&indentation);
                    start = place;
                }
                line = line.get(start..).unwrap_or_default().to_owned();
                if !is_partial {
                    result.faults += wanted.split;
                }
            }
        }
        result.text.push_str(&line);
        result.text.push_str(ending);
    }
    result
}

/// The line without the comment that allows a rule of `useless`; empty when nothing is left of it,
/// `None` when it must stay.
fn without_exception(syntax: Syntax, line: &str, at: Layout, useless: &BTreeSet<String>) -> Option<String> {
    let start = at.comment?;
    let (code, comment) = line.split_at_checked(start)?;
    let token = match syntax {
        Syntax::Scene => "//",
        Syntax::Luau => "--",
        Syntax::Shell => "#",
    };
    let (before, after) = comment.split_once(MARKER)?;
    let rule = after.split_whitespace().next()?;
    // A second marker in the same comment would start to count.
    if !useless.contains(rule) || after.contains(MARKER) {
        return None;
    }
    let note = before.trim_end_matches(|letter: char| letter.is_whitespace() || "-/#".contains(letter));
    if note.len() > token.len() { Some(format!("{code}{note}")) } else { Some(code.trim_end().to_owned()) }
}

/// Words after which no statement can start.
const OPEN_WORDS: [&str; 16] = [
    "and", "const", "do", "else", "elseif", "export", "for", "if", "in", "local", "not", "or", "repeat", "then",
    "type", "while",
];
/// Words that only a statement starts with.
const STATEMENT_WORDS: [&str; 8] = ["break", "continue", "for", "if", "local", "repeat", "return", "while"];
/// Words that never are the name that starts an assignment or a call.
const OTHER_WORDS: [&str; 13] =
    ["and", "do", "else", "elseif", "end", "false", "function", "in", "nil", "or", "then", "true", "until"];
/// What a value surely follows.
const BEFORE_VALUE: [&str; 9] = ["=", "(", "{", "[", ",", "return", "and", "or", ".."];
/// What may follow the name that starts an assignment or a call.
const AFTER_TARGET: [&str; 14] = ["=", "(", ".", ":", "[", ",", "+=", "-=", "*=", "/=", "//=", "%=", "^=", "..="];
/// Marks of more than one character, the longest first.
const LONG_MARKS: [&str; 17] =
    ["...", "..=", "//=", "==", "~=", "<=", ">=", "..", "::", "->", "+=", "-=", "*=", "/=", "%=", "^=", "//"];

/// `(byte, word)` of the code of `line`; a text is the word `"`.
fn words(line: &str) -> Vec<(usize, &str)> {
    let mut found: Vec<(usize, &str)> = Vec::new();
    let mut place = 0;
    let mut taken = 0;
    for (kind, piece) in pieces(line) {
        let start = place;
        place += piece.len();
        if start < taken || kind == Piece::Comment || piece.trim().is_empty() {
            continue;
        }
        if kind != Piece::Code || piece.starts_with('`') {
            found.push((start, "\""));
            continue;
        }
        let rest = line.get(start..).unwrap_or_default();
        let name = rest.find(|letter: char| !(letter.is_alphanumeric() || letter == '_')).unwrap_or(rest.len());
        let length = if name > 0 {
            name
        } else {
            LONG_MARKS.iter().find(|mark| rest.starts_with(**mark)).map_or(piece.len(), |mark| mark.len())
        };
        taken = start + length;
        found.push((start, rest.get(..length).unwrap_or_default()));
    }
    found
}

fn is_name(word: &str) -> bool {
    word.starts_with(|letter: char| letter.is_alphabetic() || letter == '_')
}

/// Whether an expression or a statement may end with `word`.
fn may_end(word: &str) -> bool {
    matches!(word, ")" | "]" | "}" | "\"")
        || (word.starts_with(|letter: char| letter.is_alphanumeric() || letter == '_')
            && !OPEN_WORDS.contains(&word)
            && !matches!(word, "function" | "return" | "until"))
}

/// The bytes of `line` where a new statement surely starts, outside every bracket and block of
/// the line, and whether some were left: inside one, or of a form that is not cut.
fn statement_starts(line: &str) -> (Vec<usize>, bool) {
    let words = words(line);
    let (mut places, mut is_partial) = (Vec::new(), false);
    let mut depth = 0_usize;
    for (index, &(place, word)) in words.iter().enumerate() {
        let before = index.checked_sub(1).and_then(|before| words.get(before)).map_or("", |found| found.1);
        let after = words.get(index + 1).map_or("", |found| found.1);
        let is_attributed = index >= 2 && words.get(index - 2).is_some_and(|found| found.1 == "@");
        let starts = may_end(before)
            && !is_attributed
            && (STATEMENT_WORDS.contains(&word)
                || (word == "function" && is_name(after))
                || (is_name(word)
                    && !OPEN_WORDS.contains(&word)
                    && !OTHER_WORDS.contains(&word)
                    && AFTER_TARGET.contains(&after)));
        if starts {
            if depth == 0 {
                places.push(place);
            } else {
                is_partial = true;
            }
        } else if may_end(before) && !is_attributed && is_name(word) && !OTHER_WORDS.contains(&word) {
            is_partial = true;
        }
        match word {
            // A conditional value has no `end`.
            "if" if BEFORE_VALUE.contains(&before) => {}
            "(" | "[" | "{" | "function" | "if" | "do" | "repeat" => depth += 1,
            ")" | "]" | "}" | "end" | "until" => match depth.checked_sub(1) {
                Some(less) => depth = less,
                // The line closes what was opened above: what follows cannot be placed.
                None => return (places, true),
            },
            _ => {}
        }
    }
    (places, is_partial)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(line: &str) -> usize {
        statement_starts(line).0.len()
    }

    #[test]
    fn statements_are_told_apart_only_where_sure() {
        for line in [
            "a = 1 b = 2",
            "f(a) g.h(b)",
            "local a = x local b",
            "x() return x",
            "f() function g() end",
            "f() continue",
            "a = if b then c else d e = f",
        ] {
            assert_eq!(starts(line), 1, "{line}");
        }
        for line in [
            "local a = b + c",
            "local a = if b then c else d",
            "f \"x\" (y)",
            "f(a) (b)",
            "local function f() return a end",
            "while a do b() end",
            "export type T = { a: number }",
            "local x: number = y :: any",
            "@native function f() end",
            "t = { a = 1, b = function() c() d() end }",
        ] {
            assert_eq!(starts(line), 0, "{line}");
        }
    }
}
