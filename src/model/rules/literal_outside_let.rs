//! `literal-outside-let`: in `.plm`, a number outside the allowed values, or a percentage,
//! outside a `let` or `spring` declaration. Durations (`ms`, `s`) are allowed anywhere; quoted text and
//! `//` comments are ignored. Read on the tree of the scene (`core::plm::tree`): what is skipped is the
//! header of the declaration, over the lines of its parentheses, not the rest of its line.
//!
//! A number is a run of digits with an optional fraction (or `.7` alone) and an optional `%`, `ms`, `s`,
//! `px` or `deg`, not glued
//! to a letter, a digit, `_`, `.` or (before it) `#`: `w2`, `1.2.3` and `#202020` hold none.

use crate::core::plm::tree::{Shape, Tree};
use crate::core::plm::{Kind, name_of};
use crate::model::ReadFile;
use crate::model::facts::language::UNITS;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use serde::Deserialize;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "literal-outside-let";

/// Options of `literal-outside-let`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiteralOptions {
    /// Numbers allowed anywhere, written as in the source (`"0.5"`). Default: none.
    #[serde(default)]
    pub allowed: Vec<String>,
}

/// See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct LiteralOutsideLet {
    allowed: Vec<String>,
}

impl LiteralOutsideLet {
    /// The rule, with the numbers allowed anywhere, written as in the source (`"0.5"`).
    #[must_use]
    pub fn new(allowed: Vec<String>) -> Self {
        Self { allowed }
    }

    /// Durations are allowed anywhere, percentages nowhere; the others by their number.
    fn is_allowed(&self, number: &Number<'_>) -> bool {
        match number.unit {
            "%" => false,
            "ms" | "s" => true,
            _ => {
                let whole = |digits: &str| {
                    if digits.starts_with('.') { format!("0{digits}") } else { digits.to_owned() }
                };
                self.allowed.iter().any(|allowed| whole(allowed) == whole(number.digits))
            }
        }
    }

    /// The findings of a scene already read: one per line, its numbers in order.
    #[must_use]
    pub fn judge(&self, tree: &Tree<'_>) -> Vec<LineFinding> {
        let mut is_declared = vec![false; tree.words.len()];
        for entry in &tree.entries {
            let Shape::Element { head, tail, .. } = &entry.shape else { continue };
            if matches!(name_of(tree.words.get(head.start)), Some("let" | "spring")) {
                for range in [head, tail] {
                    is_declared.get_mut(range.clone()).unwrap_or_default().fill(true);
                }
            }
        }
        let mut lines: Vec<(usize, Vec<String>)> = Vec::new();
        for ((word, span), is_declared) in tree.words.iter().zip(&tree.spans).zip(is_declared) {
            if is_declared || !matches!(word.kind, Kind::Number(_)) || is_glued(tree.text, span.start) {
                continue;
            }
            let Some(number) = number_at(tree.text, span.start).filter(|number| !self.is_allowed(number)) else {
                continue;
            };
            match lines.last_mut() {
                Some((line, numbers)) if *line == word.line => numbers.push(number.to_string()),
                _ => lines.push((word.line, vec![number.to_string()])),
            }
        }
        lines
            .into_iter()
            .map(|(line, numbers)| {
                LineFinding::new(
                    line,
                    format!(
                        "number outside let: {}: give it a name with `let`, and write the name here",
                        numbers.join(" ")
                    ),
                )
            })
            .collect()
    }
}

impl Configurable for LiteralOutsideLet {
    type Options = LiteralOptions;

    fn configured(options: LiteralOptions) -> Result<Self, String> {
        Ok(Self::new(options.allowed))
    }
}

impl Rule for LiteralOutsideLet {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for LiteralOutsideLet {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        self.judge(file.scene())
    }
}

/// A number found in a line, with what is written after it (`""`, or one of [`UNITS`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Number<'a> {
    digits: &'a str,
    unit: &'static str,
}

