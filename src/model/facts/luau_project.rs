//! What the logic of a project writes, all its files together: the tables, the values of the
//! constants and of the fields of `self`, and the calls of each function.

use crate::core::luau::tree::Tree;
use crate::model::facts::luau_blocks::{Blocks, Function};
use crate::model::facts::luau_code::{LuauCode, content, is_name};
use std::collections::{BTreeMap, BTreeSet};

/// The words from the first to the second, excluded, of the file of this number among the logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) struct Place {
    pub file: usize,
    pub from: usize,
    pub to: usize,
}

impl Place {
    /// What is before the mark and the last word at `last`: `self` of `self.name`.
    pub const fn before(self, last: usize) -> Self {
        Self { to: if last > self.from { last - 1 } else { self.from }, ..self }
    }
}

/// A value of a table, and its key.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Entry<'text> {
    pub key: Key<'text>,
    pub place: Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) enum Key<'text> {
    /// `name = …` or `["name"] = …`.
    Name(&'text str),
    /// None is written: the rank is the key.
    Rank,
    /// `[…] = …`.
    Other,
}

/// A table written in the logic: its file and the position of its `{`.
pub(in crate::model) type Table = (usize, usize);

/// What a call gives to a function.
#[derive(Debug, Clone)]
pub(in crate::model) struct Call {
    items: Vec<Place>,
    /// How many items come before the first parameter.
    skipped: usize,
    /// Whether the object, before `:`, is the first parameter.
    is_shifted: bool,
    /// Whether the last item may give several values.
    is_open: bool,
}

/// What a call gives to one parameter.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) enum Given {
    Value(Place),
    Nothing,
    Unknown,
}

impl Call {
    pub(in crate::model) fn given(&self, position: usize) -> Given {
        let Some(rank) = (position + self.skipped).checked_sub(usize::from(self.is_shifted)) else {
            return Given::Unknown;
        };
        match self.items.get(rank) {
            Some(place) => Given::Value(*place),
            None if self.is_open => Given::Unknown,
            None => Given::Nothing,
        }
    }
}

/// The logic of a project, read whole.
#[derive(Debug)]
pub(in crate::model) struct Project<'code, 'text> {
    codes: Vec<&'code LuauCode<'text>>,
    blocks: Vec<Blocks<'text>>,
    tables: Vec<BTreeMap<usize, Vec<Entry<'text>>>>,
    /// The positions of each name in each file.
    places: Vec<BTreeMap<&'text str, Vec<usize>>>,
}

fn places_of<'text>(code: &LuauCode<'text>) -> BTreeMap<&'text str, Vec<usize>> {
    let mut places: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for index in (0..code.count()).filter(|&index| is_name(code.text(index))) {
        places.entry(code.text(index)).or_default().push(index);
    }
    places
}

impl<'code, 'text> Project<'code, 'text> {
    pub(in crate::model) fn new(codes: Vec<(&'code LuauCode<'text>, &Tree)>) -> Self {
        let blocks = codes.iter().map(|&(code, tree)| Blocks::read(code, tree)).collect();
        let codes = codes.into_iter().map(|(code, _)| code).collect();
        let mut project = Self { codes, blocks, tables: Vec::new(), places: Vec::new() };
        project.places = project.codes.iter().map(|code| places_of(code)).collect();
        project.tables = (0..project.codes.len()).map(|file| project.read_tables(file)).collect();
        project
    }

    pub(in crate::model) fn code(&self, file: usize) -> Option<&'code LuauCode<'text>> {
        self.codes.get(file).copied()
    }

