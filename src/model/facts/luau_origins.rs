//! Where the names that the logic writes come from, when the write does not say them: the tables of
//! the project, the loops, the fields of `self`, and the calls of a function that writes its parameter.
//!
//! What cannot be read whole gives nothing: one value unknown among several leaves the write a doubt.

use crate::model::facts::luau_blocks::Origin;
use crate::model::facts::luau_code::{LuauCode, content, is_name};
use crate::model::facts::luau_project::{Call, Entry, Given, Key, Place, Project, Table};
use std::cell::Cell;
use std::collections::BTreeSet;

/// How many steps lead at most from a write to the text of its name.
const STEPS: usize = 24;

/// The most names that one write is followed to.
const MOST: usize = 256;

/// The most steps of one search, all its branches together.
const WORK: usize = 20_000;

/// The names that a write may give, and where the logic holds them.
#[derive(Debug, Clone)]
pub(in crate::model) struct Origins {
    /// The number of the file among the logic, the line and the name.
    pub names: Vec<(usize, usize, String)>,
    /// Whether the write gives these names for certain: neither joined, nor found by the name of a
    /// field or of a function that several objects have.
    pub is_sure: bool,
}

/// A value and where it is written; no text for `nil`.
#[derive(Debug, Clone)]
struct Held {
    file: usize,
    line: usize,
    text: Option<String>,
}

/// The values that an expression may have.
#[derive(Debug, Clone)]
struct Values {
    all: Vec<Held>,
    is_sure: bool,
    /// Whether they depend on a call, a local or a field: two of them may go together.
    is_tied: bool,
}

impl Values {
    fn one(file: usize, line: usize, text: Option<String>) -> Self {
        Self { all: vec![Held { file, line, text }], is_sure: true, is_tied: false }
    }

    /// All of `groups`, or nothing when there is none or one is unknown.
    fn gather(groups: impl Iterator<Item = Option<Self>>) -> Option<Self> {
        let mut found = Self { all: Vec::new(), is_sure: true, is_tied: false };
        for group in groups {
            let group = group?;
            found.all.extend(group.all);
            found.is_sure &= group.is_sure;
            found.is_tied |= group.is_tied;
            if found.all.len() > MOST {
                return None;
            }
        }
        (!found.all.is_empty()).then_some(found)
    }

    fn tied(self, is_sure: bool) -> Self {
        Self { is_sure: self.is_sure && is_sure, is_tied: true, ..self }
    }

    /// Each text changed by `change`, or nothing when it cannot be.
    fn changed(mut self, change: impl Fn(&str) -> Option<String>) -> Option<Self> {
        for held in &mut self.all {
            held.text = Some(change(held.text.as_deref()?)?);
        }
        Some(Self { is_sure: false, ..self })
    }
}

/// What a loop gives in one turn.
#[derive(Debug, Clone)]
enum Turn<'text> {
    Entry(Entry<'text>, usize),
    Number(i64),
}

/// What is chosen while a write is followed: one call of a function, or one turn of a loop.
#[derive(Debug, Clone)]
enum Choice<'text> {
    Call { file: usize, function: usize, call: Call },
    Turn { file: usize, from: usize, turn: Turn<'text> },
}

/// What a choice is made of: a function, or a loop by the words it goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Function(usize),
    List(usize, usize),
    Bounds(usize, usize),
}

/// A piece of a joined name.
#[derive(Debug)]
enum Part<'text> {
    Text(&'text str),
    Words(Place),
    /// `{name}` in the text at this position.
    Hole(&'text str, usize),
}

/// One step of a search: what is chosen, and how many steps are left.
#[derive(Debug, Clone, Copy)]
struct Trail<'a, 'text> {
    choices: &'a [Choice<'text>],
    steps: usize,
    /// How many steps are left to all the branches together.
    work: &'a Cell<usize>,
}

