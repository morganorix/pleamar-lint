//! The calls that the logic makes to the engine, and what their arguments say (`src/logic_luau.rs` of
//! pleamar 0.9.0-exp.17).

use crate::model::facts::luau_code::{content, is_trying};
use crate::model::facts::luau_project::{Key, Place, Project};
use std::collections::BTreeSet;

/// The functions of the engine that are read, by the table that holds them.
const TABLES: [(&str, &[&str]); 5] = [
    ("sys", &["watch", "ask", "call"]),
    ("sound", &["play", "load", "tone", "volume"]),
    ("microphone", &["devices", "open", "record", "pipe"]),
    ("stream", &["open", "push"]),
    ("canvas", &["save", "load"]),
];

/// Those that no table holds.
const ALONE: [&str; 8] = ["run", "spawn", "pad", "emit", "on", "require", "focus", "held"];

/// A call of the engine: the function, and what it is given.
pub(in crate::model) struct Called {
    pub file: usize,
    pub line: usize,
    /// `sys.call`, or `run`.
    pub function: String,
    pub items: Vec<Place>,
    /// Whether the logic goes on when the engine refuses it: `pcall` or `xpcall` is around it.
    pub is_tried: bool,
}

/// A text that an expression gives.
pub(in crate::model) struct Named {
    pub file: usize,
    pub line: usize,
    pub text: String,
    pub is_sure: bool,
}

/// Every call of the engine in the logic of `project`.
pub(in crate::model) fn engine_calls(project: &Project<'_, '_>) -> Vec<Called> {
    let replaced = replaced(project);
    let calls = project.files().flat_map(|(file, code)| {
        let is_kept = |index: &usize| !replaced.contains(code.text(*index));
        let tried = code.tried();
        let read = |index: usize| {
            let is_tried = tried.iter().any(|given| given.contains(&index));
            Some(Called { is_tried, ..called(project, file, index)? })
        };
        (0..code.count()).filter(is_kept).filter_map(read).collect::<Vec<_>>()
    });
    calls.collect()
}

/// The call of the engine whose function is named at `index`.
fn called(project: &Project<'_, '_>, file: usize, index: usize) -> Option<Called> {
    let code = project.code(file)?;
    let first = code.text(index);
    let (function, last) = if ALONE.contains(&first) {
        (first.to_owned(), index)
    } else {
        let (table, fields) = TABLES.iter().find(|(table, _)| *table == first)?;
        let field = code.text(index + 2);
        if code.text(index + 1) != "." || !fields.contains(&field) {
            return None;
        }
        (format!("{table}.{field}"), index + 2)
    };
    if code.is_field(index) || code.before(index) == "function" || code.is_key(index) {
        return None;
    }
    if project.blocks(file)?.bound_at(code, index).is_some() {
        return None;
    }
    let line = code.line(index);
    if code.text(last + 1) == "(" {
        let (items, _) = project.items(file, last + 1)?;
        return Some(Called { file, line, function, items, is_tried: false });
    }
    // `run "date"`
    if content(code.text(last + 1)).is_some() {
        let items = vec![Place { file, from: last + 1, to: last + 2 }];
        return Some(Called { file, line, function, items, is_tried: false });
    }
    // `pcall(run, "date", …)`
    let open = index.checked_sub(1).filter(|&open| code.text(open) == "(")?;
    if code.text(last + 1) != "," || !is_trying(code.before(open)) {
        return None;
    }
    let given = if code.before(open) == "pcall" { 1 } else { 2 };
    let (items, _) = project.items(file, open)?;
    Some(Called { file, line, function, items: items.into_iter().skip(given).collect(), is_tried: true })
}

/// The names of the engine that the project gives a value of its own, for all its files.
fn replaced<'text>(project: &Project<'_, 'text>) -> BTreeSet<&'text str> {
    let written = project.files().flat_map(|(file, code)| {
        let is_replaced = move |&index: &usize| {
            let name = code.text(index);
            (ALONE.contains(&name) || TABLES.iter().any(|(table, _)| *table == name))
                && (code.before(index) == "function" || code.text(index + 1) == "=")
                && !code.is_field(index)
                && !code.is_key(index)
                && project.blocks(file).is_some_and(|blocks| blocks.bound_at(code, index).is_none())
        };
        (0..code.count()).filter(is_replaced).map(|index| code.text(index)).collect::<Vec<_>>()
    });
    written.collect()
}

pub(in crate::model) fn texts(project: &Project<'_, '_>, place: Place) -> Vec<Named> {
    let Some(found) = project.texts(place) else { return Vec::new() };
    let is_sure = found.is_sure;
    found.names.into_iter().map(|(file, line, text)| Named { file, line, text, is_sure }).collect()
}

/// The values of the field `name` of the table at `place`.
pub(in crate::model) fn field(project: &Project<'_, '_>, place: Place, name: &str) -> Vec<Place> {
    let tables = project.known_tables(place).unwrap_or_default();
    let entries = tables.into_iter().flat_map(|table| project.entries(table));
    entries.filter(|entry| entry.key == Key::Name(name)).map(|entry| entry.place).collect()
}

/// The text of the expression at `place` when it can only be that one.
pub(in crate::model) fn only_text(project: &Project<'_, '_>, place: Place) -> Option<String> {
    let mut found = texts(project, place);
    let only = found.pop().filter(|one| found.is_empty() && one.is_sure)?;
    Some(only.text)
}