impl std::fmt::Display for Number<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}{}", self.digits, self.unit)
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether a number may end before `position`: the next byte is not a letter, digit, `_` or `.`.
fn ends_here(bytes: &[u8], position: usize) -> bool {
    bytes.get(position).is_none_or(|&next| !is_word(next) && next != b'.')
}

fn digit_run(bytes: &[u8], start: usize) -> usize {
    start + bytes.iter().skip(start).take_while(|byte| byte.is_ascii_digit()).count()
}

/// Whether the number at `start` is the end of something else (`w2`, `1.2.3`, `#202020`).
fn is_glued(text: &str, start: usize) -> bool {
    let before = start.checked_sub(1).and_then(|before| text.as_bytes().get(before));
    before.is_some_and(|&before| is_word(before) || before == b'.' || before == b'#')
}

/// The number starting at `start`, if one ends there properly.
fn number_at(text: &str, start: usize) -> Option<Number<'_>> {
    let bytes = text.as_bytes();
    let integer_end = digit_run(bytes, start);
    let fraction_end =
        if bytes.get(integer_end) == Some(&b'.') && bytes.get(integer_end + 1).is_some_and(u8::is_ascii_digit) {
            digit_run(bytes, integer_end + 1)
        } else {
            integer_end
        };
    let digits = text.get(start..fraction_end)?;
    let rest = bytes.get(fraction_end..).unwrap_or_default();
    let unit =
        UNITS.iter().find(|unit| rest.starts_with(unit.as_bytes()) && ends_here(bytes, fraction_end + unit.len()));
    if let Some(&unit) = unit {
        return Some(Number { digits, unit });
    }
    ends_here(bytes, fraction_end).then_some(Number { digits, unit: "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> LiteralOutsideLet {
        LiteralOutsideLet::new(["0", "1", "2", "0.5"].map(str::to_owned).to_vec())
    }

    fn lines(text: &str) -> Vec<(usize, String)> {
        rule().check(text).into_iter().map(|finding| (finding.line, finding.message)).collect()
    }

    #[test]
    fn numbers_and_percentages_outside_let_are_found() {
        let text = "box { width: 12; height: 50% }\nlet size = 12\nrow { gap: 0.25; x: 1 }\n";
        assert_eq!(
            lines(text),
            [
                (1, "number outside let: 12 50%: give it a name with `let`, and write the name here".to_owned()),
                (3, "number outside let: 0.25: give it a name with `let`, and write the name here".to_owned())
            ]
        );
    }

    #[test]
    fn allowed_numbers_durations_text_and_comments_are_silent() {
        let text = "box { x: 0; y: 1; z: 2; w: 0.5 }\nfade { duration: 250ms }\nlabel { text: \"page 42\" }\n\
                    // width: 12\n  spring soft = 300, 20\nbox { fill: #202020; name: w2; v: 1.2.3 }\n";
        assert!(lines(text).is_empty(), "{:?}", lines(text));
    }

    #[test]
    fn number_glued_to_a_letter_is_not_a_number() {
        assert_eq!(lines("box { a12 12a 12ms3 }\n"), []);
        assert_eq!(
            lines("box (12)\n"),
            [(1, "number outside let: 12: give it a name with `let`, and write the name here".to_owned())]
        );
        assert_eq!(
            lines("box 10%.\n"),
            [(1, "number outside let: 10: give it a name with `let`, and write the name here".to_owned())]
        );
    }

    #[test]
    fn what_follows_a_declaration_on_its_line_is_judged() {
        assert_eq!(
            lines("let a = 7; box { width: 12 }\n"),
            [(1, "number outside let: 12: give it a name with `let`, and write the name here".to_owned())]
        );
    }

    #[test]
    fn a_declaration_after_a_brace_or_a_semicolon_is_one() {
        assert_eq!(lines("box { let a = 12 }\nwidth: 2; let b = 12\n"), []);
    }

    #[test]
    fn a_declaration_goes_on_through_its_parentheses() {
        assert_eq!(lines("let a = max(7,\n    12)\n"), []);
    }
}
