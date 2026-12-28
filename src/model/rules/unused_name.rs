//! `unused-name`: a `let`, `fact`, `component` or `event` declared by a `.plm` file and cited
//! nowhere but in its own declarations: neither `pleamar --check` nor another rule says it. Like the
//! `no-unused-vars` of `ESLint`, a name is cited widely (any word of a scene, any word or text of the
//! logic that holds it), and a name that only cites itself is unused. A fact written and never read is
//! left alone. A doubt, not a fault, when the logic may build the name, when a file that the rule is
//! not given may use it (one doubt by such file), or when the library that declares it is imported
//! by no file of the rule (one doubt by library file). What the engine reads or sends by itself is
//! silent.
//!
//! Options: `kinds` (`let`, `fact`, `component` and `event` by default).

use crate::core::parallel::map_all;
use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::exception::Exceptions;
use crate::model::facts::engine::{is_engine_event, is_engine_fact};
use crate::model::facts::luau_code::LuauCode;
use crate::model::facts::names::{SceneNames, can_make};
use crate::model::facts::said::{HOLE, KINDS};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound;

/// Name of the kind of rule.
pub const NAME: &str = "unused-name";

/// How many names a doubt about several of them lists.
const LISTED: usize = 3;

/// A declaration of a name.
#[derive(Debug)]
struct Declaration {
    kind: &'static str,
    name: String,
    file: usize,
    line: usize,
}

/// One `.plm` file of the rule.
struct Scene<'read, 'text> {
    number: usize,
    file: &'read ReadFile<'text>,
}

/// What all the scene files declare.
#[derive(Default)]
struct Declared {
    declarations: Vec<Declaration>,
    names: BTreeSet<String>,
    /// The names made by a `repeat`, apart: few, and each written name is tried against them.
    holed: Vec<String>,
    lets: BTreeSet<String>,
    /// Libraries and surnames, which may be written before a name.
    owners: BTreeSet<String>,
    /// The `(file, first, last)` positions where a name only cites itself.
    own: BTreeMap<String, Vec<(usize, usize, usize)>>,
}

/// What every name made from `template` starts with: a cheap test before `can_make`.
fn fixed_start(template: &str) -> &str {
    template.split_once(HOLE).map_or(template, |(start, _)| start)
}

impl Declared {
    fn read(scenes: &[Scene<'_, '_>]) -> Self {
        let mut declared = Self::default();
        for scene in scenes {
            let said = scene.file.said();
            declared.owners.extend(said.owners.iter().cloned());
            for one in &said.declarations {
                if one.kind == "let" {
                    declared.lets.insert(one.name.clone());
                }
                declared.names.insert(one.name.clone());
                declared.own.entry(one.name.clone()).or_default().push((scene.number, one.first, one.last));
                let declaration =
                    Declaration { kind: one.kind, name: one.name.clone(), file: scene.number, line: one.line };
                declared.declarations.push(declaration);
            }
        }
        // The elements and the links of a `let` made in a `repeat` are part of its declaration.
        for scene in scenes {
            for one in &scene.file.said().rebound {
                if declared.lets.contains(&one.name) {
                    declared.own.entry(one.name.clone()).or_default().push((scene.number, one.first, one.last));
                }
            }
        }
        declared.holed = declared.names.iter().filter(|name| name.contains(HOLE)).cloned().collect();
        declared
    }

