//! What the naming rules (`name-style`, `abbreviation`) share: the styles of a name, its words, and the
//! message that carries the proposed name (read back by `--plan`).

use crate::core::luau::without_long_texts;
use crate::model::finding::LineFinding;
use crate::model::rule::numbered_lines;
use crate::model::rules::{ConfiguredPattern, LUAU_COMMENT, code_of, compiled, optional_comment, required_message};
use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

static CAMEL: LazyLock<Regex> = LazyLock::new(|| compiled(r"^[a-z][A-Za-z0-9]*$"));
static PASCAL: LazyLock<Regex> = LazyLock::new(|| compiled(r"^[A-Z][A-Za-z0-9]*$"));
static UPPER: LazyLock<Regex> = LazyLock::new(|| compiled(r"^[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)*$"));
static PROPOSED: LazyLock<Regex> = LazyLock::new(|| compiled(r"`([^`]+)`(?: \(proposed `([^`]+)`\))?$"));

/// How a name is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// `pageHeight`.
    Camel,
    /// `PageHeight`.
    Pascal,
    /// `PAGE_HEIGHT`.
    Upper,
}

impl Style {
    /// The style written `text` in a configuration.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "camelCase" => Some(Self::Camel),
            "PascalCase" => Some(Self::Pascal),
            "UPPER_CASE" => Some(Self::Upper),
            _ => None,
        }
    }

    /// Whether `core` (a name without its leading underscores) is written in this style.
    pub(crate) fn accepts(self, core: &str) -> bool {
        match self {
            Self::Camel => CAMEL.is_match(core),
            Self::Pascal => PASCAL.is_match(core),
            Self::Upper => UPPER.is_match(core),
        }
    }

    /// `core` written in this style, when the conversion is sure: its words are told apart without
    /// guessing (snake case, upper case or camel case, never a mix).
    pub(crate) fn convert(self, core: &str) -> Option<String> {
        let words = sure_words(core)?;
        let capitalized = |word: &String| {
            let mut letters = word.chars();
            letters.next().map_or_else(String::new, |first| first.to_ascii_uppercase().to_string() + letters.as_str())
        };
        let converted = match self {
            Self::Camel => {
                let (first, rest) = words.split_first()?;
                first.clone() + &rest.iter().map(capitalized).collect::<String>()
            }
            Self::Pascal => words.iter().map(capitalized).collect(),
            Self::Upper => words.iter().map(|word| word.to_ascii_uppercase()).collect::<Vec<_>>().join("_"),
        };
        (converted != core && self.accepts(&converted)).then_some(converted)
    }
}

/// The words of `core` in lower case, when they are certain.
fn sure_words(core: &str) -> Option<Vec<String>> {
    if core.contains('_') {
        let parts: Vec<&str> = core.split('_').collect();
        let lower = |part: &&str| part.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit());
        let upper = |part: &&str| part.chars().all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit());
        let same_case = parts.iter().all(lower) || parts.iter().all(upper);
        if !same_case || parts.iter().any(|part| part.is_empty()) {
            return None;
        }
        return Some(parts.iter().map(|part| part.to_ascii_lowercase()).collect());
    }
    if !core.starts_with(|first: char| first.is_ascii_alphabetic())
        || !core.chars().all(|letter| letter.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(
        tokens(core)
            .into_iter()
            .map(|(start, end)| core.get(start..end).unwrap_or_default().to_ascii_lowercase())
            .collect(),
    )
}

/// Byte ranges of the words of `name`: cut at `_`, before a capital that follows a lower-case letter
/// or a digit, before the last capital of a run of capitals when a lower-case letter follows
/// (`URLParser` → `URL`, `Parser`), and between letters and digits. Digits are words of their own.
pub(crate) fn tokens(name: &str) -> Vec<(usize, usize)> {
    let characters: Vec<(usize, char)> = name.char_indices().collect();
    let mut found = Vec::new();
    let mut start: Option<usize> = None;
    for (position, &(offset, letter)) in characters.iter().enumerate() {
        if letter == '_' || !letter.is_ascii_alphanumeric() {
            if let Some(from) = start.take() {
                found.push((from, offset));
            }
            continue;
        }
        let previous = position.checked_sub(1).and_then(|before| characters.get(before)).map(|&(_, kept)| kept);
        let next = characters.get(position + 1).map(|&(_, kept)| kept);
        let boundary = previous.is_some_and(|before| {
            (letter.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_digit()))
                || (letter.is_ascii_uppercase()
                    && before.is_ascii_uppercase()
                    && next.is_some_and(|after| after.is_ascii_lowercase()))
                || (letter.is_ascii_digit() != before.is_ascii_digit() && before != '_')
        });
        if boundary && let Some(from) = start.replace(offset) {
            found.push((from, offset));
        } else if start.is_none() {
            start = Some(offset);
        }
    }
    if let Some(from) = start {
        found.push((from, name.len()));
    }
    found
}

