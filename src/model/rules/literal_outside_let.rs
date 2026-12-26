//! `literal-outside-let`: in `.plm`, a number outside the allowed values, or a percentage,
//! only on a `let` or `spring` line. Durations (`ms`, `s`) are allowed anywhere; quoted text and
//! `//` comments are ignored.
//!
//! A number is a run of digits with an optional fraction (or `.7` alone) and an optional `%`, `ms`, `s`,
//! `px` or `deg`, not glued
//! to a letter, a digit, `_`, `.` or (before it) `#`: `w2`, `1.2.3` and `#202020` hold none.

use crate::model::facts::language::UNITS;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{QUOTED, code_of, compiled};
use crate::model::source::numbered_lines;
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "literal-outside-let";

static DECLARATION: LazyLock<Regex> = LazyLock::new(|| compiled(r"^\s*(let|spring)(\s|$)"));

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
}

impl Configurable for LiteralOutsideLet {
    type Options = LiteralOptions;

    fn configured(options: LiteralOptions) -> Result<Self, String> {
        Ok(Self::new(options.allowed))
    }
}

impl Rule for LiteralOutsideLet {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        for (number, line) in numbered_lines(text) {
            let unquoted = QUOTED.replace_all(line, "\"\"");
            let code = code_of(&unquoted, Some("//"));
            if DECLARATION.is_match(code) {
                continue;
            }
            let bad: Vec<String> =
                numbers(code).iter().filter(|found| !self.is_allowed(found)).map(Number::to_string).collect();
            if !bad.is_empty() {
                findings.push(LineFinding::new(number, format!("number outside let: {}", bad.join(" "))));
            }
        }
        findings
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

/// Numbers of `code`, left to right.
fn numbers(code: &str) -> Vec<Number<'_>> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    let mut position = 0;
    while let Some(&byte) = bytes.get(position) {
        let glued = position
            .checked_sub(1)
            .and_then(|before| bytes.get(before))
            .is_some_and(|&before| is_word(before) || before == b'.' || before == b'#');
        let is_fraction = byte == b'.' && bytes.get(position + 1).is_some_and(u8::is_ascii_digit);
        if !(byte.is_ascii_digit() || is_fraction) || glued {
            position += 1;
            continue;
        }
        match number_at(code, position) {
            Some((number, end)) => {
                found.push(number);
                position = end;
            }
            None => position += 1,
        }
    }
    found
}

/// The number starting at `start` and the position after it, if one ends there properly.
fn number_at(code: &str, start: usize) -> Option<(Number<'_>, usize)> {
    let bytes = code.as_bytes();
    let integer_end = digit_run(bytes, start);
    let fraction_end =
        if bytes.get(integer_end) == Some(&b'.') && bytes.get(integer_end + 1).is_some_and(u8::is_ascii_digit) {
            digit_run(bytes, integer_end + 1)
        } else {
            integer_end
        };
    let digits = code.get(start..fraction_end)?;
    let rest = bytes.get(fraction_end..).unwrap_or_default();
    let unit =
        UNITS.iter().find(|unit| rest.starts_with(unit.as_bytes()) && ends_here(bytes, fraction_end + unit.len()));
    if let Some(&unit) = unit {
        return Some((Number { digits, unit }, fraction_end + unit.len()));
    }
    ends_here(bytes, fraction_end).then_some((Number { digits, unit: "" }, fraction_end))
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
            [(1, "number outside let: 12 50%".to_owned()), (3, "number outside let: 0.25".to_owned())]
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
        assert_eq!(numbers("a12 12a 12ms3"), Vec::new());
        assert_eq!(numbers("(12)").first().map(ToString::to_string).as_deref(), Some("12"));
        assert_eq!(numbers("10%.").first().map(ToString::to_string).as_deref(), Some("10"));
    }
}