    /// The declared names that the word `written` may cite, wherever it is written.
    fn matching(&self, written: &str) -> BTreeSet<&String> {
        let parts: Vec<&str> = written.split('.').collect();
        let mut starts = vec![0];
        starts.extend(
            (1..parts.len()).take_while(|&at| parts.get(at - 1).is_some_and(|part| self.owners.contains(*part))),
        );
        let mut matching = BTreeSet::new();
        for start in starts {
            for end in start + 1..=parts.len() {
                let candidate = parts.get(start..end).unwrap_or_default().join(".");
                if candidate.starts_with(HOLE) && !candidate.contains('.') {
                    // The bare counter of a `repeat` could be any name: it tells nothing.
                    continue;
                }
                if candidate.contains(HOLE) {
                    let fixed = fixed_start(&candidate);
                    let after = self.names.range::<str, _>((Bound::Included(fixed), Bound::Unbounded));
                    let near = after.take_while(|name| name.starts_with(fixed));
                    matching.extend(near.filter(|name| can_make(&candidate, name)));
                } else {
                    matching.extend(self.names.get(&candidate));
                    let near = self.holed.iter().filter(|name| candidate.starts_with(fixed_start(name)));
                    matching.extend(near.filter(|name| can_make(name, &candidate)));
                }
            }
        }
        matching
    }

    /// Notes which of the names `matching` a word are cited by it at `position` of the file `number`.
    fn cite(&self, matching: &BTreeSet<&String>, number: usize, position: usize, cited: &mut BTreeSet<String>) {
        for &name in matching {
            if cited.contains(name) {
                continue;
            }
            let is_own = self.own.get(name).is_some_and(|spans| {
                spans.iter().any(|&(file, first, last)| file == number && (first..=last).contains(&position))
            });
            if !is_own {
                cited.insert(name.clone());
            }
        }
    }

    /// The declared names that the scene files cite.
    fn cited(&self, scenes: &[Scene<'_, '_>]) -> BTreeSet<String> {
        let mut cited = BTreeSet::new();
        // A project writes the same words over and over: each is searched for only once.
        let written: BTreeSet<&str> = scenes
            .iter()
            .flat_map(|scene| scene.file.said().cited.iter().map(|(written, _)| written.as_str()))
            .collect();
        let written: Vec<&str> = written.into_iter().collect();
        let matching = map_all(&written, |written| self.matching(written));
        let searched: BTreeMap<&str, BTreeSet<&String>> = written.into_iter().zip(matching).collect();
        for scene in scenes {
            for (written, position) in &scene.file.said().cited {
                if let Some(matching) = searched.get(written.as_str()) {
                    self.cite(matching, scene.number, *position, &mut cited);
                }
            }
        }
        cited
    }
}

/// The names of `unused`, in their order, each once: several files may declare the same one.
fn distinct<'names>(unused: &[&'names Declaration]) -> Vec<&'names str> {
    let mut seen = BTreeSet::new();
    unused.iter().map(|one| one.name.as_str()).filter(|name| seen.insert(*name)).collect()
}

/// The first of `names`, as a doubt shows them.
fn listed(names: &[&str]) -> String {
    let first: Vec<String> = names.iter().take(LISTED).map(|name| format!("`{name}`")).collect();
    let more = if names.len() > LISTED { "…" } else { "" };
    format!("{}{more}", first.join(", "))
}

/// The doubt about the unused names of a library that nothing imports.
fn library_question(library: &str, names: &[&str]) -> String {
    let count = names.len();
    let verb = if count == 1 { "is" } else { "are" };
    format!(
        "library `{library}` is imported by no file of the rule, and {count} of its names {verb} cited nowhere here ({}): does another project use them?",
        listed(names)
    )
}

/// The doubt about the unused names that `path`, a file the rule is not given, may use.
fn unread_question(path: &str, names: &[&str]) -> String {
    let count = names.len();
    let (noun, verb, them) = if count == 1 { ("name", "is", "it") } else { ("names", "are", "them") };
    format!(
        "`{path}` is not among the files of the rule: {count} {noun} {verb} cited nowhere here ({}) and it may use {them}: does it?",
        listed(names)
    )
}

/// Options of `unused-name`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnusedNameOptions {
    /// The kinds of declarations judged.
    pub kinds: Option<Vec<String>>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnusedName {
    kinds: BTreeSet<String>,
}

impl Configurable for UnusedName {
    type Options = UnusedNameOptions;

