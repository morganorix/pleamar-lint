//! Where the names that the logic writes come from, when the write does not say them: the tables of
//! the project, the lists that a `for` reads, and the calls of a function that writes its parameter.
//!
//! What cannot be read whole gives nothing: one value unknown among several leaves the write a doubt.

use crate::model::rules::luau_blocks::{Blocks, Function, Origin};
use crate::model::rules::luau_code::{LuauCode, content, is_name};
use std::collections::{BTreeMap, BTreeSet};

/// How many steps lead at most from a write to the text of its name.
const STEPS: usize = 8;

/// The most names that one write is followed to.
const MOST: usize = 256;

/// The words from the first to the second, excluded, of the file of this number among the logic.
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    pub file: usize,
    pub from: usize,
    pub to: usize,
}

/// A name that a write may give, and where the logic holds it.
#[derive(Debug, Clone)]
pub(super) struct Origins {
    /// The number of the file among the logic, the line and the name.
    pub names: Vec<(usize, usize, String)>,
    /// Whether the write gives these names for certain: neither joined, nor found by the name of a
    /// field or of a function that several objects have.
    pub is_sure: bool,
}

/// The tables written in one file: the position of the `{`, and the values with their key.
type Tables<'text> = BTreeMap<usize, Vec<(Option<&'text str>, Place)>>;

/// The logic of a project, read whole.
#[derive(Debug)]
pub(super) struct Project<'code, 'text> {
    codes: Vec<&'code LuauCode<'text>>,
    blocks: Vec<Blocks<'text>>,
    tables: Vec<Tables<'text>>,
}

impl<'code, 'text> Project<'code, 'text> {
    pub(super) fn new(codes: Vec<&'code LuauCode<'text>>) -> Self {
        let blocks = codes.iter().map(|code| Blocks::read(code)).collect();
        let mut project = Self { codes, blocks, tables: Vec::new() };
        project.tables = (0..project.codes.len()).map(|file| project.read_tables(file)).collect();
        project
    }

    /// Whether every file was read: one that was not may hold a table or a call that counts.
    fn is_whole(&self) -> bool {
        self.blocks.iter().all(|blocks| blocks.is_whole)
    }

