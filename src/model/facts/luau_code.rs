//! The words of a Luau file, for the rules that look for the names it gives to the scene: which
//! calls name what, which names are bound, and which are constants.

use crate::core::luau::tree::Tree;
use crate::core::luau::{Piece, constant_declarations, runs};
use crate::core::parallel::map_all;
use crate::core::path::extension;
use crate::model::maps::Maps;
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The marks of several characters, the longest first.
const MARKS: &[&str] =
    &["...", "..=", "//=", "..", "==", "~=", "<=", ">=", "->", "::", "+=", "-=", "*=", "/=", "%=", "^=", "//"];

/// The marks that write their left side.
const ASSIGNING: &[&str] = &["=", "+=", "-=", "*=", "/=", "//=", "%=", "^=", "..="];

/// What, after a text, makes it only a part of a value.
const JOINING: &[&str] = &["..", "==", "~=", "<", ">", "<=", ">=", "and", "or"];

/// The most characters of an expression that a message cites.
const CITED: usize = 60;

/// One word of code: its line, its place in the file and its text (a string is one word, its quotes included).
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Word<'text> {
    pub line: usize,
    start: usize,
    pub text: &'text str,
}

pub(in crate::model) fn is_name(text: &str) -> bool {
    text.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_')
}

/// What is between the quotes, or the long brackets, of the string `text`.
pub(in crate::model) fn content(text: &str) -> Option<&str> {
    if let Some(rest) = text.strip_prefix(['"', '\'']) {
        return rest.strip_suffix(['"', '\'']);
    }
    let rest = text.strip_prefix('[')?.trim_start_matches('=').strip_prefix('[')?;
    rest.strip_suffix(']')?.trim_end_matches('=').strip_suffix(']')
}

/// What is between the backquotes of `text`.
fn backquoted(text: &str) -> Option<&str> {
    text.strip_prefix('`').and_then(|rest| rest.strip_suffix('`'))
}

/// What is known before and after the holes of `text`, between backquotes.
fn known_ends(text: &str) -> Option<(&str, &str)> {
    let inside = backquoted(text)?;
    Some((inside.split_once('{')?.0, inside.rsplit_once('}')?.1))
}

/// Length of the word, the number or the mark that starts `text`, whose first character is `first`.
fn code_word_length(text: &str, first: char) -> usize {
    let run = |accepts: fn(u8) -> bool| text.bytes().position(|byte| !accepts(byte)).unwrap_or(text.len());
    if first.is_ascii_alphabetic() || first == '_' {
        return run(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    }
    if first.is_ascii_digit() {
        return run(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.'));
    }
    // Most marks have one character: the second one tells it at once.
    let may_be_long = matches!(text.as_bytes().get(1), Some(b'.' | b'=' | b'>' | b':' | b'/'));
    let mark = MARKS.iter().filter(|_| may_be_long).find(|mark| text.starts_with(**mark));
    let next = text.char_indices().nth(1).map_or(text.len(), |(position, _)| position);
    mark.map_or(next, |mark| mark.len())
}

/// The words, numbers and marks of `code`, each with its place in it.
fn code_words(code: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut position = 0;
    std::iter::from_fn(move || {
        let rest = code.get(position..)?;
        let (blank, first) = rest.char_indices().find(|(_, letter)| !letter.is_whitespace())?;
        let start = position + blank;
        position = start + code_word_length(code.get(start..)?, first);
        Some((start, code.get(start..position)?))
    })
}

/// Adds the words of `code`, which starts on `line` at `start` in the file, to `found`.
fn read_code<'text>(code: &'text str, mut start: usize, line: &mut usize, found: &mut Vec<Word<'text>>) {
    for part in code.split_inclusive('\n') {
        found.extend(code_words(part).map(|(at, text)| Word { line: *line, start: start + at, text }));
        start += part.len();
        *line += usize::from(part.ends_with('\n'));
    }
}

/// The words of `text`, without its comments.
fn words(text: &str) -> Vec<Word<'_>> {
    let mut found = Vec::new();
    // `start..end` is the code read since the last string or comment.
    let (mut line, mut start, mut end) = (1, 0, 0);
    for (kind, piece) in runs(text) {
        let from = end;
        end += piece.len();
        if kind == Piece::Code && !piece.starts_with('`') {
            continue;
        }
        read_code(text.get(start..from).unwrap_or_default(), start, &mut line, &mut found);
        start = end;
        if kind != Piece::Comment {
            found.push(Word { line, start: from, text: piece });
        }
        line += piece.matches('\n').count();
    }
    read_code(text.get(start..end).unwrap_or_default(), start, &mut line, &mut found);
    for index in constant_declarations(found.iter().map(|word| word.text)) {
        if let Some(constant) = found.get_mut(index) {
            constant.text = "local";
        }
    }
    found
}

