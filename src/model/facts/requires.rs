//! The `require`s of the Luau files, and the file each one means. The engine looks for a module from
//! the folder of the logic that a scene starts, whatever the file that asks for it.

use crate::core::luau::tree::Tree;
use crate::core::path::parent_folder;
use crate::model::ReadFile;
use crate::model::facts::links::Links;
use crate::model::facts::luau_blocks::Blocks;
use crate::model::facts::luau_code::{LuauCode, content, is_trying};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

/// A `require` whose module is written in full.
#[derive(Debug, PartialEq, Eq)]
struct Asked<'text> {
    line: usize,
    module: &'text str,
    /// Whether the file goes on when the module is missing.
    is_tried: bool,
    is_later: bool,
}

/// What may stand before the `(` of a function written and called in place; after anything else, that `(` calls it.
const BEFORE_PLACED: [&str; 11] = ["", ";", "=", "(", ",", "return", "and", "or", "not", "then", "do"];

/// The functions of `code` that wait for a call, from their `function` to their `end`: those that the file does not run
/// while it is read.
fn later(code: &LuauCode<'_>, script: &Tree) -> Vec<Range<usize>> {
    let functions = script.outline().functions.iter().filter_map(|one| {
        let from = code.word_at(one.keyword)?;
        // One without its `end` goes to the end of the file.
        let end = code.word_at(one.end).unwrap_or(code.count());
        let before = from.checked_sub(2).map_or("", |at| code.text(at));
        let is_placed = code.text(end + 1) == ")" && code.text(end + 2) == "(" && BEFORE_PLACED.contains(&before);
        let is_run = code.before(from) == "(" && (is_trying(before) || is_placed);
        (!is_run).then_some(from..end)
    });
    let mut waiting: Vec<Range<usize>> = functions.collect();
    if !(0..code.count()).any(|at| code.text(at) == "require" && is_in(&waiting, at)) {
        return waiting;
    }
    let blocks = Blocks::read(code, script);
    let called = |at: usize| Some((at, function_called(code, &blocks, at)?));
    let calls: Vec<(usize, usize)> = (0..code.count()).filter_map(called).collect();
    // A function that runs runs those that it calls.
    loop {
        // A name written again may hold another function.
        let runs = |at: usize| !is_in(&waiting, at) && blocks.origin(code, at).is_some();
        let run: BTreeSet<usize> = calls.iter().filter(|(at, _)| runs(*at)).map(|&(_, function)| function).collect();
        let count = waiting.len();
        waiting.retain(|one| !run.contains(&one.start));
        if waiting.len() == count {
            return waiting;
        }
    }
}

/// Whether one of `ranges` holds the word at `index`.
fn is_in(ranges: &[Range<usize>], index: usize) -> bool {
    ranges.iter().any(|range| range.contains(&index))
}

/// The `function` of the local one that the word at `index` calls by its name.
fn function_called(code: &LuauCode<'_>, blocks: &Blocks<'_>, index: usize) -> Option<usize> {
    if code.text(index + 1) != "(" || code.is_field(index) || code.before(index) == "function" {
        return None;
    }
    let bound = blocks.bound_at(code, index)?;
    let function = if code.text(bound + 1) == "function" { bound + 1 } else { bound + 3 };
    (code.text(function) == "function" && (function == bound + 1 || code.text(bound + 2) == "=")).then_some(function)
}

/// The `require`s of `file` that write their module in full.
fn asked<'text>(file: &ReadFile<'text>) -> Vec<Asked<'text>> {
    let code = file.code();
    let (tried, later) = (code.tried(), later(code, file.script()));
    let calls = (0..code.count()).filter(|&at| code.text(at) == "require" && !code.is_field(at));
    let named = calls.filter_map(|at| {
        let has_brackets = code.text(at + 1) == "(";
        let argument = at + 1 + usize::from(has_brackets);
        let module = content(code.text(argument))?;
        // `require("page/" .. name)` is not known here.
        let is_whole = !has_brackets || code.text(argument + 1) == ")";
        is_whole.then(|| Asked {
            line: code.line(at),
            module,
            is_tried: is_in(&tried, at),
            is_later: is_in(&later, at),
        })
    });
    named.collect()
}

/// Whether `file` asks for a module whose name is not written in full: `require("page/" .. name)`,
/// or `require` given to another function.
fn asks_unread(file: &ReadFile<'_>) -> bool {
    let code = file.code();
    let count = (0..code.count()).filter(|&at| code.text(at) == "require" && !code.is_field(at)).count();
    count > asked(file).len()
}

