//! What reaches a place of the logic: a value written in the code, one that comes from outside, or
//! one that cannot be told.
//!
//! `luau_origins` gives the names that a value may be, or nothing; here, what is not written is told
//! apart: a parameter, a field or an answer comes from outside, a call or a name bound elsewhere is
//! unknown.

use crate::model::facts::luau_blocks::Origin;
use crate::model::facts::luau_code::{content, is_name};
use crate::model::facts::luau_project::{Given, Place, Project};
use std::collections::BTreeSet;

const COMPARISONS: [&str; 6] = ["==", "~=", "<", ">", "<=", ">="];
const CALCULATIONS: [&str; 7] = ["+", "-", "*", "/", "//", "%", "^"];

/// The functions of a text that give a part of it, or the same with other letters.
const CUTS: [&str; 6] = ["sub", "lower", "upper", "reverse", "rep", "format"];

/// The functions of a text that give a number.
const MEASURES: [&str; 3] = ["len", "byte", "find"];

/// The other functions of a text: they may make it safe.
const CHANGES: [&str; 2] = ["gsub", "match"];

/// What stands in a text for what the code does not write.
const UNWRITTEN: &str = "$VALUE";

/// What is known of a value. The text is the expression that decided it, as the file writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::model) enum Reach {
    /// Texts and numbers written in the code, whatever the choices made between them.
    Written,
    /// The result of a call, or what cannot be read.
    Unknown(String),
    /// A parameter, a field or the answer of a program.
    Outside(String),
}

impl Reach {
    fn rank(&self) -> usize {
        match self {
            Self::Written => 0,
            Self::Unknown(_) => 1,
            Self::Outside(_) => 2,
        }
    }

    /// The one of the two that is known the least.
    fn or_worse(self, other: Self) -> Self {
        if other.rank() > self.rank() { other } else { self }
    }

    /// The same, a value from outside being only one of several.
    fn doubted(self) -> Self {
        match self {
            Self::Outside(text) => Self::Unknown(text),
            Self::Written | Self::Unknown(_) => self,
        }
    }
}

/// What happens to a list after it is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) enum Later {
    Nothing,
    /// Values are added after the ones it has.
    Appended,
    /// The ones it has may be replaced or removed.
    Replaced,
}

/// A list that an expression may be.
#[derive(Debug, Clone)]
pub(in crate::model) struct List {
    pub items: Vec<Place>,
    pub later: Later,
}

/// The names already followed: the file, the start of what binds them, and the name.
type Seen = BTreeSet<(usize, usize, String)>;

impl Project<'_, '_> {
    /// What reaches the expression at `place`.
    pub(in crate::model) fn reach(&self, place: Place) -> Reach {
        self.reach_of(place, &mut Seen::new())
    }

    /// The position after the expression that starts at `from`, whatever its form.
    pub(in crate::model) fn value_end(&self, file: usize, from: usize) -> usize {
        let Some(code) = self.code(file) else { return from };
        let mut index = from;
        let mut choices = 0_usize;
        let mut is_awaited = true;
        while index < code.count() {
            let text = code.text(index);
            match text {
                "if" if is_awaited => choices += 1,
                "then" | "elseif" if choices > 0 => is_awaited = true,
                "else" if choices > 0 => {
                    choices -= 1;
                    is_awaited = true;
                }
                "and" | "or" | "not" | ".." | "#" | "." | ":" | "::" => is_awaited = true,
                _ if COMPARISONS.contains(&text) || CALCULATIONS.contains(&text) => is_awaited = true,
                "(" | "[" | "{" => is_awaited = false,
                "function" if is_awaited => {
                    let function = self.blocks(file).and_then(|blocks| blocks.function_at(index));
                    return function.map_or(index + 1, |function| function.end + 1);
                }
                _ if text.starts_with(['"', '\'', '`', '[']) => is_awaited = false,
                "..." => is_awaited = false,
                _ if is_awaited && text.starts_with(|first: char| first.is_ascii_alphanumeric() || first == '_') => {
                    is_awaited = false;
                }
                _ => return index,
            }
            index = code.skip(index);
        }
        index
    }