impl<'a> Trail<'a, '_> {
    const fn new(work: &'a Cell<usize>) -> Self {
        Self { choices: &[], steps: STEPS, work }
    }

    fn next(self) -> Option<Self> {
        self.work.set(self.work.get().checked_sub(1)?);
        Some(Self { steps: self.steps.checked_sub(1)?, ..self })
    }

    /// The same number of steps, outside what is chosen.
    fn outside(self) -> Self {
        Self { choices: &[], ..self }
    }
}

impl<'text> Project<'_, 'text> {
    /// Whether every value of the expression at `place` is written in the code, and whether they are its
    /// own for certain; nothing when one is not.
    pub(in crate::model) fn is_followed(&self, place: Place) -> Option<bool> {
        Some(self.follow(place, Trail::new(&Cell::new(WORK)))?.is_sure)
    }

    /// The tables that the expression at `place` may be, never changed after they are written.
    pub(in crate::model) fn known_tables(&self, place: Place) -> Option<Vec<Table>> {
        Some(self.tables_of(place, Trail::new(&Cell::new(WORK)))?.0)
    }

    /// The names that the expression at `place` may give, or nothing when one of them is unknown.
    pub(in crate::model) fn names(&self, place: Place) -> Option<Origins> {
        let found = self.follow(place, Trail::new(&Cell::new(WORK)))?;
        let names = found.all.into_iter().map(|held| {
            // A number is not the name of anything: the write is then about something else.
            let text = held.text.filter(|text| is_name(text))?;
            Some((held.file, held.line, text))
        });
        Some(Origins { names: names.collect::<Option<_>>()?, is_sure: found.is_sure })
    }

    /// The same for any text, `audio.volume` or `./tool`; what may also be `nil` is not sure.
    pub(in crate::model) fn texts(&self, place: Place) -> Option<Origins> {
        let found = self.follow(place, Trail::new(&Cell::new(WORK)))?;
        let is_sure = found.is_sure && found.all.iter().all(|held| held.text.is_some());
        let texts = found.all.into_iter().filter_map(|held| Some((held.file, held.line, held.text?)));
        Some(Origins { names: texts.collect(), is_sure })
    }

    fn follow(&self, place: Place, trail: Trail<'_, 'text>) -> Option<Values> {
        let trail = trail.next()?;
        let Place { file, from, to } = place;
        let code = self.code(file)?;
        if let Some(name) = code.name_in(from, to) {
            return Some(Values::one(file, code.line(from), Some(name.to_owned())));
        }
        if let Some(source) = self.shared_source(place, trail.choices)? {
            let (choices, is_sure) = self.choices(file, source, trail)?;
            let each = choices.into_iter().map(|choice| {
                let choices = [trail.choices, &[choice]].concat();
                self.follow(place, Trail { choices: &choices, ..trail })
            });
            return Values::gather(each).map(|values| values.tied(is_sure));
        }
        if let Some((left, right)) = split_at(code, place, &["or"]) {
            let mut found = self.follow(left, trail)?;
            let count = found.all.len();
            found.all.retain(|held| held.text.is_some());
            if found.all.len() < count {
                let other = self.follow(right, trail)?;
                found = Values::gather([Some(found), Some(other)].into_iter())?;
            }
            return Some(found);
        }
        if let Some(parts) = parts_of(code, place)? {
            return self.joined(place, &parts, trail);
        }
        if to == from + 1 {
            return self.follow_word(place, code.text(from), trail);
        }
        if code.text(from) == "(" {
            let (items, close) = self.items(file, from)?;
            return match items.as_slice() {
                &[one] if close + 1 == to => self.follow(one, trail),
                _ => None,
            };
        }
        if to > from + 2
            && let (sign @ ("+" | "-"), Ok(count)) = (code.text(to - 2), code.text(to - 1).parse::<i64>())
        {
            let count = if sign == "+" { count } else { -count };
            let values = self.follow(Place { to: to - 2, ..place }, trail)?;
            return values.changed(|text| Some(text.parse::<i64>().ok()?.checked_add(count)?.to_string()));
        }
        if code.text(from) == "string" && code.text(from + 1) == "." && code.text(from + 3) == "(" {
            return self.follow_string(place, trail);
        }
        self.follow_target(place, trail)
    }

    /// The value of `name`, a word of the expression at `place`.
    fn follow_word(&self, place: Place, name: &str, trail: Trail<'_, 'text>) -> Option<Values> {
        let Place { file, from, .. } = place;
        let code = self.code(file)?;
        let line = code.line(from);
        if name == "nil" {
            return Some(Values::one(file, line, None));
        }
        if name.parse::<i64>().is_ok() {
            return Some(Values::one(file, line, Some(name.to_owned())));
        }
        let origin = self.blocks(file)?.origin_of(code, name, from)?;
        if let Origin::Value(start) = origin {
            return self.follow(self.expression(file, start)?, trail).map(|values| values.tied(true));
        }
        let source = source_of(origin)?;
        let chosen = trail.choices.iter().find(|choice| choice.is_of(file, source));
        let (choices, is_sure) = match chosen {
            Some(choice) => (vec![choice.clone()], true),
            None => self.choices(file, source, trail)?,
        };
        let each = choices.iter().map(|choice| match (choice, origin) {
            (Choice::Call { call, .. }, Origin::Parameter { position, .. }) => match call.given(position) {
                Given::Value(place) => self.follow(place, trail.outside()),
                Given::Nothing => Some(Values::one(file, line, None)),
                Given::Unknown => None,
            },
            (Choice::Turn { turn: Turn::Number(number), .. }, _) => {
                Some(Values::one(file, line, Some(number.to_string())))
            }
            (Choice::Turn { turn: Turn::Entry(entry, _), .. }, Origin::Element(..)) => self.follow(entry.place, trail),
            (Choice::Turn { turn: Turn::Entry(entry, rank), .. }, Origin::Key(..)) => match entry.key {
                Key::Name(key) => {
                    let line = self.code(entry.place.file)?.line(entry.place.from);
                    Some(Values::one(entry.place.file, line, Some(key.to_owned())))
                }
                Key::Rank => Some(Values::one(file, line, Some(rank.to_string()))),
                Key::Other => None,
            },
            _ => None,
        });
        let values = Values::gather(each)?;
        Some(if matches!(source, Source::Function(_)) { values.tied(is_sure) } else { values.surely(is_sure) })
    }

    /// The value of `string.upper(…)`, `string.lower(…)` or `string.sub(…, 1, 2)`.
    fn follow_string(&self, place: Place, trail: Trail<'_, 'text>) -> Option<Values> {
        let code = self.code(place.file)?;
        let (items, close) = self.items(place.file, place.from + 3)?;
        let (&text, bounds) = items.split_first().filter(|_| close + 1 == place.to)?;
        let bound = |place: &Place| {
            let is_alone = place.to == place.from + 1;
            code.text(place.from).parse::<usize>().ok().filter(|&number| is_alone && number > 0)
        };
        let bounds = bounds.iter().map(bound).collect::<Option<Vec<_>>>()?;
        let values = self.follow(text, trail)?;
        values.changed(|text| match (code.text(place.from + 2), bounds.as_slice()) {
            _ if !text.is_ascii() => None,
            ("upper", []) => Some(text.to_ascii_uppercase()),
            ("lower", []) => Some(text.to_ascii_lowercase()),
            ("sub", [first]) => Some(text.get(first - 1..).unwrap_or_default().to_owned()),
            ("sub", [first, last]) => Some(text.get(first - 1..(*last).min(text.len())).unwrap_or_default().to_owned()),
            _ => None,
        })
    }

    /// The value of `list[…]`, `Class.NAME`, `self.field` or `object.field`.
    fn follow_target(&self, place: Place, trail: Trail<'_, 'text>) -> Option<Values> {
        let Place { file, from, to } = place;
        let code = self.code(file)?;
        let last = to.checked_sub(1)?;
        if code.text(last) == "]" {
            let open = code.opening_of(last).filter(|&open| open > from)?;
            let table_read = Place { to: open, ..place };
            let (tables, is_sure) = self.tables_of(table_read, trail)?;
            let entries = self.indexed(&tables, table_read, last)?;
            return Values::gather(entries.iter().map(|entry| self.follow(entry.place, trail)))
                .map(|values| values.surely(is_sure));
        }
        if last == from || code.path_start(last) != Some(from) {
            return None;
        }
        let owner = Place { to: last - 1, ..place };
        let field = code.text(last);
        if let Some(value) = self.class_value(owner, field) {
            return self.follow(value, trail);
        }
        if owner.to == from + 1 && code.text(from) == "self" {
            let values = self.field_values(file, field)?;
            return Values::gather(values.into_iter().map(|place| self.follow(place, trail.outside())))
                .map(|values| values.tied(false));
        }
        let (tables, is_sure) = match self.tables_of(owner, trail) {
            Some(found) => found,
            None => (self.alike(owner, field)?, false),
        };
        self.fields(owner, &tables, field, |place| self.follow(place, trail))
            .and_then(|found| Values::gather(found.into_iter()))
            .map(|values| values.surely(is_sure))
    }

    /// The value of `Class.NAME`, unless `owner` is something that changes.
    pub(in crate::model) fn class_value(&self, owner: Place, name: &str) -> Option<Place> {
        let code = self.code(owner.file)?;
        let origin = self.blocks(owner.file)?.origin(code, owner.from);
        let is_class = owner.to == owner.from + 1 && matches!(origin, None | Some(Origin::Value(_)));
        self.constant(code.text(owner.from), name).filter(|_| is_class)
    }

    /// What `read` makes of each value of `field` in `tables`; nothing when the file that reads it from
    /// `owner`, or one that holds a table, also writes that field.
    fn fields<T>(
        &self,
        owner: Place,
        tables: &[Table],
        field: &str,
        read: impl Fn(Place) -> Option<T>,
    ) -> Option<Vec<Option<T>>> {
        let files = tables.iter().map(|&(file, _)| file).chain([owner.file]).collect::<BTreeSet<_>>();
        if self.is_field_written(files.into_iter(), field) {
            return None;
        }
        let entries = tables.iter().flat_map(|&table| self.entries(table));
        Some(entries.filter(|entry| entry.key == Key::Name(field)).map(|entry| read(entry.place)).collect())
    }

    /// The tables that the expression at `place` may be, and whether it is for certain.
    fn tables_of(&self, place: Place, trail: Trail<'_, 'text>) -> Option<(Vec<Table>, bool)> {
        let trail = trail.next()?;
        let Place { file, from, to } = place;
        let code = self.code(file)?;
        let inside = match (code.text(from), code.text(from + 1), code.text(from + 2), code.text(from + 3)) {
            ("{", ..) => return (self.items(file, from)?.1 + 1 == to).then(|| (vec![(file, from)], true)),
            ("pairs" | "ipairs", "(", ..) => Some(from + 1),
            ("table", ".", "freeze", "(") => Some(from + 3),
            _ => None,
        };
        if let Some(open) = inside {
            let (items, close) = self.items(file, open)?;
            return match items.as_slice() {
                &[one] if close + 1 == to => self.tables_of(one, trail),
                _ => None,
            };
        }
        let last = to.checked_sub(1)?;
        if last == from {
            return self.tables_of_word(place, trail);
        }
        if code.text(last) == "]" {
            let whole = Place { to: code.opening_of(last).filter(|&open| open > from)?, ..place };
            let (lists, is_sure) = self.tables_of(whole, trail)?;
            let entries = self.indexed(&lists, whole, last)?;
            return self.all_tables(entries.iter().map(|entry| entry.place), is_sure, trail);
        }
        if code.path_start(last) != Some(from) {
            return None;
        }
        let owner = Place { to: last - 1, ..place };
        let field = code.text(last);
        if let Some(value) = self.class_value(owner, field) {
            return self.tables_of(value, trail);
        }
        if owner.to == from + 1 && code.text(from) == "self" {
            return self.all_tables(self.field_values(file, field)?.into_iter(), false, trail.outside());
        }
        let (tables, is_sure) = self.tables_of(owner, trail)?;
        let places = self.fields(owner, &tables, field, Some)?;
        self.all_tables(places.into_iter().flatten(), is_sure, trail)
    }

    /// The entries of `tables` that `list[…]` may read, the `]` being at `close`: all of them unless
    /// the index is written, as a number or a text. Nothing when one table has no sure entry there,
    /// when a cell of a table that `list` names is changed, or when that table is sorted and the index
    /// is a rank.
    fn indexed(&self, tables: &[Table], list: Place, close: usize) -> Option<Vec<Entry<'text>>> {
        let code = self.code(list.file)?;
        let all = || Some(tables.iter().flat_map(|&table| self.entries(table)).copied().collect());
        let opening = list.to;
        if close != opening + 2 {
            return all();
        }
        let index = code.text(opening + 1);
        let (rank, key) = (index.parse::<usize>().ok(), content(index));
        if rank.is_none() && key.is_none() {
            return all();
        }
        let mut names = (list.from..list.to).filter(|&word| is_name(code.text(word)));
        let is_doubtful = |name| {
            code.is_any_changed(name, LuauCode::is_changed)
                || rank.is_some() && code.is_any_changed(name, LuauCode::is_sorted)
        };
        if names.any(is_doubtful) {
            return None;
        }
        let entry = |&table: &Table| {
            let entries = self.entries(table);
            // `[1] = …` or `[name] = …` may be what is read.
            if entries.iter().any(|entry| entry.key == Key::Other) {
                return None;
            }
            match rank {
                Some(rank) => entries.iter().filter(|entry| entry.key == Key::Rank).nth(rank.checked_sub(1)?),
                None => entries.iter().rfind(|entry| key.map(Key::Name) == Some(entry.key)),
            }
            .copied()
        };
        tables.iter().map(entry).collect()
    }

    /// The tables that the name at `place` may be.
    fn tables_of_word(&self, place: Place, trail: Trail<'_, 'text>) -> Option<(Vec<Table>, bool)> {
        let Place { file, from, .. } = place;
        let code = self.code(file)?;
        let origin = self.blocks(file)?.origin(code, from)?;
        if let Origin::Value(start) = origin {
            if code.is_any_changed(from, LuauCode::is_changed) {
                return None;
            }
            return self.tables_of(self.expression(file, start)?, trail);
        }
        let source = source_of(origin)?;
        let chosen = trail.choices.iter().find(|choice| choice.is_of(file, source));
        let (choices, is_sure) = match chosen {
            Some(choice) => (vec![choice.clone()], true),
            None => self.choices(file, source, trail)?,
        };
        let given = choices.iter().map(|choice| match (choice, origin) {
            (Choice::Call { call, .. }, Origin::Parameter { position, .. }) => match call.given(position) {
                Given::Value(place) => Some(place),
                Given::Nothing | Given::Unknown => None,
            },
            (Choice::Turn { turn: Turn::Entry(entry, _), .. }, Origin::Element(..)) => Some(entry.place),
            _ => None,
        });
        let places = given.collect::<Option<Vec<_>>>()?;
        let trail = if matches!(source, Source::Function(_)) { trail.outside() } else { trail };
        self.all_tables(places.into_iter(), is_sure, trail)
    }

    fn all_tables(
        &self,
        places: impl Iterator<Item = Place>,
        is_sure: bool,
        trail: Trail<'_, 'text>,
    ) -> Option<(Vec<Table>, bool)> {
        let (mut found, mut is_sure) = (Vec::new(), is_sure);
        for place in places {
            let (tables, is_known) = self.tables_of(place, trail)?;
            found.extend(tables);
            is_sure &= is_known;
            if found.len() > MOST {
                return None;
            }
        }
        (!found.is_empty()).then_some((found, is_sure))
    }

    /// The function or the loop that gives several values to the expression at `place`, which must go
    /// together, when none is chosen yet. Nothing at all when a text of it cannot be read.
    #[expect(clippy::option_option, reason = "an unreadable text is not the same as no such source")]
    fn shared_source(&self, place: Place, choices: &[Choice<'text>]) -> Option<Option<Source>> {
        let Place { file, from, to } = place;
        let (code, blocks) = (self.code(file)?, self.blocks(file)?);
        let mut seen: Vec<Source> = Vec::new();
        let mut depth = 0_usize;
        for index in from..to {
            let text = code.text(index);
            match text {
                "[" => depth += 1,
                "]" => depth = depth.saturating_sub(1),
                _ => {}
            }
            let names = if text.starts_with('`') {
                let holes = pieces_of(text, index)?.into_iter();
                holes.filter_map(|part| if let Part::Hole(name, _) = part { Some(name) } else { None }).collect()
            } else if depth == 0 && is_name(text) && !code.is_field(index) {
                vec![text]
            } else {
                Vec::new()
            };
            for name in names {
                let source = blocks.origin_of(code, name, index).and_then(source_of);
                let Some(source) = source else { continue };
                if seen.contains(&source) && !choices.iter().any(|choice| choice.is_of(file, source)) {
                    return Some(Some(source));
                }
                seen.push(source);
            }
        }
        Some(None)
    }

    /// All that `source` may be in `file`, and whether it is for certain.
    fn choices(&self, file: usize, source: Source, trail: Trail<'_, 'text>) -> Option<(Vec<Choice<'text>>, bool)> {
        let turn = |from: usize, turn| Choice::Turn { file, from, turn };
        match source {
            Source::Function(function) => {
                let (calls, is_sure) = self.calls(file, function)?;
                Some((calls.into_iter().map(|call| Choice::Call { file, function, call }).collect(), is_sure))
            }
            Source::List(from, to) => {
                let (tables, is_sure) = self.tables_of(Place { file, from, to }, trail)?;
                let mut found = Vec::new();
                for table in tables {
                    let entries = self.entries(table);
                    if entries.last().is_some_and(|last| last.key == Key::Rank && self.is_several(last.place)) {
                        return None;
                    }
                    let mut rank = 0;
                    for entry in entries {
                        rank += usize::from(entry.key == Key::Rank);
                        found.push(turn(from, Turn::Entry(*entry, rank)));
                    }
                }
                Some((found, is_sure))
            }
            Source::Bounds(from, to) => {
                let (first, last) = split_at(self.code(file)?, Place { file, from, to }, &[","])?;
                let number = |place| {
                    let values = self.follow(place, trail)?;
                    let [held] = values.all.as_slice() else { return None };
                    held.text.as_ref()?.parse::<i64>().ok()
                };
                let (first, last) = (number(first)?, number(last)?);
                let is_short = last
                    .checked_sub(first)
                    .and_then(|count| usize::try_from(count).ok())
                    .is_some_and(|count| count < MOST);
                is_short.then(|| ((first..=last).map(|number| turn(from, Turn::Number(number))).collect(), true))
            }
        }
    }

    /// The names made by `parts` joined, each placed where its first followed part is written.
    fn joined(&self, whole: Place, parts: &[Part<'text>], trail: Trail<'_, 'text>) -> Option<Values> {
        let here = (whole.file, self.code(whole.file)?.line(whole.from));
        let mut found = Values::one(here.0, here.1, Some(String::new()));
        let mut read: Vec<BTreeSet<&str>> = Vec::new();
        for part in parts {
            let (ends, names) = match *part {
                Part::Text(text) => (Values::one(here.0, here.1, Some(text.to_owned())), BTreeSet::new()),
                Part::Words(place) => (self.follow(place, trail)?, self.names_read(place)?),
                Part::Hole(name, at) => {
                    let place = Place { from: at, to: at + 1, ..whole };
                    (self.follow_word(place, name, trail)?, BTreeSet::from([name]))
                }
            };
            if ends.all.len() > 1 {
                // Two parts that go together would give names that nothing writes.
                let is_mixed = !read.is_empty() && (found.is_tied || ends.is_tied);
                if is_mixed || read.iter().any(|other| !other.is_disjoint(&names)) {
                    return None;
                }
                read.push(names);
            }
            if found.all.len() * ends.all.len() > MOST {
                return None;
            }
            let mut all = Vec::new();
            for start in &found.all {
                for end in &ends.all {
                    let is_here = (start.file, start.line) == here;
                    let place = if is_here { (end.file, end.line) } else { (start.file, start.line) };
                    let text = format!("{}{}", start.text.as_ref()?, end.text.as_ref()?);
                    all.push(Held { file: place.0, line: place.1, text: Some(text) });
                }
            }
            found = Values { all, is_sure: false, is_tied: found.is_tied || ends.is_tied };
        }
        Some(found)
    }

    /// The names that the expression at `place` reads.
    fn names_read(&self, place: Place) -> Option<BTreeSet<&'text str>> {
        let code = self.code(place.file)?;
        let words = (place.from..place.to).filter(|&index| is_name(code.text(index)) && !code.is_field(index));
        Some(words.map(|index| code.text(index)).collect())
    }

    /// Whether the expression at `place` is the first parameter of one of `functions`, whose calls
    /// are judged by themselves.
    pub(in crate::model) fn is_given_to(&self, place: Place, functions: &BTreeSet<String>) -> bool {
        let (Some(code), Some(blocks)) = (self.code(place.file), self.blocks(place.file)) else {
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

impl Values {
    fn surely(self, is_sure: bool) -> Self {
        Self { is_sure: self.is_sure && is_sure, ..self }
    }
}

impl Choice<'_> {
    fn is_of(&self, place: usize, source: Source) -> bool {
        match (self, source) {
            (Self::Call { file, function, .. }, Source::Function(other)) => *file == place && *function == other,
            (Self::Turn { file, from, .. }, Source::List(other, _) | Source::Bounds(other, _)) => {
                *file == place && *from == other
            }
            _ => false,
        }
    }
}

fn source_of(origin: Origin) -> Option<Source> {
    match origin {
        Origin::Parameter { function, .. } => Some(Source::Function(function)),
        Origin::Element(from, to) | Origin::Key(from, to) => Some(Source::List(from, to)),
        Origin::Count(from, to) => Some(Source::Bounds(from, to)),
        Origin::Value(_) | Origin::Other => None,
    }
}

/// The two sides of the first of `marks` that no bracket holds in the expression at `place`.
fn split_at(code: &LuauCode<'_>, place: Place, marks: &[&str]) -> Option<(Place, Place)> {
    let mut at = place.from;
    while at < place.to && !marks.contains(&code.text(at)) {
        at = code.skip(at);
    }
    if at >= place.to {
        return None;
    }
    Some((Place { to: at, ..place }, Place { from: at + 1, ..place }))
}

/// The pieces of the expression at `place` when it joins several; nothing at all when one of its
/// texts cannot be read.
#[expect(clippy::option_option, reason = "an unreadable text is not the same as a single piece")]
fn parts_of<'text>(code: &LuauCode<'text>, place: Place) -> Option<Option<Vec<Part<'text>>>> {
    let parts = code.joined_parts(place.from, place.to);
    if let &[(from, to)] = parts.as_slice() {
        let text = code.text(from);
        return if to == from + 1 && text.starts_with('`') { pieces_of(text, from).map(Some) } else { Some(None) };
    }
    let words = parts.into_iter().map(|(from, to)| Part::Words(Place { from, to, ..place }));
    Some(Some(words.collect()))
}

/// The pieces of the text between backquotes at `index`; nothing when a hole is not a plain name.
fn pieces_of(text: &str, index: usize) -> Option<Vec<Part<'_>>> {
    let mut rest = text.strip_prefix('`')?.strip_suffix('`').filter(|inside| !inside.contains('\\'))?;
    let mut found = Vec::new();
    while let Some((before, after)) = rest.split_once('{') {
        let (name, next) = after.split_once('}')?;
        let is_plain = is_name(name) && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
        if !is_plain {
            return None;
        }
        found.push(Part::Text(before));
        found.push(Part::Hole(name, index));
        rest = next;
    }
    found.push(Part::Text(rest));
    Some(found)
}