/// A `require` of the file `from` that means the file `to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) struct Required {
    pub from: usize,
    pub line: usize,
    pub to: usize,
    /// Whether it waits for the call of a function: both files are then read whole.
    pub is_later: bool,
}

/// A `require` that no scene reaching its file can follow.
#[derive(Debug)]
pub(in crate::model) struct Missing<'files> {
    pub file: usize,
    pub line: usize,
    pub module: &'files str,
    /// The folders where the engine looks for it, at least one.
    pub folders: BTreeSet<&'files str>,
}

/// Whether the engine looks for a file named `module`: it refuses `..`, `.`, full paths and extensions.
pub(in crate::model) fn is_module_name(module: &str) -> bool {
    let holds = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '-');
    module.split('/').all(|step| !step.is_empty() && step.chars().all(holds))
}

/// The file of `module` looked for from `folder`, when the engine looks for one.
pub(in crate::model) fn module_file(folder: &str, module: &str) -> Option<String> {
    let slash = if folder.is_empty() { "" } else { "/" };
    is_module_name(module).then(|| format!("{folder}{slash}{module}.luau"))
}

/// How the Luau files are joined.
#[derive(Debug, Default)]
pub(in crate::model) struct Requires<'files> {
    /// In the order of the files, then of the lines.
    pub links: BTreeSet<Required>,
    pub missing: Vec<Missing<'files>>,
    /// The files with a `require` whose module cannot be read.
    pub unread: BTreeSet<usize>,
    /// Every module asked for, found or not.
    pub modules: BTreeSet<&'files str>,
    /// The Luau files that a scene or a library loads.
    pub loaded: BTreeSet<usize>,
}

impl<'files> Requires<'files> {
    /// The `require`s of `reads`, whose files are those of `links`; `starts` are the logics that a
    /// scene or a library starts.
    pub(in crate::model) fn new(links: &Links<'files>, reads: &[Arc<ReadFile<'files>>], starts: &[usize]) -> Self {
        let asked: Vec<Vec<Asked<'files>>> =
            reads.iter().map(|file| if file.is_logic() { asked(file) } else { Vec::new() }).collect();
        let of = |file: usize| asked.get(file).into_iter().flatten();
        let found = |folder: &str, module: &str| links.number(&module_file(folder, module)?);
        let folder_of = |file: usize| links.files.get(file).map_or("", |source| parent_folder(source.path));
        let mut folders: BTreeMap<usize, BTreeSet<&'files str>> = BTreeMap::new();
        for &start in starts {
            let folder = folder_of(start);
            for file in links.follow(start, |file| of(file).filter_map(|one| found(folder, one.module))) {
                folders.entry(file).or_default().insert(folder);
            }
        }
        let every: BTreeSet<&str> = starts.iter().map(|&start| folder_of(start)).collect();
        let unread = reads.iter().enumerate().filter(|(_, file)| file.is_logic() && asks_unread(file));
        let mut requires = Self { unread: unread.map(|(file, _)| file).collect(), ..Self::default() };
        requires.loaded = folders.keys().copied().collect();
        for (from, one) in (0..asked.len()).flat_map(|file| of(file).map(move |one| (file, one))) {
            requires.modules.insert(one.module);
            let known = folders.get(&from);
            let targets: BTreeSet<usize> =
                known.unwrap_or(&every).iter().filter_map(|folder| found(folder, one.module)).collect();
            // A file that no scene reaches does not say from which folder it is read.
            if known.is_some() || targets.len() == 1 {
                requires.links.extend(targets.iter().map(|&to| Required {
                    from,
                    line: one.line,
                    to,
                    is_later: one.is_later,
                }));
            }
            let folders = known.filter(|_| targets.is_empty() && !one.is_tried);
            requires.missing.extend(folders.map(|folders| Missing {
                file: from,
                line: one.line,
                module: one.module,
                folders: folders.clone(),
            }));
        }
        requires
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_module_written_in_full_is_read() {
        let text = "local a = require(\"x/a\")\nlocal b = require 'b'\nlocal c = require(\"x/\" .. name)\n\
                    local d = host.require(\"d\")\n-- require(\"e\")\nlocal ok, f = pcall(require, \"f\")\n\
                    pcall(function() return require(\"g\") end)\n";
        let file = ReadFile::new("a.luau", text);
        let found: Vec<_> = asked(&file).into_iter().map(|one| (one.line, one.module, one.is_tried)).collect();
        assert_eq!(found, [(1, "x/a", false), (2, "b", false), (7, "g", true)]);
        assert!(asks_unread(&file));
        assert!(!asks_unread(&ReadFile::new("b.luau", "local a = require(\"x/a\")\n")));
    }
}
