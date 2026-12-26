//! Stage 4: a file that writes several pages or surfaces in place and is longer than
//! [`LONGEST_FILE`] lines of code (`docs/structure.md`). Data only.
//!
//! A page written in place is, from the language reference: a `page` block of `pages` (§10.1), or
//! a `surface` or `popup` block that draws something itself (§6, §8). A block shown according to
//! a value may be a page too: that is only a doubt.

use crate::core::plm::{Kind, Token, is_mark, name_of, split_tokens};
use crate::model::answer::{Answer, Unread};
use crate::model::drawings::written_of;
use crate::model::facts::statements::statements;
use crate::model::files::Files;
use crate::model::source::Source;
use crate::model::structure::{Construction, SceneMap, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

/// A file longer than this many lines of code (neither blank nor only a comment) is too long to
/// hold several pages. Fixed before any trial, as the default of Pylint for a module
/// (`max-module-lines`), and not adjusted to a project.
pub const LONGEST_FILE: usize = 1000;

/// The words of a block that brings no drawing of its own.
const BRINGING: [&str; 4] = ["include", "mount", "page", "pages"];

/// A block that is a page, or may be one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// `page name`, `surface name`, `popup name` or `show: page == wifi`.
    pub what: String,
    /// The line that opens it.
    pub line: usize,
    /// The line that closes it.
    pub end: usize,
}

/// A long file with several pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LongFile {
    /// Its path.
    pub path: String,
    /// Its lines of code.
    pub code_lines: usize,
    /// The pages and surfaces written in place.
    pub pages: Vec<Block>,
}

/// The long files of one scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePages {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// A test, an example or a prototype.
    pub aside: bool,
    /// Whether a part or a mounted piece is there already.
    pub answer: Answer,
    /// The longest first.
    pub files: Vec<LongFile>,
    /// Long files whose pages are only blocks shown by a value: not sure.
    pub doubts: Vec<LongFile>,
}

/// What a file writes.
#[derive(Debug, Default)]
struct Read {
    code_lines: usize,
    sure: Vec<Block>,
    shown: Vec<Block>,
}

/// An open block.
struct Open {
    what: Option<String>,
    line: usize,
    /// `name == value` of its `show:`.
    shown: Option<(String, String)>,
    draws: bool,
    /// A `page`: what it draws is its own, not of the blocks around it.
    is_page: bool,
}

/// The name and value of a `show: name == value` written in `statement`.
fn condition(statement: &[Token]) -> Option<(String, String)> {
    let at =
        statement.windows(2).position(|pair| name_of(pair.first()) == Some("show") && is_mark(pair.get(1), ":"))?;
    let rest = statement.get(at + 2..)?;
    let name = name_of(rest.first())?;
    let value = is_mark(rest.get(1), "==").then(|| rest.get(2)).flatten()?;
    Some((name.to_owned(), written_of(std::slice::from_ref(value))))
}

