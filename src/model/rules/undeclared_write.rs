//! `undeclared-write`: the logic writes `text.x`, `fact["x"]` or `model.x` and no `.plm` declares
//! `x`: in a required module, the engine only says so when the line runs. A name is read from a text or from a constant
//! of the file. One finding by name and file, on its first write. A name built at run time is a
//! doubt at each write; a name that a file not given to the rule may declare is a doubt on its
//! `import` or `include`, one by file. A name the engine makes, and a `fact` bound by the file, are
//! silent.
//!
//! Options: `setters` (functions or methods of the project whose first argument is the name
//! written; none by default).

use crate::core::path::extension;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::function_names;
use crate::model::rules::luau_code::{LuauCode, Written};
use crate::model::rules::scene_names::{Declaration, SceneNames};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Name of the kind of rule.
pub const NAME: &str = "undeclared-write";

/// The tables of the engine through which the logic writes the scene.
const TABLES: &[&str] = &["text", "fact", "model"];

/// How many of the names that may be written a doubt lists.
const LISTED: usize = 8;

/// The question about a name built at run time by `writer`, from `start` then `end`.
fn built_question(scene: &SceneNames, writer: &str, start: &str, end: &str) -> String {
    let head = format!("`{writer}` writes a name built at run time:");
    if start.is_empty() && end.is_empty() {
        return format!("{head} nothing of the name is known: which name does it write?");
    }
    let known = format!("{head} only `{start}…{end}` is known");
    let names = scene.matching(start, end);
    if names.is_empty() {
        return format!("{known}; no declared name matches it: which name does it write?");
    }
    let shown: Vec<String> = names.iter().take(LISTED).map(|name| format!("`{name}`")).collect();
    let others = names.len().saturating_sub(LISTED);
    let more = if others == 0 { String::new() } else { format!(" and {others} more") };
    format!("{known}; declared names that match: {}{more}: is it always one of them?", shown.join(", "))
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
        let scene = SceneNames::read(files);
        let mut findings = Vec::new();
        let mut unread: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
        let codes: Vec<(usize, LuauCode<'_>)> = files
            .iter()
            .enumerate()
            .filter(|(_, source)| extension(source.path) == Some("luau"))
            .map(|(index, source)| (index, LuauCode::new(source.text)))
            .collect();
        for (index, code) in &codes {
            let mut writes = code.writes(TABLES);
            writes.extend(code.setter_calls(&self.setters));
            writes.sort_by_key(|&(line, ..)| line);
            let mut told = BTreeSet::new();
            for (line, writer, written) in writes {
                let name = match written {
                    Written::Name(name) => name,
                    Written::Joined(name) => {
                        if scene.find(&name) != Declaration::Known {
                            let message = format!(
                                "`{name}` is joined from constants by the logic, but no scene file given to the rule declares it: is it meant?"
                            );
                            findings.push((*index, LineFinding::doubt(line, message)));
                        }
                        continue;
                    }
                    Written::Built { start, end } => {
                        if scene.has_scene() && !scene.is_built_by_engine(&start, &end) {
                            let message = built_question(&scene, writer, &start, &end);
                            findings.push((*index, LineFinding::doubt(line, message)));
                        }
                        continue;
                    }
                };
                match scene.find(name) {
                    Declaration::MayBeIn(numbers) => {
                        for number in numbers {
                            unread.entry(number).or_default().insert(name);
                        }
                    }
                    Declaration::Unknown if told.insert(name) => {
                        let message = format!(
                            "`{name}` is written by the logic, but no scene file declares it as a fact, a text or a model"
                        );
                        findings.push((*index, LineFinding::new(line, message)));
                    }
                    Declaration::Known | Declaration::Unknown => {}
                }
            }
        }
        findings.extend(scene.unread_doubts(&unread));
        findings
    }
}