    fn text(&self, file: usize, index: usize) -> &'text str {
        self.codes.get(file).map_or("", |code| code.text(index))
    }

    fn read_tables(&self, file: usize) -> Tables<'text> {
        let count = self.codes.get(file).map_or(0, |code| code.count());
        let openings = (0..count).filter(|&index| self.text(file, index) == "{");
        openings.filter_map(|open| Some((open, self.entries(file, open)?))).collect()
    }

    /// The items that the bracket at `open` holds, and the position of the one that closes it.
    fn items(&self, file: usize, open: usize) -> Option<(Vec<Place>, usize)> {
        let (code, blocks) = (self.codes.get(file)?, self.blocks.get(file)?);
        let (mut found, mut from, mut depth, mut index) = (Vec::new(), open + 1, 0_usize, open + 1);
        loop {
            match code.text(index) {
                "" => return None,
                "function" => index = blocks.end_of_function(index)?,
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" if depth > 0 => depth -= 1,
                mark @ (")" | "]" | "}" | "," | ";") if depth == 0 => {
                    if index > from {
                        found.push(Place { file, from, to: index });
                    }
                    from = index + 1;
                    if !matches!(mark, "," | ";") {
                        return Some((found, index));
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }

    /// The values of the table that starts at `open`, with their key when it is a name.
    fn entries(&self, file: usize, open: usize) -> Option<Vec<(Option<&'text str>, Place)>> {
        let code = self.codes.get(file)?;
        let (items, _) = self.items(file, open)?;
        let keyed = items.into_iter().map(|item| {
            let first = code.text(item.from);
            if is_name(first) && code.text(item.from + 1) == "=" {
                return (Some(first), Place { from: item.from + 2, ..item });
            }
            let close = if first == "[" { code.expression_end(item.from + 1) } else { None };
            match close {
                Some(close) if code.text(close + 1) == "=" => {
                    let key = if close == item.from + 2 { content(code.text(item.from + 1)) } else { None };
                    (key, Place { from: close + 2, ..item })
                }
                _ => (None, item),
            }
        });
        Some(keyed.collect())
    }

    /// The names that the expression at `place` may give, or nothing when one of them is unknown.
    pub(super) fn names(&self, place: Place) -> Option<Origins> {
        self.follow(place, STEPS)
    }

    fn follow(&self, place: Place, steps: usize) -> Option<Origins> {
        let steps = steps.checked_sub(1)?;
        let Place { file, from, to } = place;
        let code = self.codes.get(file)?;
        if let Some(name) = code.name_in(from, to) {
            return Some(Origins { names: vec![(file, code.line(from), name.to_owned())], is_sure: true });
        }
        let parts = code.joined_parts(from, to);
        if parts.len() > 1 {
            return self.joined(place, &parts, steps);
        }
        let last = to.checked_sub(1)?;
        if last == from {
            return match self.blocks.get(file)?.origin(code, from)? {
                Origin::Element(from, to) => {
                    let tables = self.tables_of(Place { file, from, to }, steps)?;
                    self.all(self.elements(&tables), steps)
                }
                Origin::Parameter { function, position } => self.calls(file, function, position, steps),
                Origin::Value(_) | Origin::Other => None,
            };
        }
        if code.text(last) == "]" {
            let open = code.opening_of(last).filter(|&open| open > from)?;
            let tables = self.tables_of(Place { to: open, ..place }, steps)?;
            return self.all(self.elements(&tables), steps);
        }
        if code.target_start(to) != Some(from) {
            return None;
        }
        let owner = Place { to: last.checked_sub(1)?, ..place };
        let field = code.text(last);
        if let Some(rows) = self.rows_of(owner, steps) {
            return self.all(self.fields(&rows, field), steps);
        }
        let found = self.all(self.fields(&self.alike(owner, field)?, field), steps)?;
        Some(Origins { is_sure: false, ..found })
    }

    /// The names of all of `places`, or nothing when there is none or one is unknown.
    fn all(&self, places: Vec<Place>, steps: usize) -> Option<Origins> {
        let mut found = Origins { names: Vec::new(), is_sure: true };
        for place in places {
            let one = self.follow(place, steps)?;
            found.names.extend(one.names);
            found.is_sure &= one.is_sure;
            if found.names.len() > MOST {
                return None;
            }
        }
        (!found.names.is_empty()).then_some(found)
    }

    /// The names made by `parts` joined, each placed where its first followed part is written.
    fn joined(&self, whole: Place, parts: &[(usize, usize)], steps: usize) -> Option<Origins> {
        let here = (whole.file, self.codes.get(whole.file)?.line(whole.from));
        let mut names = vec![(here.0, here.1, String::new())];
        for &(from, to) in parts {
            let ends = self.follow(Place { from, to, ..whole }, steps)?.names;
            if names.len() * ends.len() > MOST {
                return None;
            }
            let join = |(file, line, start): &(usize, usize, String)| {
                let place = (*file, *line);
                let start = start.clone();
                ends.iter()
                    .map(move |(file, line, end)| {
                        let (file, line) = if place == here { (*file, *line) } else { place };
                        (file, line, format!("{start}{end}"))
                    })
                    .collect::<Vec<_>>()
            };
            names = names.iter().flat_map(join).collect();
        }
        Some(Origins { names, is_sure: false })
    }

    /// The values of `tables`, each given by its file and its `{`.
    fn elements(&self, tables: &[(usize, usize)]) -> Vec<Place> {
        let entries = tables.iter().filter_map(|(file, open)| self.tables.get(*file)?.get(open));
        entries.flatten().map(|(_, place)| *place).collect()
    }

    /// The values of `field` in `tables`.
    fn fields(&self, tables: &[(usize, usize)], field: &str) -> Vec<Place> {
        let entries = tables.iter().filter_map(|(file, open)| self.tables.get(*file)?.get(open));
        entries.flatten().filter(|(key, _)| *key == Some(field)).map(|(_, place)| *place).collect()
    }

    /// The tables that `owner` may be when it is an element of a table that can be followed.
    fn rows_of(&self, owner: Place, steps: usize) -> Option<Vec<(usize, usize)>> {
        let steps = steps.checked_sub(1)?;
        let code = self.codes.get(owner.file)?;
        let last = owner.to.checked_sub(1)?;
        let table = if last == owner.from {
            match self.blocks.get(owner.file)?.origin(code, last)? {
                Origin::Element(from, to) => Place { from, to, ..owner },
                _ => return None,
            }
        } else if code.text(last) == "]" {
            Place { to: code.opening_of(last).filter(|&open| open > owner.from)?, ..owner }
        } else {
            return None;
        };
        let lists = self.tables_of(table, steps)?;
        let rows = self.elements(&lists).into_iter().map(|place| self.tables_of(place, steps));
        rows.collect::<Option<Vec<_>>>().map(|rows| rows.concat())
    }

    /// The tables that the expression at `place` is, each given by its file and its `{`.
    fn tables_of(&self, place: Place, steps: usize) -> Option<Vec<(usize, usize)>> {
        let steps = steps.checked_sub(1)?;
        let Place { file, from, to } = place;
        let code = self.codes.get(file)?;
        let inside = match (code.text(from), code.text(from + 1), code.text(from + 2), code.text(from + 3)) {
            ("{", ..) => return (self.items(file, from)?.1 + 1 == to).then(|| vec![(file, from)]),
            ("pairs" | "ipairs", "(", ..) => Some(from + 1),
            ("table", ".", "freeze", "(") => Some(from + 3),
            _ => None,
        };
        if let Some(open) = inside {
            let (items, close) = self.items(file, open)?;
            return match items.as_slice() {
                &[one] if close + 1 == to => self.tables_of(one, steps),
                _ => None,
            };
        }
        if to == from + 1 {
            let Origin::Value(start) = self.blocks.get(file)?.origin(code, from)? else { return None };
            let is_same = |index| !code.is_field(index) && code.text(index) == code.text(from);
            if (0..code.count()).any(|index| is_same(index) && code.is_changed(index)) {
                return None;
            }
            return self.tables_of(self.table_at(file, start)?, steps);
        }
        if to != from + 3 || code.text(from + 1) != "." || code.text(from) == "self" {
            return None;
        }
        self.tables_of(self.class_table(code.text(from), code.text(from + 2))?, steps)
    }

    /// The table, maybe frozen, that starts at `start` and is the whole value.
    fn table_at(&self, file: usize, start: usize) -> Option<Place> {
        let open = match self.text(file, start) {
            "{" => start,
            "table" => start + 3,
            _ => return None,
        };
        let to = self.items(file, open)?.1 + 1;
        let is_whole = !matches!(self.text(file, to), "." | "[" | ":" | "::" | "(" | "or" | "and" | "..");
        is_whole.then_some(Place { file, from: start, to })
    }

    /// The table of `Class.NAME = { … }`, written once in the project and never changed.
    fn class_table(&self, class: &str, name: &str) -> Option<Place> {
        let mut found = None;
        for (file, code) in self.codes.iter().enumerate() {
            for index in 2..code.count() {
                let is_it = code.text(index) == name
                    && code.before(index) == "."
                    && code.text(index - 2) == class
                    && !code.is_field(index - 2);
                if !is_it {
                    continue;
                }
                if code.is_changed(index) {
                    return None;
                }
                if code.is_written(index - 2, index + 1) {
                    if found.is_some() || code.text(index + 1) != "=" {
                        return None;
                    }
                    found = Some(self.table_at(file, index + 2)?);
                }
            }
        }
        found
    }

    /// The tables of the project that `owner` may be: those that have `field` and all the other fields
    /// read from it. Nothing when the logic also writes `….field = …`.
    fn alike(&self, owner: Place, field: &'text str) -> Option<Vec<(usize, usize)>> {
        let is_set = |code: &&LuauCode<'_>| {
            (0..code.count()).any(|index| {
                code.text(index) == field
                    && code.before(index) == "."
                    && code.target_start(index + 1).is_some_and(|start| code.is_written(start, index + 1))
            })
        };
        if self.text(owner.file, owner.from) == "self" || !self.is_whole() || self.codes.iter().any(is_set) {
            return None;
        }
        let mut read = BTreeSet::from([field]);
        if owner.to == owner.from + 1 {
            read.extend(self.blocks.get(owner.file)?.fields_read(self.codes.get(owner.file)?, owner.from));
        }
        let all = self.tables.iter().enumerate();
        let tables = all.flat_map(|(file, tables)| tables.iter().map(move |(open, entries)| (file, *open, entries)));
        let having = tables.filter(|(_, _, entries)| entries.iter().any(|(key, _)| *key == Some(field)));
        let having: Vec<_> = having.collect();
        let whole: Vec<_> = having
            .iter()
            .filter(|(_, _, entries)| read.iter().all(|name| entries.iter().any(|(key, _)| *key == Some(*name))))
            .collect();
        let kept = if whole.is_empty() { having.iter().collect() } else { whole };
        Some(kept.into_iter().map(|&(file, open, _)| (file, open)).collect())
    }

    /// The names that the calls of the function `number` of `file` give to its parameter `position`.
    fn calls(&self, file: usize, number: usize, position: usize, steps: usize) -> Option<Origins> {
        let function = self.blocks.get(file)?.functions.get(number)?;
        let name = function.name.filter(|_| function.is_local || self.is_whole())?;
        let is_other = |other: &&Function<'_>| other.name == Some(name) && !other.is_local;
        let mut is_sure = true;
        let mut given = Vec::new();
        for (index, blocks) in self.blocks.iter().enumerate() {
            let same = blocks.functions.iter().filter(is_other).count();
            if index != file && (function.is_local || same > 0) {
                is_sure &= same == 0 || function.is_local;
                continue;
            }
            is_sure &= same <= 1;
            given.extend(self.given(index, function, position)?);
        }
        let found = self.all(given, steps)?;
        Some(Origins { is_sure: is_sure && found.is_sure, ..found })
    }

    /// What each call of `function` in `file` gives to its parameter `position`; nothing when one
    /// gives none, or when the function is used without being called.
    fn given(&self, file: usize, function: &Function<'_>, position: usize) -> Option<Vec<Place>> {
        let (code, blocks) = (self.codes.get(file)?, self.blocks.get(file)?);
        let name = function.name?;
        let mut found = Vec::new();
        for index in (0..code.count()).filter(|&index| code.text(index) == name) {
            let is_defined = blocks.functions.iter().any(|other| other.word == index);
            if is_defined || code.is_field(index) == function.is_local || self.is_key(file, index) {
                continue;
            }
            // `a:f(x)` gives `a` first, as `function A:f(x)` receives it.
            let shifted = position + usize::from(function.is_method);
            let rank = shifted.checked_sub(usize::from(code.before(index) == ":"))?;
            if code.text(index + 1) == "(" {
                found.push(*self.items(file, index + 1)?.0.get(rank)?);
            } else {
                content(code.text(index + 1)).filter(|_| rank == 0)?;
                found.push(Place { file, from: index + 1, to: index + 2 });
            }
        }
        Some(found)
    }

    /// Whether the word at `index` is the key of a table.
    fn is_key(&self, file: usize, index: usize) -> bool {
        self.text(file, index + 1) == "="
            && self.tables.get(file).is_some_and(|tables| {
                tables.values().flatten().any(|(key, place)| key.is_some() && place.from == index + 2)
            })
    }

    /// Whether the expression at `place` is the first parameter of one of `functions`, whose calls
    /// are judged by themselves.
    pub(super) fn is_given_to(&self, place: Place, functions: &BTreeSet<String>) -> bool {
        let (Some(code), Some(blocks)) = (self.codes.get(place.file), self.blocks.get(place.file)) else {
            return false;
        };
        if place.to != place.from + 1 {
            return false;
        }
        let Some(Origin::Parameter { function, position: 0 }) = blocks.origin(code, place.from) else { return false };
        let name = blocks.functions.get(function).and_then(|function| function.name);
        name.is_some_and(|name| functions.contains(name))
    }
}