/// The segments of a dotted name (`panel.x`), each with its byte offset.
pub(crate) fn segments(name: &str) -> Vec<(usize, &str)> {
    let mut offset = 0;
    name.split('.')
        .map(|segment| {
            let found = (offset, segment);
            offset += segment.len() + 1;
            found
        })
        .collect()
}

/// A segment that names something: it starts with a letter or an underscore (not `3` of `tw.3`).
pub(crate) fn is_identifier(segment: &str) -> bool {
    segment.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
}

/// A name judged faulty, with the name to use instead when the conversion is sure.
pub(crate) struct Fault {
    pub(crate) proposed: Option<String>,
}

/// The names that the files of a naming rule declare, and what its findings say.
#[derive(Debug, Clone)]
pub(crate) struct DeclaredNames {
    declaration: Regex,
    comment: Option<String>,
    message: String,
}

impl DeclaredNames {
    /// The options `declaration`, `comment` and `message` of a naming rule.
    pub(crate) fn configured(
        declaration: Option<ConfiguredPattern>,
        comment: Option<String>,
        message: String,
    ) -> Result<Self, String> {
        let declaration = declaration.ok_or("option `declaration` is missing")?.0;
        if declaration.capture_names().count() < 2 {
            return Err("option `declaration` needs a group: the name".to_owned());
        }
        Ok(Self { declaration, comment: optional_comment(comment, "comment")?, message: required_message(message)? })
    }

    /// A finding for each name declared in `text` in which `fault` sees one.
    pub(crate) fn findings(&self, text: &str, fault: impl Fn(&str) -> Option<Fault>) -> Vec<LineFinding> {
        let luau = self.comment.as_deref() == Some(LUAU_COMMENT);
        let read = if luau { Cow::Owned(without_long_texts(text)) } else { Cow::Borrowed(text) };
        let mut findings = Vec::new();
        for (number, line) in numbered_lines(&read) {
            let code = code_of(line, self.comment.as_deref());
            for name in self.declaration.captures_iter(code).filter_map(|found| found.get(1)).map(|name| name.as_str())
            {
                if let Some(found) = fault(name) {
                    findings.push(LineFinding::new(number, message_of(&self.message, name, found.proposed.as_deref())));
                }
            }
        }
        findings
    }
}

/// `segment` without its leading underscores (`_open_card` → `open_card`) and those underscores.
pub(crate) fn split_underscores(segment: &str) -> (&str, &str) {
    let core = segment.trim_start_matches('_');
    (segment.get(..segment.len() - core.len()).unwrap_or_default(), core)
}

/// What a naming finding says: the message and the name, then the proposed name when the proposal is sure.
pub(crate) fn message_of(message: &str, name: &str, proposed: Option<&str>) -> String {
    match proposed {
        Some(better) => format!("{message}: `{name}` (proposed `{better}`)"),
        None => format!("{message}: `{name}`"),
    }
}

/// The name and the proposed name of a message made by [`message_of`].
pub(crate) fn read_message(message: &str) -> Option<(String, Option<String>)> {
    let found = PROPOSED.captures(message)?;
    Some((found.get(1)?.as_str().to_owned(), found.get(2).map(|proposed| proposed.as_str().to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(name: &str) -> Vec<&str> {
        tokens(name).into_iter().filter_map(|(start, end)| name.get(start..end)).collect()
    }

    #[test]
    fn names_are_cut_at_underscores_capitals_and_digits() {
        assert_eq!(words("page_height"), ["page", "height"]);
        assert_eq!(words("pageHeight2x"), ["page", "Height", "2", "x"]);
        assert_eq!(words("URLParser"), ["URL", "Parser"]);
        assert_eq!(words("MINI_H"), ["MINI", "H"]);
    }

    #[test]
    fn conversions_are_made_only_when_sure() {
        assert_eq!(Style::Camel.convert("page_height").as_deref(), Some("pageHeight"));
        assert_eq!(Style::Upper.convert("pageHeight").as_deref(), Some("PAGE_HEIGHT"));
        assert_eq!(Style::Pascal.convert("page_height").as_deref(), Some("PageHeight"));
        assert_eq!(Style::Camel.convert("PAGE_HEIGHT").as_deref(), Some("pageHeight"));
        assert_eq!(Style::Camel.convert("Page_height"), None);
        assert_eq!(Style::Camel.convert("a__b"), None);
        assert_eq!(Style::Camel.convert("pageHeight"), None);
    }

    #[test]
    fn message_carries_the_proposal_and_gives_it_back() {
        let message = message_of("name", "page_height", Some("pageHeight"));
        assert_eq!(message, "name: `page_height` (proposed `pageHeight`)");
        assert_eq!(read_message(&message), Some(("page_height".to_owned(), Some("pageHeight".to_owned()))));
        assert_eq!(read_message(&message_of("name", "x_y", None)), Some(("x_y".to_owned(), None)));
    }
}
