//! `suspicious-code`: Luau statements that do nothing or are most likely wrong, among those that
//! the linter of luau-lsp does not say (it says `not a == b`, which is therefore left to it).
//!
//! Faults: a value assigned to itself, a block of `if`, `elseif`, `else`, `for`, `while` or
//! `repeat` with no code and no comment, and, with `unused_parameters`, a parameter never read after
//! the last one that is (`args: after-used` of `ESLint`). Doubts: `a == a`, `a ~= a` and a division
//! by zero.
//!
//! Options: `unused_parameters` (default `false`).

use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::luau_blocks::Blocks;
use crate::model::rules::luau_code::{LuauCode, is_name};
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "suspicious-code";

/// Words that are values: `true == true` compares no variable.
const LITERALS: &[&str] = &["nil", "true", "false"];

/// Words that are no name of a function that is called: `not (a)` calls nothing.
const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "for", "function", "if", "in", "local", "not", "or", "repeat",
    "return", "then", "until", "while",
];

/// What, before an operand, takes it before the comparison does.
const BINDING_TIGHTER_BEFORE: &[&str] =
    &["+", "-", "*", "/", "//", "%", "^", "..", "==", "~=", "<", "<=", ">", ">=", "not", "#", ".", ":", "::"];

/// What, after an operand, takes it before the comparison does, or goes on with it.
const BINDING_TIGHTER_AFTER: &[&str] = &["+", "-", "*", "/", "//", "%", "^", "..", ".", ":", "::", "(", "[", "{"];

/// Words that go on with an expression, besides the marks.
const JOINING_WORDS: &[&str] = &["and", "or"];