    pub(in crate::model) fn blocks(&self, file: usize) -> Option<&Blocks<'text>> {
        self.blocks.get(file)
    }

    /// Whether every file was read: one that was not may hold a table or a call that counts.
    fn is_whole(&self) -> bool {
        self.blocks.iter().all(|blocks| blocks.is_whole)
    }

    /// The positions in `file` of the word `name`.
    fn places(&self, file: usize, name: &str) -> impl Iterator<Item = usize> {
        self.places.get(file).and_then(|places| places.get(name)).into_iter().flatten().copied()
    }

    fn text(&self, file: usize, index: usize) -> &'text str {
        self.codes.get(file).map_or("", |code| code.text(index))
    }

    fn read_tables(&self, file: usize) -> BTreeMap<usize, Vec<Entry<'text>>> {
        let count = self.codes.get(file).map_or(0, |code| code.count());
        let openings = (0..count).filter(|&index| self.text(file, index) == "{");
        openings.filter_map(|open| Some((open, self.read_entries(file, open)?))).collect()
    }

    /// Each file of the logic, with its number.
    pub(in crate::model) fn files(&self) -> impl Iterator<Item = (usize, &LuauCode<'text>)> {
        self.codes.iter().copied().enumerate()
    }

    /// The items that the bracket at `open` holds, and the position of the one that closes it.
    pub(in crate::model) fn items(&self, file: usize, open: usize) -> Option<(Vec<Place>, usize)> {
        let (code, blocks) = (self.codes.get(file)?, self.blocks.get(file)?);
        let (mut found, mut from, mut index) = (Vec::new(), open + 1, open + 1);
        loop {
            match code.text(index) {
                "" => return None,
                "function" => index = blocks.function_at(index)?.end + 1,
                mark @ (")" | "]" | "}" | "," | ";") => {
                    if index > from {
                        found.push(Place { file, from, to: index });
                    }
                    from = index + 1;
                    if !matches!(mark, "," | ";") {
                        return Some((found, index));
                    }
                    index += 1;
                }
                _ => index = code.skip(index),
            }
        }
    }

    fn read_entries(&self, file: usize, open: usize) -> Option<Vec<Entry<'text>>> {
        let code = self.codes.get(file)?;
        let (items, _) = self.items(file, open)?;
        let keyed = items.into_iter().map(|item| {
            let first = code.text(item.from);
            if is_name(first) && code.text(item.from + 1) == "=" {
                return Entry { key: Key::Name(first), place: Place { from: item.from + 2, ..item } };
            }
            let close = if first == "[" { code.expression_end(item.from + 1) } else { None };
            match close {
                Some(close) if code.text(close + 1) == "=" => {
                    let key = if close == item.from + 2 { content(code.text(item.from + 1)) } else { None };
                    Entry { key: key.map_or(Key::Other, Key::Name), place: Place { from: close + 2, ..item } }
                }
                _ => Entry { key: Key::Rank, place: item },
            }
        });
        Some(keyed.collect())
    }

    /// The entries of `table`.
    pub(in crate::model) fn entries(&self, table: Table) -> &[Entry<'text>] {
        self.tables.get(table.0).and_then(|tables| tables.get(&table.1)).map_or(&[], Vec::as_slice)
    }

    /// The expression that starts at `from` and that a mark, a word or a new line ends; nothing for a
    /// form that is not followed (`if`, `function`, a comparison, a cast).
    pub(in crate::model) fn expression(&self, file: usize, from: usize) -> Option<Place> {
        let mut index = from;
        loop {
            let first = self.text(file, index);
            index = match first {
                "(" | "{" => self.items(file, index)?.1 + 1,
                "if" | "function" | "not" => return None,
                _ if is_name(first) || first.starts_with(['"', '\'', '`', '[']) => index + 1,
                _ if first.starts_with(|letter: char| letter.is_ascii_digit()) => index + 1,
                _ => return None,
            };
            loop {
                index = match self.text(file, index) {
                    "." | ":" => index + 2,
                    "(" | "[" | "{" => self.items(file, index)?.1 + 1,
                    _ => break,
                };
            }
            match self.text(file, index) {
                ".." | "or" | "+" | "-" => index += 1,
                "and" | "::" | "==" | "~=" | "<" | ">" | "<=" | ">=" | "*" | "/" | "//" | "%" | "^" => {
                    return None;
                }
                _ => return Some(Place { file, from, to: index }),
            }
        }
    }

    /// The value of `Class.NAME = …`, written once in the project and never changed.
    pub(in crate::model) fn constant(&self, class: &str, name: &str) -> Option<Place> {
        let is_class = class.starts_with(|letter: char| letter.is_ascii_uppercase());
        if class == "self" || !is_class && name.contains(|letter: char| letter.is_ascii_lowercase()) {
            return None;
        }
        let mut found = None;
        for (file, code) in self.codes.iter().enumerate() {
            // `Class[…] = …` may write any field, and `Class = …` all of them.
            let is_replaced = |index| code.before(index) != "local" && code.is_written(index, index + 1);
            let mut classes = self.places(file, class).filter(|&index| !code.is_field(index));
            if classes.any(|index| is_replaced(index) || code.is_changed(index)) {
                return None;
            }
            for index in self.places(file, name) {
                let is_it = index > 1
                    && code.before(index) == "."
                    && code.text(index - 2) == class
                    && !code.is_field(index - 2);
                if !is_it {
                    continue;
                }
                let is_function = code.before(index - 2) == "function";
                if code.is_changed(index) || is_function {
                    return None;
                }
                if code.is_written(index - 2, index + 1) {
                    if found.is_some() || code.text(index + 1) != "=" {
                        return None;
                    }
                    found = Some(self.expression(file, index + 2)?);
                }
            }
        }
        found
    }

    /// The writes of the field `name` of any object in `file`: where the value starts.
    fn field_writes(&self, file: usize, name: &str) -> impl Iterator<Item = (usize, usize)> {
        let code = self.codes.get(file).copied();
        self.places(file, name).filter_map(move |index| {
            let code = code.filter(|code| code.before(index) == ".")?;
            let start = code.path_start(index)?;
            (code.is_written(start, index + 1) || code.is_changed(index)).then_some((start, index + 1))
        })
    }

    /// Whether one of `files` writes the field `name` of an object, or changes the table it holds.
    pub(in crate::model) fn is_field_written(&self, mut files: impl Iterator<Item = usize>, name: &str) -> bool {
        files.any(|file| self.field_writes(file, name).next().is_some())
    }

    /// All the values that the project gives to the field `name` of an object, `nil` left out; nothing
    /// when one cannot be read, or when `reader`, the file that reads the field, writes `self[…]` or
    /// has a function of that name.
    pub(in crate::model) fn field_values(&self, reader: usize, name: &str) -> Option<Vec<Place>> {
        let mut functions = self.blocks.get(reader).into_iter().flat_map(|blocks| &blocks.functions);
        let is_function = functions.any(|function| function.name == Some(name) && !function.is_local);
        let is_opened =
            self.codes.get(reader).is_none_or(|code| self.places(reader, "self").any(|index| code.is_changed(index)));
        if is_function || is_opened || !self.is_whole() {
            return None;
        }
        let mut found = Vec::new();
        for (file, code) in self.codes.iter().enumerate() {
            for (start, end) in self.field_writes(file, name) {
                if code.text(end) != "=" || code.before(start) == "," {
                    return None;
                }
                found.push(self.expression(file, end + 1)?);
            }
        }
        let entries = self.tables.iter().flat_map(BTreeMap::values).flatten();
        found.extend(entries.filter(|entry| entry.key == Key::Name(name)).map(|entry| entry.place));
        found.retain(|place| place.to != place.from + 1 || self.text(place.file, place.from) != "nil");
        Some(found)
    }

    /// The tables of the project that `owner` may be: those that have `field` and all the other fields
    /// read from it. Nothing when the logic also writes `….field = …`.
    pub(in crate::model) fn alike(&self, owner: Place, field: &'text str) -> Option<Vec<Table>> {
        let is_self = self.text(owner.file, owner.from) == "self";
        if is_self || !self.is_whole() || self.is_field_written(0..self.codes.len(), field) {
            return None;
        }
        let mut read = BTreeSet::from([field]);
        if owner.to == owner.from + 1 {
            read.extend(self.blocks.get(owner.file)?.fields_read(self.codes.get(owner.file)?, owner.from));
        }
        let has = |table: Table, name: &str| self.entries(table).iter().any(|entry| entry.key == Key::Name(name));
        let all = self.tables.iter().enumerate();
        let all = all.flat_map(|(file, tables)| tables.keys().map(move |&open| (file, open)));
        let having: Vec<Table> = all.filter(|&table| has(table, field)).collect();
        let whole: Vec<Table> =
            having.iter().copied().filter(|&table| read.iter().all(|name| has(table, name))).collect();
        Some(if whole.is_empty() { having } else { whole })
    }

    /// The word before the `.` or the `:` of the name at `index`, when it stands alone.
    fn owner(&self, file: usize, index: usize) -> Option<&'text str> {
        let code = self.codes.get(file)?;
        let owner = index.checked_sub(2).filter(|&owner| code.is_field(index) && !code.is_field(owner))?;
        Some(code.text(owner)).filter(|text| is_name(text))
    }

    /// The calls of the function `number` of `file`, and whether they are its own for certain; nothing
    /// when it is also used without being called.
    pub(in crate::model) fn calls(&self, file: usize, number: usize) -> Option<(Vec<Call>, bool)> {
        let function = self.blocks.get(file)?.functions.get(number)?;
        let name = function.name.filter(|_| function.is_local || self.is_whole())?;
        let all = self.blocks.iter().enumerate();
        let all = all.flat_map(|(file, blocks)| blocks.functions.iter().map(move |other| (file, other)));
        let same: Vec<(usize, &Function<'text>)> =
            all.filter(|(_, other)| other.name == Some(name) && !other.is_local).collect();
        let class = self.owner(file, function.word);
        let is_class = |owner: &str| same.iter().any(|(file, other)| self.owner(*file, other.word) == Some(owner));
        let has_method = same.iter().any(|(_, other)| other.is_method);
        let mut is_sure = function.is_local || same.len() <= 1;
        let mut found = Vec::new();
        for (index, code) in self.codes.iter().enumerate() {
            if function.is_local && index != file {
                continue;
            }
            let has_its_own = index != file && same.iter().any(|(other, _)| *other == index);
            for word in self.places(index, name) {
                let is_defined = self.blocks.get(index)?.functions.iter().any(|other| other.word == word);
                if is_defined || code.is_field(word) == function.is_local || self.is_key(index, word) {
                    continue;
                }
                let owner = self.owner(index, word);
                let is_dot = code.before(word) == ".";
                let is_other = match owner {
                    Some(owner) if Some(owner) == class => false,
                    Some(owner) if is_class(owner) => continue,
                    // `Parent.f(self, …)` is the function of another class.
                    Some(_) if is_dot && function.is_method && code.text(word + 1) == "(" => true,
                    _ => has_its_own || !is_dot && !function.is_method && has_method,
                };
                if !is_dot && class.is_some_and(|class| self.is_never_built(index, word, class)) {
                    continue;
                }
                if is_other || is_dot && code.text(word + 1) != "(" && self.is_value(index, name) {
                    is_sure = false;
                    continue;
                }
                found.push(self.call(index, word, function)?);
            }
        }
        Some((found, is_sure))
    }

    /// Whether the call at `word` only passes `…` on, as `object:init(...)` in `Class:new(...)`, and
    /// nothing calls that function on `class`: the call is then for other classes.
    fn is_never_built(&self, file: usize, word: usize, class: &str) -> bool {
        let is_relay =
            self.text(file, word + 1) == "(" && self.text(file, word + 2) == "..." && self.text(file, word + 3) == ")";
        // The functions are in the order they open: the last one that holds the call is the closest.
        let around = self
            .blocks
            .get(file)
            .and_then(|blocks| blocks.functions.iter().rfind(|function| (function.word..function.end).contains(&word)));
        let Some(name) = around.and_then(|function| function.name).filter(|_| is_relay) else { return false };
        let mut files = 0..self.codes.len();
        files.all(|file| self.places(file, name).all(|index| self.owner(file, index) != Some(class)))
    }

    /// The call of `function` whose name is at `word`.
    fn call(&self, file: usize, word: usize, function: &Function<'_>) -> Option<Call> {
        let code = self.codes.get(file)?;
        let items = if code.text(word + 1) == "(" {
            self.items(file, word + 1)?.0
        } else {
            content(code.text(word + 1))?;
            vec![Place { file, from: word + 1, to: word + 2 }]
        };
        let is_open = items.last().is_some_and(|last| self.is_several(*last));
        // `a:f(x)` gives `a` first, as `function A:f(x)` receives it.
        let (skipped, is_shifted) = (usize::from(function.is_method), code.before(word) == ":");
        Some(Call { items, skipped, is_shifted, is_open })
    }

    /// Whether the expression at `place` may give several values.
    pub(in crate::model) fn is_several(&self, place: Place) -> bool {
        place.to.checked_sub(1).is_some_and(|last| matches!(self.text(place.file, last), ")" | "..."))
    }

    /// Whether the file gives to the field `name` of a table a value that is not a function.
    fn is_value(&self, file: usize, name: &str) -> bool {
        let entries = self.tables.get(file).into_iter().flat_map(BTreeMap::values).flatten();
        let mut values = entries.filter(|entry| entry.key == Key::Name(name)).peekable();
        values.peek().is_some() && values.all(|entry| self.text(file, entry.place.from) != "function")
    }

    /// Whether the word at `index` is the key of a table.
    fn is_key(&self, file: usize, index: usize) -> bool {
        self.text(file, index + 1) == "="
            && self.tables.get(file).is_some_and(|tables| {
                let mut entries = tables.values().flatten();
                entries.any(|entry| matches!(entry.key, Key::Name(_)) && entry.place.from == index + 2)
            })
    }
}
