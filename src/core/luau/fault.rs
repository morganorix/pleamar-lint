//! What the library that reads the Luau says of a place that it cannot read, with what to write instead.

use crate::core::fault::Fault;

/// The longest word written in a message, in characters.
const LONGEST_WORD: usize = 40;

/// The fault that the library `said` at a `place` (line, column) of a file that ends at `end`, when it met `word`
/// (empty at the end of the file, or when the word itself is badly written).
pub(super) fn explained(end: (usize, usize), place: (usize, usize), said: &str, word: &str) -> Fault {
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
    let word: String = word.lines().next().unwrap_or_default().trim().chars().take(LONGEST_WORD).collect();
    let remedy = remedy_of_word(&said).map_or_else(|| remedy(&said, &word), str::to_owned);
    // What is missing at the end of a file is told on a line that exists.
    let (line, column) = if place.0 > end.0 { end } else { (place.0.max(1), place.1.max(1)) };
    Fault { line, column, what: format!("{said}: {remedy}") }
}

/// The line and the column where `text` ends, both from 1.
pub(super) fn end_of(text: &str) -> (usize, usize) {
    (text.lines().count().max(1), text.lines().last().map_or(1, |line| line.chars().count() + 1))
}

/// What to do about what the library `said` when it met `word` (empty at the end of the file).
fn remedy(said: &str, word: &str) -> String {
    let near = if word.is_empty() { "at the end of the file".to_owned() } else { format!("near `{word}`") };
    if said.contains("recursion depth") {
        return "it nests too deep to be read: cut it into several pieces".to_owned();
    }
    if said.contains("after last statement") {
        return "nothing runs after a `return`, `break` or `continue`: move it above, or remove it".to_owned();
    }
    if said.contains("statement") {
        return match word {
            "end" | "until" | "else" | "elseif" | "then" | "do" | ")" | "]" | "}" => {
                format!("`{word}` goes with nothing before it: remove it, or write what it goes with")
            }
            _ => format!("a value alone does nothing {near}: assign it, call it, or remove it"),
        };
    }
    match missing_word(said) {
        Some(missing) if said.ends_with(" block") => {
            format!("write the `{missing}` that is missing after the statement that starts here")
        }
        Some(missing) if said.contains(" to close ") || said.contains(" to conclude ") => {
            format!("write the `{missing}` that is missing after what opens here")
        }
        Some(missing) if word.is_empty() => format!("write the missing `{missing}` {near}"),
        Some(missing) => format!("write the missing `{missing}` before `{word}`"),
        None => format!("write it {near}"),
    }
}

/// The one word that `said` expects: `then` in "expected `then` after condition"; none when it leaves a choice.
fn missing_word(said: &str) -> Option<&str> {
    let rest = said.strip_prefix("expected ")?;
    let rest = rest.strip_prefix("a ").unwrap_or(rest);
    let quote = rest.chars().next().filter(|quote| matches!(quote, '`' | '\''))?;
    let (word, after) = rest.get(1..)?.split_once(quote)?;
    let is_choice = after.starts_with(',') || after.starts_with(" or ");
    (!is_choice).then_some(word)
}

/// What to do about a word that is badly written; none when what is `said` is about something else.
fn remedy_of_word(said: &str) -> Option<&'static str> {
    if let Some(letter) = said.strip_prefix("unexpected character ") {
        return Some(match letter {
            "\u{feff}" => "this invisible character is a byte order mark: save the file as UTF-8 without it",
            "!" => "write `not`, or `~=` for \"different from\"",
            _ => "remove it, or write it between quotes",
        });
    }
    match said {
        "unclosed string" => Some("write its closing quote"),
        "unclosed comment" => Some("write its closing `]]`"),
        "invalid number" => Some("write a number such as `12`, `0.5` or `0xff`"),
        _ => None,
    }
}