/// The name that a write gives to the scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::model) enum Written<'text> {
    /// A text, or a constant of the file.
    Name(&'text str),
    /// Texts and constants of the file joined by `..`: the whole name is known.
    Joined(String),
    /// A name built at run time: the first word of the expression and the one after it, then what is
    /// known of the start and of the end of the name, maybe nothing.
    Built { words: (usize, usize), start: String, end: String },
}

/// A file of Luau.
#[derive(Debug)]
pub(in crate::model) struct LuauCode<'text> {
    source: &'text str,
    words: Vec<Word<'text>>,
    /// The word of the other bracket, for each of the two words of a pair.
    pairs: HashMap<usize, usize>,
    /// The word after the expression that starts at each word.
    value_ends: HashMap<usize, usize>,
    /// The words between which a declaration names what it declares.
    heads: Vec<(usize, usize)>,
    /// Where each function starts and ends.
    bodies: Vec<(usize, usize)>,
    /// How many times each name is bound or written.
    bindings: BTreeMap<&'text str, usize>,
    /// The names that are a `local` text, never written again.
    constants: BTreeMap<&'text str, &'text str>,
    /// The fields `Class.NAME` of a `local` of the file that are a text, never written again.
    fields: BTreeMap<(&'text str, &'text str), &'text str>,
}

/// The code of each Luau file of `files`, with its index, from the trees of the run.
pub(in crate::model) fn luau_codes<'text>(
    files: &[Source<'text>],
    maps: &Maps<'text>,
) -> impl Iterator<Item = (usize, LuauCode<'text>)> {
    let reads = maps.read(files);
    let logic = reads.iter().enumerate().filter(|(_, file)| extension(file.source().path) == Some("luau"));
    let logic: Vec<_> = logic.collect();
    map_all(&logic, |&(index, file)| (index, LuauCode::new(file.source().text, file.script()))).into_iter()
}

impl<'text> LuauCode<'text> {
    /// The code of `text`, whose tree is `tree`.
    pub(in crate::model) fn new(text: &'text str, tree: &Tree) -> Self {
        let mut code = Self {
            source: text,
            words: words(text),
            pairs: HashMap::new(),
            value_ends: HashMap::new(),
            heads: Vec::new(),
            bodies: Vec::new(),
            bindings: BTreeMap::new(),
            constants: BTreeMap::new(),
            fields: BTreeMap::new(),
        };
        let outline = tree.outline();
        let word = |at: usize| code.word_at(at);
        let pairs = outline.pairs.iter().filter_map(|&(open, close)| Some((word(open)?, word(close)?)));
        let pairs = pairs.flat_map(|(open, close)| [(open, close), (close, open)]).collect();
        let ends = outline.expression_ends.iter().filter_map(|(&first, &last)| Some((word(first)?, word(last)? + 1)));
        let value_ends = ends.collect();
        let heads = outline.heads.iter().map(|&(from, to)| (code.words_before(from), code.words_before(to))).collect();
        (code.pairs, code.value_ends, code.heads) = (pairs, value_ends, heads);
        let bodies = outline.functions.iter().filter_map(|&(from, to)| Some((code.word_at(from)?, code.word_at(to)?)));
        code.bodies = bodies.collect();
        code.bind();
        code.bind_fields();
        code
    }

    /// How many words start before the byte `at`.
    pub(in crate::model) fn words_before(&self, at: usize) -> usize {
        self.words.partition_point(|word| word.start < at)
    }

    /// The word that starts at the byte `at`.
    pub(in crate::model) fn word_at(&self, at: usize) -> Option<usize> {
        let index = self.words_before(at);
        self.words.get(index).filter(|word| word.start == at).map(|_| index)
    }

    /// The word after the bracket that closes the one at `index`, or after the word itself.
    pub(in crate::model) fn skip(&self, index: usize) -> usize {
        self.pairs.get(&index).filter(|&&close| close > index).map_or(index, |&close| close) + 1
    }