fn read(text: &str) -> Read {
    let all = split_tokens(text);
    let lines: BTreeSet<usize> = all.iter().filter(|token| token.kind != Kind::Line).map(|token| token.line).collect();
    let mut found = Read { code_lines: lines.len(), ..Read::default() };
    let mut shown: Vec<(String, String, Block)> = Vec::new();
    let mut blocks: Vec<Open> = Vec::new();
    let mut last = 0;
    let mut braces = brace_lines(&all).into_iter();
    for (statement, ends) in statements(&all) {
        let head = name_of(statement.first());
        let line = statement.first().map_or(last, |token| token.line);
        last = line;
        let is_property = is_mark(statement.get(1), ":");
        if head.is_some_and(|head| !is_property && !BRINGING.contains(&head)) {
            // Every block around holds what is drawn here, up to the page that does.
            let page = blocks.iter().rposition(|block| block.is_page).unwrap_or(0);
            for block in blocks.iter_mut().skip(page) {
                block.draws = true;
            }
        }
        if ends != Some("{")
            && let (Some(here), Some(block)) = (condition(&statement), blocks.last_mut())
            && is_property
        {
            block.shown = Some(here);
        }
        let brace = if ends.is_some() { braces.next() } else { None };
        match ends {
            Some("{") => {
                let what = head.filter(|head| matches!(*head, "page" | "surface" | "popup")).map(|head| {
                    let name = name_of(statement.get(1)).map_or_else(String::new, |name| format!(" {name}"));
                    format!("{head}{name}")
                });
                let is_page = head == Some("page") && what.is_some();
                blocks.push(Open { what, line, shown: condition(&statement), draws: false, is_page });
            }
            Some("}") => {
                let end = brace.unwrap_or(last);
                if let Some(block) = blocks.pop() {
                    if let Some(what) = block.what.filter(|_| block.draws) {
                        found.sure.push(Block { what, line: block.line, end });
                    } else if let Some((name, value)) = block.shown.filter(|_| block.draws) {
                        let what = format!("show: {name} == {value}");
                        shown.push((name, value, Block { what, line: block.line, end }));
                    }
                }
            }
            _ => {}
        }
    }
    let mut values: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (name, value, _) in &shown {
        values.entry(name).or_default().insert(value);
    }
    found.shown = shown
        .iter()
        .filter(|(name, ..)| values.get(name.as_str()).is_some_and(|all| all.len() > 1))
        .map(|one| one.2.clone())
        .collect();
    found.sure.sort_by_key(|block| block.line);
    found
}

/// The line of each brace that ends a statement, in order: those outside `(` and `[`.
fn brace_lines(all: &[Token]) -> Vec<usize> {
    let mut depth = 0_usize;
    let mut found = Vec::new();
    for token in all {
        match token.kind {
            Kind::Mark("(" | "[") => depth += 1,
            Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
            Kind::Mark("{" | "}") if depth == 0 => found.push(token.line),
            _ => {}
        }
    }
    found
}

/// Whether the scene brings a part or mounts a piece.
fn has_pieces(map: &Construction, scene: &SceneMap) -> bool {
    scene.reached.iter().any(|&unit| map.units.get(unit).is_some_and(|unit| matches!(unit.kind, UnitKind::Part { .. })))
        || scene.files.iter().any(|file| map.mounted.contains(file))
}

/// The long files of each scene, in the order of the map.
pub(in crate::model) fn pages(sources: &[Source<'_>], files: &Files<'_>, map: &Construction) -> Vec<ScenePages> {
    let read: BTreeMap<&str, Read> = sources.iter().map(|source| (source.path, read(source.text))).collect();
    let scenes = map.scenes.iter().filter_map(|scene| {
        let unit = map.units.get(scene.scene)?;
        let (mut long, mut doubts, mut is_hidden) = (Vec::new(), Vec::new(), false);
        for path in &scene.files {
            let Some(found) = read.get(path.as_str()).filter(|found| found.code_lines > LONGEST_FILE) else { continue };
            let file = |pages: Vec<Block>| LongFile { path: path.clone(), code_lines: found.code_lines, pages };
            if found.sure.len() > 1 {
                if files.by_path.get(path.as_str()).is_some_and(|file| file.is_generated) {
                    is_hidden = true;
                } else {
                    long.push(file(found.sure.clone()));
                }
            } else if found.sure.len() + found.shown.len() > 1 {
                let mut all: Vec<Block> = found.sure.iter().chain(&found.shown).cloned().collect();
                all.sort_by_key(|block| block.line);
                doubts.push(file(all));
            }
        }
        long.sort_by(|first, second| {
            second.code_lines.cmp(&first.code_lines).then_with(|| first.path.cmp(&second.path))
        });
        let answer = Answer::of_scene(
            !long.is_empty(),
            has_pieces(map, scene),
            Unread { has_missing: !scene.missing.is_empty(), is_hidden, has_ignored: !scene.ignored.is_empty() },
        );
        Some(ScenePages {
            name: unit.name.clone(),
            path: unit.path.clone(),
            aside: scene.aside,
            answer,
            files: long,
            doubts,
        })
    });
    scenes.collect()
}
