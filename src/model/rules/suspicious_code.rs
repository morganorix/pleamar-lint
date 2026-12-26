//! `suspicious-code`: Luau statements that do nothing or are most likely wrong, among those that
//! the linter of luau-lsp does not say (it says `not a == b`, which is therefore left to it).
//!
//! Faults: a value assigned to itself, a block of `if`, `elseif`, `else`, `for`, `while` or
//! `repeat` with no code and no comment, and, with `unused_parameters`, a parameter never read after
//! the last one that is (`args: after-used` of `ESLint`). Doubts: `a == a`, `a.b ~= a.b` and a
//! division by zero; the usual tests of "not a number" (`v ~= v`, `… and v == v`) are silent.
//!
//! Options: `unused_parameters` (default `false`).

use crate::core::luau::tree::{Assignment, Comparison};
use crate::model::ReadFile;
use crate::model::facts::luau_blocks::Blocks;
use crate::model::facts::luau_code::{LuauCode, Words, is_name};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "suspicious-code";

/// Words that are no name of a function that is called: `not (a)` calls nothing.
const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "for", "function", "if", "in", "local", "not", "or", "repeat",
    "return", "then", "until", "while",
];

/// Options of `suspicious-code`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SuspiciousCodeOptions {
    /// Whether a parameter that nothing reads is a fault.
    #[serde(default)]
    pub unused_parameters: bool,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct SuspiciousCode {
    unused_parameters: bool,
}

impl Configurable for SuspiciousCode {
    type Options = SuspiciousCodeOptions;

    fn configured(options: SuspiciousCodeOptions) -> Result<Self, String> {
        Ok(Self { unused_parameters: options.unused_parameters })
    }
}

