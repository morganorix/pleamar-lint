//! The blocks of Luau code (`function`, `if`, `for`, `while`, `repeat`, `do`), read without the texts
//! and comments. An `if` expression (`x = if a then b else c`) has no `end` and is no block.

use crate::core::luau::{Piece, declares_constant, pieces};
use regex::Regex;
use std::sync::LazyLock;

/// A word, a number, a mark of several characters or any other one.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z_][A-Za-z0-9_]*|[0-9][0-9A-Za-z_.]*|\.\.\.|\.\.=|//=|\.\.|==|~=|<=|>=|->|::|\+=|-=|\*=|/=|%=|\^=|//|\S")
        .unwrap_or_else(|error| unreachable!("constant pattern: {error}"))
});

/// Marks and words after which an expression comes, so that an `if` there is an `if` expression.
const BEFORE_EXPRESSION: &[&str] = &[
    "=", "(", "{", "[", ",", "+", "-", "*", "/", "//", "%", "^", "..", "==", "~=", "<", "<=", ">", ">=", "#", "+=",
    "-=", "*=", "/=", "//=", "%=", "^=", "..=", "and", "or", "not", "return", "in", "if", "while", "until",
];

/// The outermost function around a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outermost {
    /// The block is in no function.
    TopLevel,
    /// A function given as an argument or returned.
    Anonymous,
    /// Its name.
    Named(String),
}

/// A block that was opened and closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Line of the word that opens it.
    pub line: usize,
    /// Line of its `end` or `until`.
    pub end_line: usize,
    /// Name of a function that has one, or is stored in a name, a field or a key.
    pub function_name: Option<String>,
    /// Number of blocks open in the outermost function once this one is, the outermost function
    /// not counted; outside any function, the number of open blocks.
    pub level: usize,
    /// The outermost function the block is in, or is.
    pub outermost: Outermost,
}

/// One token of code: its line, and its text (a string is one token, its quotes included).
#[derive(Debug, Clone, Copy)]
struct Token<'text> {
    line: usize,
    text: &'text str,
}

/// What is open while the code is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Open {
    Function(usize),
    If(usize),
    /// `for` or `while`, and whether its `do` is still to come.
    Loop(usize, bool),
    Do(usize),
    Repeat(usize),
    /// An `if` expression, which ends after its `else`.
    IfExpression,
}

/// The tokens of `text`, without its comments.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut found = Vec::new();
    // `start..end` is the code read since the last string or comment.
    let (mut line, mut start, mut end) = (1, 0, 0);
    for (kind, piece) in pieces(text) {
        let from = end;
        end += piece.len();
        if kind == Piece::Code && !piece.starts_with('`') {
            continue;
        }
        read_code(text.get(start..from).unwrap_or_default(), &mut line, &mut found);
        start = end;
        if kind != Piece::Comment {
            found.push(Token { line, text: piece });
        }
        line += piece.matches('\n').count();
    }
    read_code(text.get(start..end).unwrap_or_default(), &mut line, &mut found);
    for index in 1..found.len() {
        let next = found.get(index).map_or("", |token| token.text);
        if let Some(constant) = found.get_mut(index - 1)
            && declares_constant(constant.text, next)
        {
            constant.text = "local";
        }
    }
    found
}

/// Adds the tokens of `code`, which starts on `line`, to `found`.
fn read_code<'text>(code: &'text str, line: &mut usize, found: &mut Vec<Token<'text>>) {
    for part in code.split_inclusive('\n') {
        found.extend(TOKEN.find_iter(part).map(|one| Token { line: *line, text: one.as_str() }));
        *line += usize::from(part.ends_with('\n'));
    }
}

/// The text of the token at `index`, empty out of the code.
fn text_at<'text>(tokens: &[Token<'text>], index: usize) -> &'text str {
    tokens.get(index).map_or("", |token| token.text)
}