    /// The positions between `place.from` and `place.to` where one of `marks` is, outside any bracket.
    fn marks(&self, place: Place, marks: &[&str]) -> Vec<usize> {
        let Some(code) = self.code(place.file) else { return Vec::new() };
        let mut found = Vec::new();
        let mut index = place.from;
        while index < place.to {
            if marks.contains(&code.text(index)) {
                found.push(index);
            }
            index = code.skip(index);
        }
        found
    }

    /// The expressions that the one at `place` chooses between: itself when it chooses nothing.
    fn alternatives(&self, place: Place) -> Vec<Place> {
        let Some(code) = self.code(place.file) else { return Vec::new() };
        if code.text(place.from) == "if" {
            let marks = self.marks(place, &["then", "else", "elseif"]);
            let ends = marks.iter().skip(1).copied().chain([place.to]);
            let branches = marks.iter().zip(ends).filter(|&(&mark, _)| code.text(mark) != "elseif");
            let branches = branches.map(|(&mark, to)| Place { from: mark + 1, to, ..place });
            // The branches of a choice inside a branch are already among them.
            return branches.filter(|branch| code.text(branch.from) != "if").collect();
        }
        let marks = self.marks(place, &["or"]);
        let starts = [place.from].into_iter().chain(marks.iter().map(|mark| mark + 1));
        let ends = marks.iter().copied().chain([place.to]);
        let sides = starts.zip(ends).map(|(from, to)| Place { from, to, ..place });
        // `a and b` gives `b`, or something that is no text.
        let last = |side: Place| self.marks(side, &["and"]).last().map_or(side, |and| Place { from: and + 1, ..side });
        sides.map(last).collect()
    }

    fn worst(&self, places: impl Iterator<Item = Place>, seen: &mut Seen) -> Reach {
        places.fold(Reach::Written, |found, place| found.or_worse(self.reach_of(place, seen)))
    }

    fn reach_of(&self, place: Place, seen: &mut Seen) -> Reach {
        let Some(code) = self.code(place.file).filter(|_| place.from < place.to) else {
            return Reach::Unknown(String::new());
        };
        let choices = self.alternatives(place);
        if choices.as_slice() != [place] {
            return self.worst(choices.into_iter(), seen);
        }
        let first = code.text(place.from);
        if first == "not" || !self.marks(place, &COMPARISONS).is_empty() {
            return Reach::Written;
        }
        let parts = code.joined_parts(place.from, place.to);
        if parts.len() > 1 {
            return self.worst(parts.into_iter().map(|(from, to)| Place { from, to, ..place }), seen);
        }
        if let Some(&cast) = self.marks(place, &["::"]).first() {
            return self.reach_of(Place { to: cast, ..place }, seen);
        }
        if first == "#" || !self.marks(place, &CALCULATIONS).is_empty() {
            return Reach::Written;
        }
        if place.to == place.from + 1 {
            return self.reach_of_word(place, seen);
        }
        if code.skip(place.from) == place.to && first == "(" {
            return self.reach_of(Place { from: place.from + 1, to: place.to - 1, ..place }, seen);
        }
        match code.text(place.to - 1) {
            ")" => self.reach_of_call(place, seen),
            _ if first == "{" => Reach::Unknown(code.expression(place.from, place.to)),
            _ => self.reach_of_field(place, seen),
        }
    }

    fn reach_of_word(&self, place: Place, seen: &mut Seen) -> Reach {
        let Some(code) = self.code(place.file) else { return Reach::Unknown(String::new()) };
        let text = code.text(place.from);
        if let Some(inside) = text.strip_prefix('`').and_then(|text| text.strip_suffix('`')) {
            let holes = holes(inside).into_iter();
            return holes.fold(Reach::Written, |found, hole| found.or_worse(self.reach_of_hole(place, hole, seen)));
        }
        match text {
            "true" | "false" | "nil" => Reach::Written,
            "..." => Reach::Outside(text.to_owned()),
            _ if is_name(text) => self.reach_of_name(place, text, seen),
            _ => Reach::Written,
        }
    }