impl Rule for SuspiciousCode {
    fn level(&self) -> Level {
        Level::High
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for SuspiciousCode {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        let outline = file.script().outline();
        let code = file.code();
        let blocks = Blocks::read(code, file.script());
        let mut found = Vec::new();
        for assignment in outline.assignments.iter().filter(|one| !one.is_compound) {
            self_assignments(code, assignment, &mut found);
        }
        for comparison in &outline.comparisons {
            self_comparison(code, comparison, &mut found);
        }
        for index in 0..code.count() {
            match code.text(index) {
                "/" | "//" | "%" | "/=" | "//=" | "%=" => division_by_zero(code, index, &mut found),
                "then" | "else" | "do" | "repeat" => empty_block(code, &blocks, index, &mut found),
                "function" if self.unused_parameters && blocks.is_whole => {
                    unused_parameters(code, &blocks, index, &mut found);
                }
                _ => {}
            }
        }
        found
    }
}

/// Whether the word at `index` starts with a mark that gives arguments to what is before.
fn gives_arguments(code: &LuauCode<'_>, index: usize) -> bool {
    code.text(index).starts_with(['(', '{', '"', '\'', '`']) || code.text(index).starts_with("[[")
}

/// Whether the words from `from` to `to` hold a call.
fn holds_call(code: &LuauCode<'_>, (from, to): Words) -> bool {
    (from + 1..to).any(|index| {
        let before = code.before(index);
        let is_value = is_name(before) && !KEYWORDS.contains(&before) || matches!(before, ")" | "]");
        is_value && gives_arguments(code, index)
    })
}

/// Whether the words at `first` are those from `from` to `to`.
fn repeats(code: &LuauCode<'_>, (from, to): (usize, usize), first: usize) -> bool {
    (from..to).zip(first..).all(|(one, other)| code.text(one) == code.text(other))
}

/// Whether the words of `value` are those of `target`, which calls nothing.
fn is_same(code: &LuauCode<'_>, target: Words, value: Words) -> bool {
    value.1 - value.0 == target.1 - target.0 && repeats(code, target, value.0) && !holds_call(code, target)
}

fn self_assignments(code: &LuauCode<'_>, assignment: &Assignment, found: &mut Vec<LineFinding>) {
    // A target that follows a call leaves the whole assignment unread.
    let Some(targets) = assignment.targets.iter().copied().collect::<Option<Vec<_>>>() else { return };
    for (target, value) in targets.into_iter().zip(&assignment.values) {
        let (Some(target), Some(value)) = (code.words_of(target), code.words_of(*value)) else { continue };
        if is_same(code, target, value) {
            let name = code.expression(target.0, target.1);
            found.push(LineFinding::new(
                code.line(target.0),
                format!("`{name}` is assigned to itself: remove this, or correct one of the two names"),
            ));
        }
    }
}

/// Whether the comparison of the words `left` with themselves is the usual test of "not a number":
/// `v ~= v` on a name alone, or `v == v` on a name alone beside an `and` (`type(v) == "number" and v == v`).
fn is_number_test(code: &LuauCode<'_>, left: Words, right: Words) -> bool {
    let is_beside_and = code.before(left.0) == "and" || code.text(right.1) == "and";
    left.1 - left.0 == 1 && is_name(code.text(left.0)) && (code.text(left.1) == "~=" || is_beside_and)
}

fn self_comparison(code: &LuauCode<'_>, comparison: &Comparison, found: &mut Vec<LineFinding>) {
    let (Some(left), Some(right)) = (code.words_of(comparison.left), code.words_of(comparison.right)) else { return };
    if is_same(code, left, right) && !is_number_test(code, left, right) {
        let comparison = code.expression(left.0, right.1);
        let message = format!(
            "`{comparison}` compares a value with itself: is it the test of \"not a number\" (then say it with \
             `-- pleamar-lint: allow {NAME} -- …`)?"
        );
        found.push(LineFinding::doubt(code.line(left.1), message));
    }
}

/// Whether the number `text` is zero: `0`, `0.0`, `0x0`, `0b0`, `0e3`.
fn is_zero(text: &str) -> bool {
    let digits = text.replace('_', "").to_ascii_lowercase();
    match digits.strip_prefix("0x").or_else(|| digits.strip_prefix("0b")) {
        Some(rest) => !rest.is_empty() && rest.chars().all(|digit| digit == '0'),
        None => digits.parse::<f64>().is_ok_and(|number| number == 0.0),
    }
}

fn division_by_zero(code: &LuauCode<'_>, mark: usize, found: &mut Vec<LineFinding>) {
    let number = mark + 1 + usize::from(code.text(mark + 1) == "-");
    let is_number = code.text(number).starts_with(|digit: char| digit.is_ascii_digit());
    // `x / 0 ^ 2` divides by the power.
    if is_number && is_zero(code.text(number)) && code.text(number + 1) != "^" {
        let message =
            format!("`{}` by zero: is it meant (an infinity, \"not a number\") or a wrong divisor?", code.text(mark));
        found.push(LineFinding::doubt(code.line(mark), message));
    }
}

fn empty_block(code: &LuauCode<'_>, blocks: &Blocks<'_>, opening: usize, found: &mut Vec<LineFinding>) {
    let next = code.text(opening + 1);
    let kind = match code.text(opening) {
        "then" if !matches!(next, "end" | "else" | "elseif") => return,
        "then" if blocks.else_if_words.contains(&opening) => "elseif",
        "then" => "if",
        "else" if next == "end" => "else",
        "repeat" if next == "until" => "repeat",
        "do" if next == "end" && blocks.loop_words.contains(&opening) => "loop",
        _ => return,
    };
    if !code.is_commented_after(opening) {
        let message = format!("empty `{kind}` block: add the code, or a comment that says why there is none");
        found.push(LineFinding::new(code.line(opening), message));
    }
}

/// Whether the word at `index` reads `name`, a parameter of the function at `function`.
fn reads(code: &LuauCode<'_>, blocks: &Blocks<'_>, function: usize, name: &str, index: usize) -> bool {
    if code.text(index).starts_with('`') {
        return code.names_in_holes(index).contains(&name);
    }
    if code.text(index) != name || code.is_field(index) {
        return false;
    }
    let is_written = matches!(code.text(index + 1), "=" | ",") && code.is_written(index, index + 1);
    if code.is_key(index) || is_written {
        return false;
    }
    match blocks.bound_at(code, index) {
        Some(from) if from == function => true,
        // `local x = x or 1`: the value still reads the parameter that the new name hides.
        Some(from) => blocks.is_in_value(from, index),
        None => false,
    }
}

fn unused_parameters(code: &LuauCode<'_>, blocks: &Blocks<'_>, function: usize, found: &mut Vec<LineFinding>) {
    let Some(read) = blocks.function_at(function) else { return };
    let is_read = |&name: &&str| (read.closing + 1..read.end).any(|index| reads(code, blocks, function, name, index));
    let is_read: Vec<bool> = read.parameters.iter().map(is_read).collect();
    let after_used = is_read.iter().rposition(|&used| used).map_or(0, |last| last + 1);
    for name in read.parameters.iter().skip(after_used).filter(|name| !name.starts_with('_')) {
        let message = format!("parameter `{name}` is never read: remove it, or name it `_{name}`");
        found.push(LineFinding::new(code.line(function), message));
    }
}
