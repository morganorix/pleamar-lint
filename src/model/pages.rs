//! Stage 4: a file that writes several pages or surfaces in place and is longer than
//! [`LONGEST_FILE`] lines of code (`docs/structure.md`). Data only.
//!
//! A page written in place is, from the language reference: a `page` block of `pages` (§10.1), or
//! a `surface` or `popup` block that draws something itself (§6, §8). A block shown according to
//! a value may be a page too: that is only a doubt.

use crate::core::parallel::map_all;
use crate::core::plm::tree::Tree;
use crate::core::plm::{is_mark, name_of};
use crate::model::ReadFile;
use crate::model::answer::{Answer, Unread};
use crate::model::drawings::written_of;
use crate::model::facts::outline::{Step, count_code_lines, words_of};
use crate::model::files::Files;
use crate::model::structure::{Construction, SceneMap, UnitKind};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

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

/// The name and value of a `show: name == value` written in `range`.
fn condition(tree: &Tree<'_>, range: Range<usize>) -> Option<(String, String)> {
    let rest = words_of(tree, tree.inline_value(range, "show")?);
    let name = name_of(rest.first())?;
    let value = is_mark(rest.get(1), "==").then(|| rest.get(2)).flatten()?;
    Some((name.to_owned(), written_of(std::slice::from_ref(value))))
}

fn read(tree: &Tree<'_>, steps: &[Step]) -> Read {
    let mut found = Read { code_lines: count_code_lines(tree), ..Read::default() };
    let mut shown: Vec<(String, String, Block)> = Vec::new();
    let mut blocks: Vec<Open> = Vec::new();
    for step in steps {
        let written = match step {
            Step::Written(written) => written,
            Step::Closed(end) => {
                let Some(block) = blocks.pop() else { continue };
                if let Some(what) = block.what.filter(|_| block.draws) {
                    found.sure.push(Block { what, line: block.line, end: *end });
                } else if let Some((name, value)) = block.shown.filter(|_| block.draws) {
                    let what = format!("show: {name} == {value}");
                    shown.push((name, value, Block { what, line: block.line, end: *end }));
                }
                continue;
            }
        };
        let head = name_of(written.words.first());
        if head.is_some_and(|head| !written.is_property && !BRINGING.contains(&head)) {
            // Every block around holds what is drawn here, up to the page that does.
            let page = blocks.iter().rposition(|block| block.is_page).unwrap_or(0);
            for block in blocks.iter_mut().skip(page) {
                block.draws = true;
            }
        }
        if written.is_property
            && let Some(block) = blocks.last_mut()
            && let Some(here) = condition(tree, written.range.clone())
        {
            block.shown = Some(here);
        }
        if written.opens {
            let what = head.filter(|head| matches!(*head, "page" | "surface" | "popup")).map(|head| {
                let name = name_of(written.words.get(1)).map_or_else(String::new, |name| format!(" {name}"));
                format!("{head}{name}")
            });
            let is_page = head == Some("page") && what.is_some();
            let shown = condition(tree, written.range.clone());
            blocks.push(Open { what, line: written.line, shown, draws: false, is_page });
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

/// Whether the scene brings a part or mounts a piece.
fn has_pieces(map: &Construction, scene: &SceneMap) -> bool {
    scene.reached.iter().any(|&unit| map.units.get(unit).is_some_and(|unit| matches!(unit.kind, UnitKind::Part { .. })))
        || scene.files.iter().any(|file| map.mounted.contains(file))
}

/// The long files of each scene, in the order of the map.
pub(in crate::model) fn pages(reads: &[Arc<ReadFile<'_>>], files: &Files<'_>, map: &Construction) -> Vec<ScenePages> {
    let each = map_all(reads, |one| read(one.scene(), one.outline()));
    let read: BTreeMap<&str, Read> = reads.iter().map(|one| one.source().path).zip(each).collect();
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