    /// What reaches `{hole}` in the text at `place`.
    fn reach_of_hole(&self, place: Place, hole: &str, seen: &mut Seen) -> Reach {
        let is_plain =
            |name: &str| is_name(name) && name.chars().all(|letter| letter.is_alphanumeric() || letter == '_');
        let names = hole.split('.').collect::<Vec<_>>();
        match names.as_slice() {
            [first, ..] if first.starts_with(|first: char| first.is_ascii_digit() || first == '#') => Reach::Written,
            _ if !names.iter().all(|name| is_plain(name)) => Reach::Unknown(hole.to_owned()),
            [name] => self.reach_of_name(place, name, seen),
            [class, name] if self.constant(class, name).is_some() => {
                self.constant(class, name).map_or(Reach::Written, |value| self.reach_of(value, seen))
            }
            ["self", name] => self.reach_of_own_field(place.file, name, hole, seen),
            [name, ..] if self.is_parameter(place, name) => Reach::Outside(hole.to_owned()),
            _ => Reach::Unknown(hole.to_owned()),
        }
    }

    /// What reaches the field `name` of the object itself, which the file `file` reads as `cited`.
    fn reach_of_own_field(&self, file: usize, name: &str, cited: &str, seen: &mut Seen) -> Reach {
        let values = self.field_values(file, name).filter(|values| !values.is_empty());
        let is_written = values.is_some_and(|values| self.worst(values.into_iter(), seen) == Reach::Written);
        if is_written { Reach::Written } else { Reach::Outside(cited.to_owned()) }
    }

    /// Whether `name`, read at `place`, is a parameter.
    fn is_parameter(&self, place: Place, name: &str) -> bool {
        let known = self.code(place.file).zip(self.blocks(place.file));
        let origin = known.and_then(|(code, blocks)| blocks.origin_of(code, name, place.from));
        matches!(origin, Some(Origin::Parameter { .. }))
    }

    /// What reaches `name`, read in the word at `place`.
    fn reach_of_name(&self, place: Place, name: &str, seen: &mut Seen) -> Reach {
        let unknown = || Reach::Unknown(name.to_owned());
        let Some((code, blocks)) = self.code(place.file).zip(self.blocks(place.file)) else { return unknown() };
        let Some(bound) = blocks.bound(code, name, place.from) else { return unknown() };
        if !seen.insert((place.file, bound.from, name.to_owned())) {
            // What it gives already counts.
            return Reach::Written;
        }
        let value = |from: usize| Place { file: place.file, from, to: self.value_end(place.file, from) };
        let first = match bound.origin {
            Origin::Value(start) => self.reach_of(value(start), seen),
            Origin::Count(..) => Reach::Written,
            Origin::Element(from, to) | Origin::Key(from, to) => {
                self.reach_of_list(Place { from, to, ..place }, seen).unwrap_or_else(unknown)
            }
            Origin::Parameter { function, position } => {
                if self.is_all_written(place.file, function, position, seen) {
                    Reach::Written
                } else {
                    Reach::Outside(name.to_owned())
                }
            }
            Origin::Other if bound.is_empty => Reach::Written,
            Origin::Other => unknown(),
        };
        if bound.writes.is_empty() {
            return first;
        }
        let writes = bound.writes.iter().map(|&index| match code.text(index + 1) {
            "=" if code.before(index) != "," => self.reach_of(value(index + 2), seen),
            "..=" => self.reach_of(value(index + 2), seen),
            "=" | "," => unknown(),
            _ => Reach::Written,
        });
        writes.fold(first, Reach::or_worse).doubted()
    }

