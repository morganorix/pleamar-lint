//! `undeclared-write`: the logic writes `text.x`, `fact["x"]` or `model.x` and no `.plm` declares
//! `x`: in a required module, the engine only says so when the line runs. A name is read from a text or from a constant
//! of the file (`local NAME = "x"`, or `Class.NAME = "x"` written once). One finding by name and file,
//! on its first write. A name held by a loop, a field or a parameter is followed to where the logic
//! writes it (`luau_origins`) and judged there. A name built at run time is a doubt at each write; a
//! name that a file not given to the rule may declare is a doubt on its `import` or `include`, one
//! by file. A name the engine makes, and a `fact` bound by the file, are
//! silent.
//!
//! Options: `setters` (functions or methods of the project whose first argument is the name
//! written; none by default).

use crate::model::facts::luau_code::Written;
use crate::model::facts::luau_project::{Place, Project};
use crate::model::facts::names::{Declaration, SceneNames, UnreadNames};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::function_names;
use crate::model::source::Source;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "undeclared-write";

/// The tables of the engine through which the logic writes the scene.
const TABLES: &[&str] = &["text", "fact", "model"];

/// How many of the names that may be written a doubt lists.
const LISTED: usize = 8;

/// The question about the name that `write` builds at run time, from `start` then `end`.
fn built_question(scene: &SceneNames, write: &str, start: &str, end: &str) -> String {
    let head = format!("`{write}` writes a name built at run time:");
    if start.is_empty() && end.is_empty() {
        return format!("{head} nothing of the name is known: which name does it write?");
    }
    let known = format!("{head} only `{start}…{end}` is known");
    let names = scene.matching(start, end);
    if names.is_empty() {
        let absent: Vec<String> = scene.unread_paths().map(|path| format!("`{path}`")).collect();
        let files = match absent.as_slice() {
            [] => String::new(),
            [one] => format!(", but {one} is not among the files of the rule"),
            several => format!(", but {} are not among the files of the rule", several.join(", ")),
        };
        return format!("{known}; no declared name matches it{files}: which name does it write?");
    }
    let shown: Vec<String> = names.iter().take(LISTED).map(|name| format!("`{name}`")).collect();
    let others = names.len().saturating_sub(LISTED);
    let more = if others == 0 { String::new() } else { format!(" and {others} more") };
    format!("{known}; declared names that match: {}{more}: is it always one of them?", shown.join(", "))
}

/// What is said on `line`, where the logic holds `name`, that `by` writes and that nothing declares.
fn followed_finding(line: usize, name: &str, by: &str, is_sure: bool) -> LineFinding {
    let head = format!("`{name}` is written by the logic through {by}, but no scene file declares it");
    if is_sure {
        LineFinding::new(line, format!("{head} as a fact, a text or a model: declare it, or correct the name"))
    } else {
        LineFinding::doubt(line, format!("{head}: is it meant?"))
    }
}

/// Options of `undeclared-write`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndeclaredWriteOptions {
    /// Names of the functions or methods that write the name given first.
    #[serde(default)]
    pub setters: Vec<String>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UndeclaredWrite {
    setters: BTreeSet<String>,
}

impl Configurable for UndeclaredWrite {
    type Options = UndeclaredWriteOptions;

    fn configured(options: UndeclaredWriteOptions) -> Result<Self, String> {
        Ok(Self { setters: function_names(options.setters, "setters")? })
    }
}

impl Rule for UndeclaredWrite {
    fn level(&self) -> Level {
        Level::Critical
    }

    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for UndeclaredWrite {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let scene = SceneNames::read(&reads, maps.installed());
        let mut findings = Vec::new();
        let mut unread = UnreadNames::default();
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        // What is said of a followed name, once for the place where the logic holds it.
        let mut followed = BTreeSet::new();
        for (file, (index, read)) in logic.iter().enumerate() {
            let (index, code) = (*index, read.code());
            let mut writes = code.writes(TABLES);
            writes.extend(code.setter_calls(&self.setters));
            writes.sort_by_key(|&(line, ..)| line);
            let mut told = BTreeSet::new();
            for (line, writer, written) in writes {
                let name = match written {
                    Written::Name(name) => name,
                    Written::Joined(name) => {
                        match scene.find(&name) {
                            Declaration::Known => {}
                            Declaration::MayBeIn(numbers) => unread.insert(numbers, &name),
                            Declaration::Unknown => {
                                let message = format!(
                                    "`{name}` is joined from constants by the logic, but no scene file given to the rule declares it: is it meant?"
                                );
                                findings.push((index, LineFinding::doubt(line, message)));
                            }
                        }
                        continue;
                    }
                    Written::Built { words: (from, to), start, end } => {
                        let place = Place { file, from, to };
                        if scene.has_scene()
                            && !scene.is_built_by_engine(&start, &end)
                            && !project.is_given_to(place, &self.setters)
                        {
                            let expression = code.expression(from, to);
                            let write = if TABLES.contains(&writer) {
                                format!("{writer}[{expression}]")
                            } else {
                                format!("{writer}({expression})")
                            };
                            if let Some(origins) = project.names(place) {
                                let by = files.get(index).map_or("", |source| source.path);
                                let by = format!("`{write}` ({by}:{line})");
                                for (held, line, name) in origins.names {
                                    let Some(&(held, _)) = logic.get(held) else { continue };
                                    match scene.find(&name) {
                                        Declaration::Known => {}
                                        Declaration::MayBeIn(numbers) => unread.insert(numbers, &name),
                                        Declaration::Unknown => {
                                            let finding = followed_finding(line, &name, &by, origins.is_sure);
                                            if followed.insert((held, line, name)) {
                                                findings.push((held, finding));
                                            }
                                        }
                                    }
                                }
                                continue;
                            }
                            let message = built_question(&scene, &write, &start, &end);
                            findings.push((index, LineFinding::doubt(line, message)));
                        }
                        continue;
                    }
                };
                match scene.find(name) {
                    Declaration::MayBeIn(numbers) => unread.insert(numbers, name),
                    Declaration::Unknown if told.insert(name) => {
                        let message = format!(
                            "`{name}` is written by the logic, but no scene file declares it as a fact, a text or a model: \
                             declare it, or correct the name"
                        );
                        findings.push((index, LineFinding::new(line, message)));
                    }
                    Declaration::Known | Declaration::Unknown => {}
                }
            }
        }
        findings.extend(scene.unread_doubts(&unread));
        findings
    }
}