/// Words that may follow a value inside the expression it belongs to.
const INSIDE_EXPRESSION: &[&str] = &["and", "or", "then", "else", "elseif"];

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
        let code = LuauCode::new(text);
        let blocks = Blocks::read(&code);
        let mut found = Vec::new();
        for index in 0..code.count() {
            match code.text(index) {
                "=" => self_assignments(&code, &blocks, index, &mut found),
                "==" | "~=" => self_comparison(&code, index, &mut found),
                "/" | "//" | "%" | "/=" | "//=" | "%=" => division_by_zero(&code, index, &mut found),
                "then" | "else" | "do" | "repeat" => empty_block(&code, &blocks, index, &mut found),
                "function" if self.unused_parameters && blocks.is_whole => {
                    unused_parameters(&code, &blocks, index, &mut found);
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
fn holds_call(code: &LuauCode<'_>, from: usize, to: usize) -> bool {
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

/// Whether an expression cannot go on with the word at `index`.
fn ends_value(code: &LuauCode<'_>, index: usize) -> bool {
    let text = code.text(index);
    matches!(text, "" | "," | ";") || is_name(text) && !JOINING_WORDS.contains(&text)
}

/// Whether the word at `index` is in the names and types that a `local` or a `for` declares, as `nil`
/// in `local a: Foo | nil = nil`.
fn is_declared(code: &LuauCode<'_>, index: usize) -> bool {
    (0..index)
        .rfind(|&word| matches!(code.text(word), "local" | "for" | "="))
        .is_some_and(|word| code.text(word) != "=" && !(word + 2..=index).any(|next| starts_statement(code, next)))
}

/// The targets of the assignment whose `=` is at `equals`, in order; nothing for a declaration, a
/// key of a table or the variable of a `for`.
fn targets(code: &LuauCode<'_>, equals: usize) -> Option<Vec<(usize, usize)>> {
    let mut end = equals;
    let mut found = Vec::new();
    loop {
        let start = code.target_start(end)?;
        found.push((start, end));
        if code.before(start) != "," {
            break;
        }
        end = start - 1;
    }
    found.reverse();
    let &(first, _) = found.first()?;
    let is_type = matches!(code.before(first), "type" | "<" | "{");
    (!is_type && !is_declared(code, first) && !code.is_in_table(first)).then_some(found)
}

/// Whether a new statement starts at `index`: a word that follows a whole value with no mark.
fn starts_statement(code: &LuauCode<'_>, index: usize) -> bool {
    let (before, text) = (code.before(index), code.text(index));
    let is_after_value = before == "end"
        || !KEYWORDS.contains(&before)
            && before.ends_with(|last: char| last.is_ascii_alphanumeric() || "_)]}\"'`".contains(last));
    text == ";" || is_after_value && is_name(text) && !INSIDE_EXPRESSION.contains(&text)
}

/// The position that ends the value starting at `from`: a `,`, a closing mark or the next statement.
fn value_end(code: &LuauCode<'_>, blocks: &Blocks<'_>, from: usize) -> usize {
    let mut depth = 0_usize;
    let mut index = from;
    while index < code.count() {
        if depth == 0 && index > from && starts_statement(code, index) {
            return index;
        }
        match code.text(index) {
            "function" => index = blocks.end_of_function(index).unwrap_or_else(|| code.count()),
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" | "," if depth == 0 => return index,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        index += 1;
    }
    code.count()
}

/// The position of the value after the one that starts at `from`, in the same statement.
fn next_value(code: &LuauCode<'_>, blocks: &Blocks<'_>, from: usize) -> Option<usize> {
    let end = value_end(code, blocks, from);
    (code.text(end) == ",").then_some(end + 1)
}

fn self_assignments(code: &LuauCode<'_>, blocks: &Blocks<'_>, equals: usize, found: &mut Vec<LineFinding>) {
    let Some(targets) = targets(code, equals) else { return };
    let mut value = equals + 1;
    for (from, to) in targets {
        let after = value + (to - from);
        if repeats(code, (from, to), value) && ends_value(code, after) && !holds_call(code, from, to) {
            let name = code.expression(from, to);
            found.push(LineFinding::new(code.line(from), format!("`{name}` is assigned to itself")));
        }
        let Some(next) = next_value(code, blocks, value) else { return };
        value = next;
    }
}

fn self_comparison(code: &LuauCode<'_>, mark: usize, found: &mut Vec<LineFinding>) {
    let Some(from) = code.target_start(mark) else { return };
    let after = mark + 1 + (mark - from);
    let is_whole = !BINDING_TIGHTER_BEFORE.contains(&code.before(from))
        && !BINDING_TIGHTER_AFTER.contains(&code.text(after))
        && !gives_arguments(code, after);
    let is_variable = !(mark == from + 1 && LITERALS.contains(&code.text(from)));
    if is_whole && is_variable && repeats(code, (from, mark), mark + 1) && !holds_call(code, from, mark) {
        let comparison = code.expression(from, after);
        let message = format!(
            "`{comparison}` compares a value with itself: is it the test of \"not a number\" (then say it with \
             `-- pleamar-lint: allow {NAME} -- …`)?"
        );
        found.push(LineFinding::doubt(code.line(mark), message));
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
        "then" if matches!(next, "end" | "else" | "elseif") => {
            // The conditions may hold `if … then … else`, whose `then` are passed over.
            let mut inner = 0_usize;
            let branch = (0..opening).rfind(|&index| match code.text(index) {
                "then" => {
                    inner += 1;
                    false
                }
                "if" | "elseif" if inner > 0 => {
                    inner -= 1;
                    false
                }
                text => matches!(text, "if" | "elseif"),
            });
            branch.map_or("if", |index| code.text(index))
        }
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
    let is_key =
        matches!(code.before(index), "{" | "," | ";") && code.text(index + 1) == "=" && code.is_in_table(index);
    let is_written = matches!(code.text(index + 1), "=" | ",") && code.is_written(index, index + 1);
    if is_key || is_written {
        return false;
    }
    match blocks.bound_at(code, index) {
        Some(from) if from == function => true,
        // `local x = x or 1`: the value still reads the parameter that the new name hides.
        Some(from) => code.text(from) == "local" && is_in_value(code, blocks, from, index),
        None => false,
    }
}

/// Whether the word at `index` is in one of the values of the `local` at `local`.
fn is_in_value(code: &LuauCode<'_>, blocks: &Blocks<'_>, local: usize, index: usize) -> bool {
    let Some(equals) = (local..index).find(|&word| code.text(word) == "=") else { return false };
    let mut value = Some(equals + 1);
    while let Some(from) = value.filter(|&from| from <= index) {
        if index < value_end(code, blocks, from) {
            return true;
        }
        value = next_value(code, blocks, from);
    }
    false
}

fn unused_parameters(code: &LuauCode<'_>, blocks: &Blocks<'_>, function: usize, found: &mut Vec<LineFinding>) {
    let mut names = Vec::new();
    let closing = code.parameters(function + 1, &mut names);
    let (Some(end), Some(closing)) = (blocks.end_of_function(function), closing) else { return };
    let is_read: Vec<bool> =
        names.iter().map(|&name| (closing + 1..end).any(|index| reads(code, blocks, function, name, index))).collect();
    let after_used = is_read.iter().rposition(|&used| used).map_or(0, |last| last + 1);
    for name in names.iter().skip(after_used).filter(|name| !name.starts_with('_')) {
        let message = format!("parameter `{name}` is never read: remove it, or name it `_{name}`");
        found.push(LineFinding::new(code.line(function), message));
    }
}