    /// Whether the parameter at `position` of the function `number` is a number, or only receives values
    /// written in the code.
    fn is_all_written(&self, file: usize, number: usize, position: usize, seen: &mut Seen) -> bool {
        if matches!(self.parameter_type(file, number, position), Some("number" | "boolean")) {
            return true;
        }
        let Some((calls, _)) = self.calls(file, number) else { return false };
        !calls.is_empty()
            && calls.iter().all(|call| match call.given(position) {
                Given::Value(place) => self.reach_of(place, seen) == Reach::Written,
                Given::Nothing => true,
                Given::Unknown => false,
            })
    }

    /// The first word of the type written after the parameter at `position` of the function `number`.
    fn parameter_type(&self, file: usize, number: usize, position: usize) -> Option<&str> {
        let (code, blocks) = self.code(file).zip(self.blocks(file))?;
        let function = blocks.functions.get(number)?;
        let name = function.parameters.get(position.checked_sub(usize::from(function.is_method))?)?;
        let open = code.opening_of(function.closing).unwrap_or(function.closing);
        let written = (open..function.closing).find(|&at| code.text(at) == *name && code.text(at + 1) == ":")?;
        Some(code.text(written + 2))
    }

    /// Whether the expression at `place` is a text for sure: any other object may have a method named
    /// as those of a text.
    fn is_text(&self, place: Place, seen: &mut Seen) -> bool {
        let known = self.code(place.file).zip(self.blocks(place.file)).filter(|_| place.to == place.from + 1);
        match known.and_then(|(code, blocks)| blocks.origin(code, place.from)) {
            Some(Origin::Parameter { function, position }) => {
                self.parameter_type(place.file, function, position) == Some("string")
            }
            _ => self.reach_of(place, seen) == Reach::Written,
        }
    }

    /// What reaches the values of the list at `place`, `pairs(…)` and `ipairs(…)` left out.
    fn reach_of_list(&self, place: Place, seen: &mut Seen) -> Option<Reach> {
        let code = self.code(place.file)?;
        if matches!(code.text(place.from), "pairs" | "ipairs") && code.text(place.from + 1) == "(" {
            let (items, _) = self.items(place.file, place.from + 1)?;
            return self.reach_of_list(*items.first()?, seen);
        }
        if let Some(tables) = self.known_tables(place) {
            let entries = tables.iter().flat_map(|&table| self.entries(table)).map(|entry| entry.place);
            return Some(self.worst(entries, seen));
        }
        Some(self.reach_of(place, seen))
    }

    fn reach_of_call(&self, place: Place, seen: &mut Seen) -> Reach {
        let Some(code) = self.code(place.file) else { return Reach::Unknown(String::new()) };
        let unknown = || Reach::Unknown(code.expression(place.from, place.to));
        let Some(open) = code.opening_of(place.to - 1).filter(|&open| open > place.from) else { return unknown() };
        let Some((mut given, _)) = self.items(place.file, open) else { return unknown() };
        let name = code.text(open - 1);
        let owner = place.before(open - 1);
        let is_method = code.text(owner.to) == ":";
        let library = if owner.to == place.from + 1 && !is_method { code.text(place.from) } else { "" };
        match (library, name) {
            ("math", _) => return Reach::Written,
            ("sys", "ask") => return Reach::Outside(code.expression(place.from, place.to)),
            ("table", "concat") => {
                let list = given.first().and_then(|list| self.known_tables(*list));
                return list.map_or_else(unknown, |tables| {
                    let entries = tables.iter().flat_map(|&table| self.entries(table)).map(|entry| entry.place);
                    self.worst(entries, seen)
                });
            }
            ("string", _) => {}
            _ if open == place.from + 1 && name == "tonumber" => return Reach::Written,
            _ if open == place.from + 1 && name == "tostring" => {
                return given.first().map_or_else(unknown, |one| self.reach_of(*one, seen));
            }
            _ if is_method => {
                if MEASURES.contains(&name) && !self.is_text(owner, seen) {
                    return unknown();
                }
                given.insert(0, owner);
            }
            _ => return unknown(),
        }
        if MEASURES.contains(&name) {
            return Reach::Written;
        }
        if CUTS.contains(&name) {
            return self.worst(given.into_iter(), seen);
        }
        if CHANGES.contains(&name) && self.worst(given.into_iter(), seen) == Reach::Written {
            return Reach::Written;
        }
        unknown()
    }