    fn configured(options: UnusedNameOptions) -> Result<Self, String> {
        let kinds = options.kinds.unwrap_or_else(|| KINDS.iter().map(|kind| (*kind).to_owned()).collect());
        if kinds.is_empty() {
            return Err("option `kinds` is empty".to_owned());
        }
        if let Some(unknown) = kinds.iter().find(|kind| !KINDS.contains(&kind.as_str())) {
            return Err(format!("unknown kind `{unknown}` in option `kinds` (known: {})", KINDS.join(", ")));
        }
        Ok(Self { kinds: kinds.into_iter().collect() })
    }
}

impl Rule for UnusedName {
    fn level(&self) -> Level {
        Level::Medium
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

impl ReadingRule for UnusedName {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let scenes: Vec<Scene<'_, '_>> = reads
            .iter()
            .enumerate()
            .filter(|(_, file)| extension(file.source().path) == Some("plm"))
            .map(|(number, file)| Scene { number, file })
            .collect();
        let declared = Declared::read(&scenes);
        let cited = declared.cited(&scenes);
        let names = SceneNames::read(&reads, maps.installed());
        let logic = logic(&reads);
        let codes = || logic.iter().map(|(_, file)| file.code());
        let words: String = codes().map(LuauCode::cited_text).collect();
        let built: Vec<(&str, &str)> = codes().flat_map(LuauCode::built_parts).collect();
        let users = names.unread_users();
        // A declaration that an exception allows keeps a finding of its own, so that the exception
        // silences it rather than being told useless, and the doubts do not count it.
        let exceptions: Vec<Exceptions> =
            files.iter().map(|source| Exceptions::scan(source.text, "//", &[NAME]).0).collect();
        let libraries: BTreeMap<usize, &str> = scenes
            .iter()
            .filter(|scene| !names.is_imported(scene.number))
            .filter_map(|scene| Some((scene.number, scene.file.said().last_library.as_deref()?)))
            .collect();

        let mut findings = Vec::new();
        let mut unimported: BTreeMap<usize, Vec<&Declaration>> = BTreeMap::new();
        let mut unsure: Vec<&Declaration> = Vec::new();
        for declaration in &declared.declarations {
            let Declaration { kind, name, file, line } = declaration;
            let is_engine = (*kind == "fact" && is_engine_fact(name)) || (*kind == "event" && is_engine_event(name));
            // In the logic, a name made by a `repeat` is cited by its start.
            let known = name.split(HOLE).next().unwrap_or(name);
            if !self.kinds.contains(*kind) || cited.contains(name) || is_engine || words.contains(known) {
                continue;
            }
            let shown = format!("`{kind} {name}`");
            let may_build = |&&(start, end): &&(&str, &str)| {
                name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end)
            };
            if libraries.contains_key(file) {
                unimported.entry(*file).or_default().push(declaration);
            } else if let Some((start, end)) =
                built.iter().find(may_build).filter(|_| matches!(*kind, "fact" | "event"))
            {
                let message = format!(
                    "{shown} is cited nowhere, but the logic builds a name `{start}…{end}` that may be this one: is it?"
                );
                findings.push((*file, LineFinding::doubt(*line, message)));
            } else if !users.is_empty()
                && exceptions.get(*file).is_none_or(|one| one.markers_covering(*line, NAME).is_empty())
            {
                unsure.push(declaration);
            } else {
                findings.push((
                    *file,
                    LineFinding::new(*line, format!("{shown} is declared and nothing cites it: remove it, or use it")),
                ));
            }
        }
        if !unsure.is_empty() {
            let unsure = distinct(&unsure);
            for (path, file, line) in &users {
                findings.push((*file, LineFinding::doubt(*line, unread_question(path, &unsure))));
            }
        }
        for (file, unused) in unimported {
            let library = libraries.get(&file).copied().unwrap_or_default();
            let line = unused.first().map_or(1, |one| one.line);
            findings.push((file, LineFinding::doubt(line, library_question(library, &distinct(&unused)))));
        }
        findings.sort_by_key(|(file, finding)| (*file, finding.line));
        findings
    }
}