    /// The position after the value that starts at `from`; the end of the file when none is read there.
    pub(in crate::model) fn value_end(&self, from: usize) -> usize {
        self.value_ends.get(&from).copied().unwrap_or(self.words.len())
    }

    /// Whether the word at `index` is one of the names or types that a `local` or a `for` declares.
    pub(in crate::model) fn is_declared(&self, index: usize) -> bool {
        self.heads.iter().any(|&(from, to)| from < index && index < to)
    }

    pub(in crate::model) fn text(&self, index: usize) -> &'text str {
        self.words.get(index).map_or("", |word| word.text)
    }

    pub(in crate::model) fn line(&self, index: usize) -> usize {
        self.words.get(index).map_or(0, |word| word.line)
    }

    pub(in crate::model) fn before(&self, index: usize) -> &'text str {
        index.checked_sub(1).map_or("", |previous| self.text(previous))
    }

    /// Whether the word at `index` is a field or a method of what comes before.
    pub(in crate::model) fn is_field(&self, index: usize) -> bool {
        matches!(self.before(index), "." | ":")
    }

    /// Whether a comment is between the word at `index` and the next one.
    pub(in crate::model) fn is_commented_after(&self, index: usize) -> bool {
        let start = self.words.get(index).map_or(0, |word| word.start + word.text.len());
        let end = self.words.get(index + 1).map_or(self.source.len(), |word| word.start);
        self.source.get(start..end).is_some_and(|gap| gap.contains("--"))
    }

    /// The names that the text between backquotes at `index` reads in its holes.
    pub(in crate::model) fn names_in_holes(&self, index: usize) -> Vec<&'text str> {
        let Some(inside) = backquoted(self.text(index)) else { return Vec::new() };
        let (mut found, mut depth, mut start) = (Vec::new(), 0_usize, 0);
        for (position, letter) in inside.char_indices() {
            match letter {
                '{' => {
                    if depth == 0 {
                        start = position + 1;
                    }
                    depth += 1;
                }
                '}' if depth == 1 => {
                    depth = 0;
                    // A text inside a hole may itself have holes: every word of the hole is taken.
                    let hole = inside.get(start..position).unwrap_or_default();
                    found.extend(code_words(hole).map(|(_, word)| word).filter(|word| is_name(word)));
                }
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        found
    }

    /// How many words the file has.
    pub(in crate::model) fn count(&self) -> usize {
        self.words.len()
    }

    /// Whether the table whose name, or last field, is at `index` is changed there: `name[…] = …`,
    /// `table.insert(name, …)` or `rawset(name, …)`.
    pub(in crate::model) fn is_changed(&self, index: usize) -> bool {
        let is_filled = self.text(index + 1) == "["
            && self.target_end(index).is_some_and(|end| ASSIGNING.contains(&self.text(end)));
        is_filled || self.is_argument_of(index, &["insert", "remove", "clear", "move", "rawset"])
    }

    /// Whether the table at `index` is put in another order there: `table.sort(name)`.
    pub(in crate::model) fn is_sorted(&self, index: usize) -> bool {
        self.is_argument_of(index, &["sort"])
    }

    /// Whether the table at `index` is the first argument of one of `functions`.
    fn is_argument_of(&self, index: usize, functions: &[&str]) -> bool {
        let given = self.target_start(index + 1).and_then(|start| start.checked_sub(2));
        self.text(index + 1) != "."
            && given.is_some_and(|function| self.text(function + 1) == "(" && functions.contains(&self.text(function)))
    }

    /// Whether `change` holds somewhere in the file for the name at `name`. A field is only the same
    /// name as a field: `other.list` is not the table `list`.
    pub(in crate::model) fn is_any_changed(&self, name: usize, change: impl Fn(&Self, usize) -> bool) -> bool {
        let is_same = |index| self.text(index) == self.text(name) && self.is_field(index) == self.is_field(name);
        (0..self.count()).any(|index| is_same(index) && change(self, index))
    }

    /// The name given at `index`: a text, or a constant of the file.
    fn name_at(&self, index: usize) -> Option<&'text str> {
        let text = self.text(index);
        content(text).or_else(|| self.constants.get(text).copied())
    }

    /// The name given by the words from `from` to `to`: a text, a constant of the file or `Class.NAME`.
    pub(in crate::model) fn name_in(&self, from: usize, to: usize) -> Option<&'text str> {
        if to == from + 1 {
            return self.name_at(from);
        }
        let is_field = to == from + 3 && self.text(from + 1) == ".";
        is_field.then(|| self.fields.get(&(self.text(from), self.text(from + 2))).copied())?
    }

    /// The expression from `from` to `to` as the file writes it, on one line and cut when long.
    pub(in crate::model) fn expression(&self, from: usize, to: usize) -> String {
        let start = self.words.get(from).map_or(0, |word| word.start);
        let end =
            to.checked_sub(1).and_then(|last| self.words.get(last)).map_or(0, |word| word.start + word.text.len());
        let whole = self.source.get(start..end).unwrap_or_default();
        let line = whole.split_whitespace().collect::<Vec<_>>().join(" ");
        match line.char_indices().nth(CITED) {
            Some((cut, _)) => format!("{}…", line.get(..cut).unwrap_or_default()),
            None => line,
        }
    }

    /// The position of the bracket that the one at `index` closes.
    pub(in crate::model) fn opening_of(&self, index: usize) -> Option<usize> {
        self.pairs.get(&index).copied().filter(|&open| open < index)
    }

    /// The first word of the target (`a`, `a.b`, `a[1].c`) that ends before `end`.
    pub(in crate::model) fn target_start(&self, end: usize) -> Option<usize> {
        let mut position = end.checked_sub(1)?;
        loop {
            if self.text(position) == "]" {
                position = self.opening_of(position)?.checked_sub(1)?;
            } else if !is_name(self.text(position)) {
                return None;
            } else if self.before(position) == "." {
                position = position.checked_sub(2)?;
            } else {
                return Some(position);
            }
        }
    }

    /// The position after the target that starts at `start`.
    fn target_end(&self, start: usize) -> Option<usize> {
        if !is_name(self.text(start)) {
            return None;
        }
        let mut position = start + 1;
        loop {
            match self.text(position) {
                "[" => position = self.skip(position),
                "" => return None,
                "." => position += 2,
                _ => return Some(position),
            }
        }
    }

    /// Whether the word at `index` is directly in a table, where `a, b = 1` is a value and a key: in
    /// `{ f = function() … end }`, the words of the function are not.
    pub(in crate::model) fn is_in_table(&self, index: usize) -> bool {
        let mut position = index;
        let open = loop {
            let Some(previous) = position.checked_sub(1) else { break None };
            position = match self.text(previous) {
                "}" | ")" | "]" => self.opening_of(previous).unwrap_or(previous),
                "{" | "(" | "[" => break Some(previous),
                _ => previous,
            };
        };
        open.is_some_and(|open| {
            self.text(open) == "{" && !self.bodies.iter().any(|&(from, to)| open < from && from < index && index < to)
        })
    }

    /// Whether the target from `start` to `end` is written: alone, or among the targets of one
    /// assignment, which a list of a call or of a table is not.
    pub(in crate::model) fn is_written(&self, start: usize, end: usize) -> bool {
        let mut after = end;
        while self.text(after) == "," {
            let Some(next) = self.target_end(after + 1) else { return false };
            after = next;
        }
        if after > end && self.is_in_table(start) {
            return false;
        }
        if !ASSIGNING.contains(&self.text(after)) {
            return false;
        }
        if after == end && self.before(start) != "," {
            return true;
        }
        let mut first = start;
        while self.before(first) == "," {
            let Some(previous) = self.target_start(first - 1) else { return false };
            first = previous;
        }
        !matches!(self.before(first), "{" | "(" | "[" | "=" | "local")
    }

    /// Counts what `local`, `for`, the parameters and the assignments bind, then keeps the constants.
    fn bind(&mut self) {
        let mut bound: Vec<&'text str> = Vec::new();
        let mut texts: Vec<(&'text str, &'text str)> = Vec::new();
        let mut brackets: Vec<&str> = Vec::new();
        for index in 0..self.words.len() {
            let text = self.text(index);
            match text {
                "(" | "[" | "{" => brackets.push(text),
                ")" | "]" | "}" => {
                    brackets.pop();
                }
                "local" if self.text(index + 1) == "function" => bound.push(self.text(index + 2)),
                "local" => {
                    self.bound_list(index + 1, &mut bound);
                    texts.extend(self.constant_at(index + 1));
                }
                "for" => self.bound_list(index + 1, &mut bound),
                "function" => {
                    self.parameters(index + 1, &mut bound);
                }
                _ if is_name(text) && !self.is_field(index) && self.before(index) != "local" => {
                    let is_key = brackets.last() == Some(&"{")
                        && matches!(self.before(index), "{" | "," | ";")
                        && self.text(index + 1) == "=";
                    if !is_key && self.is_written(index, index + 1) {
                        bound.push(text);
                    }
                }
                _ => {}
            }
        }
        for name in bound {
            *self.bindings.entry(name).or_default() += 1;
        }
        let once = texts.into_iter().filter(|(name, _)| self.bindings.get(name) == Some(&1));
        self.constants = once.collect();
    }

    /// Keeps the fields `Class.NAME = "value"` written once, where `Class` is a `local` bound once and
    /// none of its fields is written through `Class[…]`.
    fn bind_fields(&mut self) {
        let mut locals: Vec<&'text str> = Vec::new();
        for index in (0..self.words.len()).filter(|&index| self.text(index) == "local") {
            self.bound_list(index + 1, &mut locals);
        }
        let classes: BTreeSet<&str> = locals.into_iter().filter(|name| self.bindings.get(name) == Some(&1)).collect();
        let mut opened: BTreeSet<&str> = BTreeSet::new();
        let mut written: BTreeMap<(&'text str, &'text str), Vec<Option<&'text str>>> = BTreeMap::new();
        for index in 0..self.words.len() {
            let class = self.text(index);
            if !classes.contains(class) || self.is_field(index) {
                continue;
            }
            let Some(end) = self.target_end(index) else { continue };
            let is_function = self.before(index) == "function";
            if !is_function && !self.is_written(index, end) {
                continue;
            }
            if self.text(index + 1) == "[" {
                opened.insert(class);
            } else if matches!(self.text(index + 1), "." | ":") {
                let value = self.constant_at(index + 2).filter(|_| !is_function && end == index + 3);
                written.entry((class, self.text(index + 2))).or_default().push(value.map(|(_, value)| value));
            }
        }
        self.fields = written
            .into_iter()
            .filter(|((class, _), _)| !opened.contains(class))
            .filter_map(|(field, values)| match values.as_slice() {
                [Some(value)] => Some((field, *value)),
                _ => None,
            })
            .collect();
    }

    /// The name and the value of `name = "value"` or `name: Type = "value"` at `index`.
    fn constant_at(&self, index: usize) -> Option<(&'text str, &'text str)> {
        let equals = if self.text(index + 1) == ":" { index + 3 } else { index + 1 };
        let value = content(self.text(equals + 1))?;
        (self.text(equals) == "=" && !JOINING.contains(&self.text(equals + 2))).then(|| (self.text(index), value))
    }

    /// The names of the list after `local` or `for`, their types skipped.
    pub(in crate::model) fn bound_list(&self, from: usize, bound: &mut Vec<&'text str>) {
        let mut index = from;
        while is_name(self.text(index)) {
            bound.push(self.text(index));
            index += 1;
            if self.text(index) == ":" {
                let mut depth = 0_usize;
                index += 1;
                while index < self.words.len() {
                    match self.text(index) {
                        "(" | "{" | "[" | "<" => depth += 1,
                        ")" | "}" | "]" | ">" => depth = depth.saturating_sub(1),
                        "," | "=" | "in" if depth == 0 => break,
                        _ if depth == 0 && self.line(index) != self.line(index - 1) => break,
                        _ => {}
                    }
                    index += 1;
                }
            }
            if self.text(index) != "," {
                return;
            }
            index += 1;
        }
    }

    /// Adds to `bound` the parameters of the function whose name, if any, starts at `from`; gives the
    /// position of the `)` that closes them.
    pub(in crate::model) fn parameters(&self, from: usize, bound: &mut Vec<&'text str>) -> Option<usize> {
        let opening = (from..self.words.len()).find(|&index| self.text(index) == "(")?;
        let mut depth = 0_usize;
        for index in opening..self.words.len() {
            match self.text(index) {
                "(" | "{" | "[" | "<" => depth += 1,
                ")" | "}" | "]" | ">" => depth = depth.saturating_sub(1),
                text if depth == 1 && is_name(text) && matches!(self.before(index), "(" | ",") => bound.push(text),
                _ => {}
            }
            if depth == 0 {
                return Some(index);
            }
        }
        None
    }

    /// The line and the name of each call of one of `functions` whose first argument is a name.
    pub(in crate::model) fn named_calls(&self, functions: &BTreeSet<String>) -> Vec<(usize, &'text str)> {
        (0..self.words.len())
            .filter(|&index| functions.contains(self.text(index)))
            .filter_map(|index| {
                let name = if self.text(index + 1) == "(" {
                    self.expression_end(index + 2).and_then(|end| self.name_in(index + 2, end))
                } else {
                    content(self.text(index + 1))
                };
                Some((self.line(index), name?))
            })
            .collect()
    }

    /// The position of the first `,` or closing mark that ends the expression starting at `from`.
    pub(in crate::model) fn expression_end(&self, from: usize) -> Option<usize> {
        let mut index = from;
        while index < self.words.len() {
            if matches!(self.text(index), ")" | "]" | "}" | ",") {
                return Some(index);
            }
            index = self.skip(index);
        }
        None
    }

    /// The words from `from` to `to`, split at the `..` that no bracket holds.
    pub(in crate::model) fn joined_parts(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let (mut parts, mut start, mut index) = (Vec::new(), from, from);
        while index < to {
            if self.text(index) == ".." {
                parts.push((start, index));
                start = index + 1;
            }
            index = self.skip(index);
        }
        parts.push((start, to));
        parts
    }

    /// The name made by the expression from `from` to `to`.
    fn written_by(&self, from: usize, to: usize) -> Written<'text> {
        if let Some(name) = self.name_in(from, to) {
            return Written::Name(name);
        }
        let parts = self.joined_parts(from, to);
        // A text between backquotes without a hole is a plain name.
        if to == from + 1
            && let Some(inside) = backquoted(self.text(from))
            && !inside.contains('{')
        {
            return Written::Name(inside);
        }
        // What is known of one part: all of it, or the two ends of a text with holes.
        let known = |&(first, after): &(usize, usize)| -> (Option<&'text str>, &'text str, &'text str) {
            if let Some(name) = self.name_in(first, after) {
                return (Some(name), "", "");
            }
            if after != first + 1 {
                return (None, "", "");
            }
            if let Some((head, tail)) = known_ends(self.text(first)) {
                return (None, head, tail);
            }
            (backquoted(self.text(first)), "", "")
        };
        let mut start = String::new();
        let mut whole = 0;
        for part in &parts {
            let (all, head, _) = known(part);
            start.push_str(all.unwrap_or(head));
            if all.is_none() {
                break;
            }
            whole += 1;
        }
        if whole == parts.len() {
            return Written::Joined(start);
        }
        let mut end = String::new();
        let mut rest = parts.get(whole..).unwrap_or_default();
        while let Some((last, before)) = rest.split_last() {
            let (all, _, tail) = known(last);
            end = format!("{}{end}", all.unwrap_or(tail));
            if all.is_none() {
                break;
            }
            rest = before;
        }
        Written::Built { words: (from, to), start, end }
    }

    /// What is known of the names the code builds at run time, as `(start, end)`: texts joined by
    /// `..`, texts between backquotes with holes and format texts. A part that no name can hold
    /// (a space, a `/`) tells that no name is built there. Nothing known at all is kept in `fact[…]` only.
    pub(in crate::model) fn built_parts(&self) -> Vec<(&'text str, &'text str)> {
        let mut found = Vec::new();
        for (index, word) in self.words.iter().enumerate() {
            if let Some(ends) = known_ends(word.text) {
                found.push((index, ends));
            } else if let Some((head, tail)) = content(word.text).and_then(|inside| inside.split_once('%')) {
                let tail = tail.rsplit('%').next().unwrap_or(tail);
                let spec = tail.find(|letter: char| letter.is_ascii_alphabetic());
                found.push((index, (head, spec.and_then(|at| tail.get(at + 1..)).unwrap_or_default())));
            }
            if word.text != ".." {
                continue;
            }
            let first = self.operand_start(index);
            // The first `..` of a chain tells for all of it.
            if self.before(first) != ".." {
                let (mut last, mut after) = (index + 1, self.operand_end(index + 1));
                while self.text(after) == ".." {
                    (last, after) = (after + 1, self.operand_end(after + 1));
                }
                let start = self.name_in(first, index).unwrap_or_default();
                found.push((first, (start, self.name_in(last, after).unwrap_or_default())));
            }
        }
        let fits = |part: &str| part.chars().all(|letter| letter.is_ascii_alphanumeric() || "_.".contains(letter));
        let is_fact = |first: usize| self.before(first) == "[" && first > 1 && self.text(first - 2) == "fact";
        found.retain(|&(first, (start, end))| {
            fits(start) && fits(end) && (is_fact(first) || !(start.is_empty() && end.is_empty()))
        });
        found.into_iter().map(|(_, ends)| ends).collect()
    }

    /// The position of the first word of `name` or `Class.NAME` that ends before `index`.
    fn operand_start(&self, index: usize) -> usize {
        let mut first = index.saturating_sub(1);
        while first > 1 && self.before(first) == "." {
            first -= 2;
        }
        first
    }

    /// The position after `name` or `Class.NAME` that starts at `first`.
    fn operand_end(&self, first: usize) -> usize {
        let mut after = first + 1;
        while self.text(after) == "." {
            after += 2;
        }
        after
    }

    /// Every word and text of the code, one by line, the words joined by dots kept as one.
    pub(in crate::model) fn cited_text(&self) -> String {
        let mut cited = String::new();
        for (index, word) in self.words.iter().enumerate() {
            let joins = word.text == "." || self.before(index) == ".";
            if !joins {
                cited.push('\n');
            }
            cited.push_str(content(word.text).unwrap_or(word.text));
        }
        cited.push('\n');
        cited
    }

    /// Whether the call at `index` is in fact the definition of the function.
    fn is_definition(&self, index: usize) -> bool {
        let mut first = index;
        while self.is_field(first) {
            let Some(owner) = first.checked_sub(2) else { return false };
            first = owner;
        }
        self.before(first) == "function"
    }

    /// The line, the function and the name of each call of one of `functions` that writes a name.
    pub(in crate::model) fn setter_calls(
        &self,
        functions: &BTreeSet<String>,
    ) -> Vec<(usize, &'text str, Written<'text>)> {
        (0..self.words.len())
            .filter(|&index| functions.contains(self.text(index)) && !self.is_definition(index))
            .filter_map(|index| {
                let written = if self.text(index + 1) == "(" {
                    let end = self.expression_end(index + 2).filter(|&end| end > index + 2)?;
                    self.written_by(index + 2, end)
                } else {
                    Written::Name(content(self.text(index + 1))?)
                };
                Some((self.line(index), self.text(index), written))
            })
            .collect()
    }

    /// The line, the root and the name of each write of `root.name` or `root[…]`, for the roots that
    /// the file does not bind itself.
    pub(in crate::model) fn writes(&self, roots: &[&str]) -> Vec<(usize, &'text str, Written<'text>)> {
        (0..self.words.len())
            .filter(|&index| {
                let root = self.text(index);
                roots.contains(&root) && !self.bindings.contains_key(root) && !self.is_field(index)
            })
            .filter_map(|index| {
                let (written, end) = match self.text(index + 1) {
                    "." => (Written::Name(Some(self.text(index + 2)).filter(|name| is_name(name))?), index + 3),
                    "[" => {
                        let close = self.expression_end(index + 2).filter(|&close| close > index + 2)?;
                        (self.text(close) == "]").then(|| (self.written_by(index + 2, close), close + 1))?
                    }
                    _ => return None,
                };
                self.is_written(index, end).then(|| (self.line(index), self.text(index), written))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_is_cut_as_a_regular_expression_describes_it() {
        let word = regex::Regex::new(
            r"[A-Za-z_][A-Za-z0-9_]*|[0-9][0-9A-Za-z_.]*|\.\.\.|\.\.=|//=|\.\.|==|~=|<=|>=|->|::|\+=|-=|\*=|/=|%=|\^=|//|\S",
        )
        .unwrap();
        let pieces = [
            "a", "_b1", "9", "0x1F", ".", "=", "/", "~", "<", ">", "-", ":", "+", "*", "%", "^", " ", "\n", "é",
            "\u{a0}", "(",
        ];
        for first in pieces {
            for second in pieces {
                for third in pieces {
                    for fourth in ["a", "9", ".", "=", " ", "é"] {
                        let code = [first, second, third, fourth].concat();
                        let described: Vec<_> = word.find_iter(&code).map(|one| (one.start(), one.as_str())).collect();
                        assert_eq!(code_words(&code).collect::<Vec<_>>(), described, "{code:?}");
                    }
                }
            }
        }
    }
}