    fn reach_of_field(&self, place: Place, seen: &mut Seen) -> Reach {
        let Some(code) = self.code(place.file) else { return Reach::Unknown(String::new()) };
        let cited = code.expression(place.from, place.to);
        let last = place.to - 1;
        if code.path_start(last) != Some(place.from) && code.text(last) != "]" {
            return Reach::Unknown(cited);
        }
        let owner = place.before(last);
        if code.text(last) != "]" {
            if let Some(value) = self.class_value(owner, code.text(last)) {
                return self.reach_of(value, seen);
            }
            if owner.to == place.from + 1 && code.text(place.from) == "self" {
                return self.reach_of_own_field(place.file, code.text(last), &cited, seen);
            }
        }
        match self.is_followed(place) {
            // The tables found by their fields alone are only a guess.
            Some(is_sure) if is_sure || self.known_tables(owner).is_some() => Reach::Written,
            Some(_) => Reach::Unknown(cited),
            None => Reach::Outside(cited),
        }
    }

    /// The lists that the expression at `place` may be; nothing when one of them is not written in the
    /// code. What a list becomes in another function that receives it is not followed.
    pub(in crate::model) fn lists(&self, place: Place) -> Option<Vec<List>> {
        self.lists_of(place, &mut Seen::new())
    }

    fn lists_of(&self, place: Place, seen: &mut Seen) -> Option<Vec<List>> {
        let code = self.code(place.file)?;
        let choices = self.alternatives(place);
        if choices.as_slice() != [place] {
            return self.all_lists(choices.into_iter(), seen);
        }
        match code.text(place.from) {
            "{" if code.skip(place.from) == place.to => {
                let (items, _) = self.items(place.file, place.from)?;
                return Some(vec![List { items, later: Later::Nothing }]);
            }
            "(" if code.skip(place.from) == place.to => {
                return self.lists_of(Place { from: place.from + 1, to: place.to - 1, ..place }, seen);
            }
            _ if place.to > place.from + 1 => return None,
            _ => {}
        }
        let name = code.text(place.from);
        let bound = self.blocks(place.file)?.bound(code, name, place.from)?;
        if !seen.insert((place.file, bound.from, name.to_owned())) {
            return Some(Vec::new());
        }
        let first = match bound.origin {
            Origin::Value(start) => Some(start),
            Origin::Other if bound.is_empty => None,
            _ => return None,
        };
        let is_plain = |&index: &usize| code.text(index + 1) == "=" && code.before(index) != ",";
        if !bound.writes.iter().all(is_plain) {
            return None;
        }
        let starts = first.into_iter().chain(bound.writes.iter().map(|index| index + 2));
        let values = starts.map(|from| Place { file: place.file, from, to: self.value_end(place.file, from) });
        // An empty list is filled somewhere else.
        let mut lists = self.all_lists(values, seen).filter(|lists| lists.iter().all(|list| !list.items.is_empty()))?;
        let later = self.later(place.file, bound.from, name);
        for list in &mut lists {
            list.later = list.later.max(later);
        }
        Some(lists)
    }