/// Position of the `opening` mark that answers the `closing` one at `index`, unless a token of `stops` comes before.
fn opening_of(tokens: &[Token<'_>], index: usize, (opening, closing): (&str, &str), stops: &[&str]) -> Option<usize> {
    let mut depth = 0_usize;
    let position = tokens.get(..=index)?.iter().rposition(|token| {
        if token.text == closing {
            depth += 1;
        } else if token.text == opening {
            depth = depth.saturating_sub(1);
        }
        depth == 0 || stops.contains(&token.text)
    })?;
    (text_at(tokens, position) == opening).then_some(position)
}

/// Whether the `>` at `index` closes the generics of a type (`x: Array<T>`), and compares nothing.
fn closes_generics(tokens: &[Token<'_>], index: usize) -> bool {
    let Some(opening) = opening_of(tokens, index, ("<", ">"), &["then", "do", "end", "="]) else {
        return false;
    };
    // Before the `<`: a name, maybe of a module, where a type is expected.
    let mut before = opening.saturating_sub(2);
    while text_at(tokens, before) == "." {
        before = before.saturating_sub(2);
    }
    match text_at(tokens, before) {
        "=" => declares_type(tokens, before),
        mark => matches!(mark, ":" | "::" | "type" | "|" | "&" | "->" | "<" | "," | "{"),
    }
}

/// Whether the `=` at `equals` is the one of `type Name =` or `type Name<K, V = string> =`.
fn declares_type(tokens: &[Token<'_>], equals: usize) -> bool {
    let last = equals.saturating_sub(1);
    let name = match text_at(tokens, last) {
        ">" => opening_of(tokens, last, ("<", ">"), &["then", "do", "end"]).and_then(|opening| opening.checked_sub(1)),
        _ => Some(last),
    };
    name.and_then(|name| name.checked_sub(1)).is_some_and(|word| text_at(tokens, word) == "type")
}

/// The name of the `function` at `index`: the one written after it (`function a.b:c`), else the
/// name, field or key it is stored in (`t.f = function`).
fn function_name(tokens: &[Token<'_>], index: usize) -> Option<String> {
    let mut name = String::new();
    let mut position = index + 1;
    while is_word(text_at(tokens, position)) {
        name.push_str(text_at(tokens, position));
        let mark = text_at(tokens, position + 1);
        if mark != "." && mark != ":" {
            break;
        }
        name.push_str(mark);
        position += 2;
    }
    if !name.is_empty() {
        return Some(name);
    }
    let equals = index.checked_sub(1).filter(|&before| text_at(tokens, before) == "=")?;
    Some(local_name(tokens, equals).unwrap_or_else(|| target_name(tokens, equals)))
}

fn is_word(text: &str) -> bool {
    text.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_')
}

/// The name declared by the `local` of the `=` at `equals`, its type annotation passed over.
fn local_name(tokens: &[Token<'_>], equals: usize) -> Option<String> {
    let before = tokens.get(..equals)?;
    let local = before.iter().rposition(|token| matches!(token.text, "local" | "=" | "end" | "then" | "do"))?;
    let after_local = before.get(local + 1..)?;
    // A word right after a name or the end of a type starts another statement.
    let ended = after_local.windows(2).any(|pair| {
        matches!(pair, [last, next] if is_word(next.text) && (is_word(last.text) || matches!(last.text, "}" | ")" | "]" | ">" | "?")))
    });
    let is_declaration = after_local.len() == 1 || matches!(text_at(after_local, 1), ":" | ",");
    (text_at(tokens, local) == "local" && is_declaration && !ended).then(|| text_at(after_local, 0).to_owned())
}

/// The name, field or key written before the `=` at `equals` (`a.b["c"]`).
fn target_name(tokens: &[Token<'_>], equals: usize) -> String {
    let mut start = equals;
    while let Some(last) = start.checked_sub(1) {
        if text_at(tokens, last) == "]" {
            start = opening_of(tokens, last, ("[", "]"), &[]).unwrap_or(0);
            continue;
        }
        if !is_word(text_at(tokens, last)) {
            break;
        }
        start = last;
        match start.checked_sub(1).map(|dot| (dot, text_at(tokens, dot))) {
            Some((dot, ".")) => start = dot,
            _ => break,
        }
    }
    tokens.get(start..equals).unwrap_or_default().iter().map(|token| token.text).collect()
}

/// The blocks read so far and what is still open.
#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    open: Vec<Open>,
}

impl Reader {
    /// Opens a block at `line`, not a function.
    fn open(&mut self, line: usize, kind: fn(usize) -> Open) {
        let outer = self.outer_function();
        let level = self.level_above(outer.as_ref().map_or(0, |&(position, _)| position + 1));
        let outermost = outer.map_or(Outermost::TopLevel, |(_, outermost)| outermost);
        self.push(kind, Block { line, end_line: line, function_name: None, level, outermost });
    }

    /// Opens a function at `line`: at level 0 when it is the outermost one.
    fn open_function(&mut self, line: usize, name: Option<String>) {
        let (level, outermost) = match self.outer_function() {
            Some((position, outermost)) => (self.level_above(position + 1), outermost),
            None => (0, name.clone().map_or(Outermost::Anonymous, Outermost::Named)),
        };
        self.push(Open::Function, Block { line, end_line: line, function_name: name, level, outermost });
    }

    /// Position of the outermost function among what is open, and what its blocks say of it.
    fn outer_function(&self) -> Option<(usize, Outermost)> {
        self.open.iter().enumerate().find_map(|(position, open)| match *open {
            Open::Function(index) => self.blocks.get(index).map(|block| (position, block.outermost.clone())),
            _ => None,
        })
    }

    /// Level of a block opened now, the blocks counted from the position `above`.
    fn level_above(&self, above: usize) -> usize {
        self.open.iter().skip(above).filter(|&&open| open != Open::IfExpression).count() + 1
    }

    fn push(&mut self, kind: fn(usize) -> Open, block: Block) {
        self.open.push(kind(self.blocks.len()));
        self.blocks.push(block);
    }

    /// Closes the innermost block at `line`, by `until` or else by `end`; `false` when that word closes nothing.
    fn close(&mut self, line: usize, until: bool) -> bool {
        while self.open.last() == Some(&Open::IfExpression) {
            self.open.pop();
        }
        let index = match self.open.pop() {
            Some(Open::Repeat(index)) if until => index,
            Some(Open::Function(index) | Open::If(index) | Open::Loop(index, false) | Open::Do(index)) if !until => {
                index
            }
            _ => return false,
        };
        if let Some(block) = self.blocks.get_mut(index) {
            block.end_line = line;
        }
        true
    }
}

/// The blocks of `text`, in the order they open; `None` when they do not match each other, since
/// nothing can then be said of them.
#[must_use]
pub fn blocks(text: &str) -> Option<Vec<Block>> {
    let tokens = tokens(text);
    let mut reader = Reader::default();
    // Whether the next token starts an expression.
    let mut expects_expression = false;
    // For each open `{`, the number of blocks open around it: there, `;` separates values.
    let mut tables = Vec::new();
    for (index, &Token { line, text: word }) in tokens.iter().enumerate() {
        let in_expression = reader.open.last() == Some(&Open::IfExpression);
        let mut next_is_expression =
            BEFORE_EXPRESSION.contains(&word) && !(word == ">" && closes_generics(&tokens, index));
        match word {
            "{" => tables.push(reader.open.len()),
            "}" => _ = tables.pop(),
            ";" => next_is_expression = tables.last() == Some(&reader.open.len()),
            "function" => reader.open_function(line, function_name(&tokens, index)),
            "if" if expects_expression => reader.open.push(Open::IfExpression),
            "if" => reader.open(line, Open::If),
            "for" | "while" => reader.open(line, |index| Open::Loop(index, true)),
            "do" => match reader.open.last_mut() {
                Some(Open::Loop(_, awaiting @ true)) => *awaiting = false,
                _ => reader.open(line, Open::Do),
            },
            "repeat" => reader.open(line, Open::Repeat),
            "then" | "elseif" => next_is_expression |= in_expression || word == "elseif",
            "else" if in_expression => {
                reader.open.pop();
                next_is_expression = true;
            }
            "end" | "until" if !reader.close(line, word == "until") => return None,
            _ => {}
        }
        expects_expression = next_is_expression;
    }
    reader.open.iter().all(|&open| open == Open::IfExpression).then_some(reader.blocks)
}