    /// What the file `file` does with the list `name`, bound at `from`, after it is written.
    fn later(&self, file: usize, from: usize, name: &str) -> Later {
        let Some((code, blocks)) = self.code(file).zip(self.blocks(file)) else { return Later::Nothing };
        let changes = (0..code.count()).filter(|&index| {
            code.text(index) == name
                && !code.is_field(index)
                && code.is_changed(index)
                && blocks.bound(code, name, index).is_some_and(|bound| bound.from == from)
        });
        let is_added = |index: usize| {
            // `table.insert(name, value)`, `name[#name + 1] = value`
            let is_inserted = index.checked_sub(2).is_some_and(|function| {
                code.text(function) == "insert"
                    && self.items(file, function + 1).is_some_and(|(items, _)| items.len() == 2)
            });
            let after = ["[", "#", name, "+", "1", "]", "="];
            is_inserted || after.iter().zip(index + 1..).all(|(&awaited, at)| code.text(at) == awaited)
        };
        let done = changes.map(|index| if is_added(index) { Later::Appended } else { Later::Replaced });
        done.max().unwrap_or(Later::Nothing)
    }

    fn all_lists(&self, places: impl Iterator<Item = Place>, seen: &mut Seen) -> Option<Vec<List>> {
        let lists = places.map(|place| self.lists_of(place, seen)).collect::<Option<Vec<_>>>()?;
        Some(lists.into_iter().flatten().collect())
    }

    /// The text that the expression at `place` makes, `$VALUE` standing for what the code does not write,
    /// with the place of its first word.
    pub(in crate::model) fn script_text(&self, place: Place) -> Option<(Place, String)> {
        self.script_text_of(place, &mut Seen::new())
    }

    fn script_text_of(&self, place: Place, seen: &mut Seen) -> Option<(Place, String)> {
        let code = self.code(place.file)?;
        let parts = code.joined_parts(place.from, place.to);
        if parts.len() > 1 {
            let mut start = None;
            let mut whole = String::new();
            for (from, to) in parts {
                match self.script_text_of(Place { from, to, ..place }, seen) {
                    Some((at, text)) => {
                        start = start.or(Some(at));
                        whole.push_str(&text);
                    }
                    None => whole.push_str(UNWRITTEN),
                }
            }
            return Some((start?, whole));
        }
        let text = code.text(place.from);
        if place.to != place.from + 1 {
            return None;
        }
        if let Some(inside) = text.strip_prefix('`').and_then(|text| text.strip_suffix('`')) {
            let whole = holes(inside)
                .into_iter()
                .fold(inside.to_owned(), |whole, hole| whole.replacen(&format!("{{{hole}}}"), UNWRITTEN, 1));
            return Some((place, unescaped(&whole)));
        }
        if let Some(written) = content(text) {
            let is_long = text.starts_with('[');
            return Some((place, if is_long { written.to_owned() } else { unescaped(written) }));
        }
        let bound = self.blocks(place.file)?.bound(code, text, place.from).filter(|bound| bound.writes.is_empty())?;
        let Origin::Value(from) = bound.origin else { return None };
        if !seen.insert((place.file, bound.from, text.to_owned())) {
            return None;
        }
        self.script_text_of(Place { file: place.file, from, to: self.value_end(place.file, from) }, seen)
    }
}

/// The text that `written` between quotes gives. The escapes by number stay as written.
fn unescaped(written: &str) -> String {
    let mut whole = String::with_capacity(written.len());
    let mut letters = written.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            whole.push(letter);
            continue;
        }
        match letters.next() {
            Some('n') => whole.push('\n'),
            Some('t') => whole.push('\t'),
            Some('r') => whole.push('\r'),
            Some('z') => while letters.next_if(|next| next.is_whitespace()).is_some() {},
            Some(next @ ('x' | 'u' | '0'..='9')) => whole.extend(['\\', next]),
            next => whole.extend(next),
        }
    }
    whole
}

/// What is between the braces of the text `inside` two backquotes.
fn holes(inside: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = None;
    let mut is_escaped = false;
    for (at, letter) in inside.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '{' if start.is_none() => start = Some(at + 1),
            '}' => found.extend(start.take().and_then(|start| inside.get(start..at)).map(str::trim)),
            _ => {}
        }
    }
    found
}
