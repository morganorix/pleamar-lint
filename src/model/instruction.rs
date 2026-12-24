//! What to do for the common values: which files to create or complete, which values to name, and
//! where. Data only: the words are written by the view. Only the first step is told.

use crate::model::rule::Source;
use crate::model::structure::{Construction, Role, UnitKind, is_aside};
use crate::model::values::{Answer, Files, Judgement, Sort, Value, judgement};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// How many values an instruction cites.
pub const CITED: usize = 10;

/// The name of the file of values when the project has none.
const THEME: &str = "theme";

/// A value to name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The value and its places.
    pub value: Value,
    /// The name it has, or the one proposed.
    pub name: String,
    /// The file the `let` belongs to.
    pub destination: String,
    /// The `let` to delete once it has moved, as `file:line`.
    pub moved_from: Option<String>,
    /// Whether the destination already declares it.
    pub is_declared: bool,
    /// The roles it is written for, when there are several.
    pub roles: Vec<String>,
}

/// A file that the step creates or completes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its path.
    pub path: String,
    /// Whether it does not exist yet.
    pub is_new: bool,
    /// Whether it is a library (and not a scene).
    pub is_library: bool,
    /// The files that have to import it, with the path to write.
    pub importers: Vec<(String, String)>,
}

/// The first step to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    /// The sorts it is about.
    pub sorts: Vec<Sort>,
    /// The files to create or complete.
    pub targets: Vec<Target>,
    /// The values, the most repeated first.
    pub entries: Vec<Entry>,
    /// How many common values are left out.
    pub more: usize,
    /// The scenes to check.
    pub scenes: Vec<String>,
    /// Whether some file involved is a `strict` library.
    pub has_strict: bool,
    /// Whether some file involved is brought by `mount`.
    pub has_mounted: bool,
}

/// What is known of the project while the values get a place.
struct Project<'files> {
    files: Files<'files>,
    map: &'files Construction,
    judgement: &'files Judgement,
}

/// The folder of `path`, with its last `/`; empty at the root.
fn folder_of(path: &str) -> &str {
    path.rfind('/').and_then(|end| path.get(..=end)).unwrap_or_default()
}

/// What `from` writes to import `to`.
fn relative(from: &str, to: &str) -> String {
    let mut here: Vec<&str> = folder_of(from).split_terminator('/').collect();
    let mut there: Vec<&str> = to.split('/').collect();
    while !here.is_empty() && there.len() > 1 && here.first() == there.first() {
        here.remove(0);
        there.remove(0);
    }
    let up = "../".repeat(here.len());
    format!("{up}{}", there.join("/"))
}

/// The word a proposed name starts with, by the role of the place.
fn word_of(sort: Sort, role: &str) -> &'static str {
    match (sort, role) {
        (Sort::Duration, _) => "duration",
        (Sort::TextSize, _) => "text_size",
        (Sort::Colour, "color") => "tint",
        (Sort::Colour, "fill") => "fill",
        (Sort::Colour, "border") => "edge",
        (Sort::Colour, "shadow") => "shade",
        (Sort::Colour, "gradient") => "gradient",
        (Sort::Colour, _) => "colour",
    }
}

/// The role written most often among the places.
fn main_role(value: &Value) -> &str {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    value.places.iter().for_each(|place| *counts.entry(&place.role).or_default() += 1);
    let mut ranked: Vec<(&str, usize)> = counts.into_iter().collect();
    ranked.sort_by_key(|&(role, count)| (Reverse(count), role));
    ranked.first().map_or("", |&(role, _)| role)
}

impl Project<'_> {
    /// The scenes whose files hold a place of the value, the main ones first.
    fn readers(&self, value: &Value) -> Vec<&str> {
        let reads = |files: &[String]| value.places.iter().any(|place| files.contains(&place.path));
        let scenes = self.map.scenes.iter().filter(|scene| reads(&scene.files));
        scenes.filter_map(|scene| self.map.units.get(scene.scene)).map(|unit| unit.path.as_str()).collect()
    }

    fn is_strict(&self, path: &str) -> bool {
        self.files.by_path.get(path).is_some_and(|file| file.is_strict)
    }

    /// Whether a `let` of a scene cannot serve every place of the value.
    fn needs_library(&self, value: &Value) -> bool {
        let is_shared_component = |name: &str, path: &str| {
            self.map.units.iter().any(|unit| {
                unit.name == name
                    && unit.path == path
                    && matches!(unit.kind, UnitKind::Component(Role::Generic { .. } | Role::Shared { .. }))
            })
        };
        self.readers(value).len() > 1
            || value.places.iter().any(|place| {
                self.is_strict(&place.path)
                    || self.map.mounted.contains(&place.path)
                    || place.component.as_deref().is_some_and(|name| is_shared_component(name, &place.path))
            })
    }

    /// The library that already names the most values of `sort`, among those that may be edited.
    fn naming_library(&self, sort: Sort) -> Option<&str> {
        let reached: BTreeSet<&str> = self
            .map
            .scenes
            .iter()
            .filter(|scene| !scene.aside)
            .flat_map(|scene| scene.files.iter().map(String::as_str))
            .collect();
        let libraries =
            self.files.by_path.iter().filter(|(path, file)| {
                reached.contains(*path) && file.is_library && !file.is_generated && !is_aside(path)
            });
        let mut ranked: Vec<(usize, &str)> = libraries
            .map(|(path, file)| (file.named.iter().filter(|named| named.sort == sort).count(), *path))
            .filter(|&(count, _)| count > 0)
            .collect();
        ranked.sort_by_key(|&(count, path)| (Reverse(count), path));
        ranked.first().map(|&(_, path)| path)
    }

    /// The file of values to create, or the one of that name.
    fn theme(&self) -> String {
        let paths = || self.files.by_path.keys().copied().filter(|path| !is_aside(path));
        let existing = paths().find(|path| {
            let name = path.rsplit('/').next().unwrap_or_default();
            name.eq_ignore_ascii_case("theme.plm")
                && self.files.by_path.get(path).is_some_and(|file| file.is_library && !file.is_generated)
        });
        if let Some(path) = existing {
            return path.to_owned();
        }
        let names = paths().filter_map(|path| path.rsplit('/').next());
        let capitals = names.clone().filter(|name| name.starts_with(char::is_uppercase)).count();
        let name = if capitals * 2 > names.count() { "Theme" } else { THEME };
        let inside = paths().map(folder_of).find(|folder| {
            let last = folder.trim_end_matches('/').rsplit('/').next();
            last.is_some_and(|last| last.eq_ignore_ascii_case(THEME))
        });
        // Else beside the scenes: the folder that all of them are in.
        let scenes = self.judgement.scenes.iter().filter(|scene| !scene.aside);
        let common = scenes.map(|scene| folder_of(&scene.path)).reduce(|first, second| {
            let same = first.split_inclusive('/').zip(second.split_inclusive('/'));
            let length = same.take_while(|(one, other)| one == other).map(|(one, _)| one.len()).sum();
            first.get(..length).unwrap_or_default()
        });
        format!("{}{name}.plm", inside.or(common).unwrap_or_default())
    }

    /// A name that no file declares and no other value got.
    fn free_name(&self, value: &Value, taken: &mut BTreeSet<String>) -> String {
        let text = value.text.trim_start_matches('#').replace('.', "_");
        let base = format!("{}_{text}", word_of(value.sort, main_role(value)));
        let base = base.strip_suffix("ms").map_or_else(|| base.clone(), |number| format!("{number}ms"));
        let is_taken = |name: &str| {
            taken.contains(name) || self.files.by_path.values().any(|file| file.declared.contains_key(name))
        };
        let mut name = base.clone();
        let mut number = 1;
        while is_taken(&name) {
            number += 1;
            name = format!("{base}_{number}");
        }
        taken.insert(name.clone());
        name
    }

    /// Where the value goes and under which name.
    fn entry(&self, value: Value, taken: &mut BTreeSet<String>) -> Entry {
        let needs_library = self.needs_library(&value);
        let is_library = |path: &str| self.files.by_path.get(path).is_some_and(|file| file.is_library);
        let library = self.naming_library(value.sort).map(str::to_owned);
        let (destination, moved_from, is_declared) = match &value.named {
            Some(named) if !needs_library || is_library(&named.path) => (named.path.clone(), None, true),
            Some(named) => {
                let origin = format!("{}:{}", named.path, named.line);
                (library.unwrap_or_else(|| self.theme()), Some(origin), false)
            }
            None if needs_library => (library.unwrap_or_else(|| self.theme()), None, false),
            None => {
                let scene = self.readers(&value).first().map(|path| (*path).to_owned()).unwrap_or_default();
                let reached = self
                    .map
                    .scenes
                    .iter()
                    .find(|map| self.map.units.get(map.scene).is_some_and(|unit| unit.path == scene));
                let library = library.filter(|path| reached.is_some_and(|map| map.files.contains(path)));
                (library.unwrap_or(scene), None, false)
            }
        };
        let name = value.named.as_ref().map_or_else(|| self.free_name(&value, taken), |named| named.name.clone());
        // `colors:` of particles is the same role as `color:`.
        let role = |role: &str| if role == "colors" { "color".to_owned() } else { role.to_owned() };
        let mut roles: Vec<String> = value.places.iter().map(|place| role(&place.role)).collect();
        roles.sort();
        roles.dedup();
        if roles.len() < 2 {
            roles.clear();
        }
        Entry { value, name, destination, moved_from, is_declared, roles }
    }

    /// The files that have to import `target`, a library, and the path each one writes.
    fn importers(&self, target: &str, entries: &[Entry]) -> Vec<(String, String)> {
        let mut files: BTreeSet<&str> = BTreeSet::new();
        for entry in entries.iter().filter(|entry| entry.destination == target) {
            files.extend(self.readers(&entry.value));
            // A part reads the names of the file that includes it: a library and a mounted file do not.
            let own = entry.value.places.iter().map(|place| place.path.as_str()).filter(|path| {
                self.map.mounted.contains(*path) || self.files.by_path.get(path).is_some_and(|file| file.is_library)
            });
            files.extend(own);
        }
        files.remove(target);
        // A file that already joins it has nothing to add.
        files.retain(|file| {
            !self.files.by_path.get(file).is_some_and(|found| found.joins.contains(&relative(file, target)))
        });
        files.into_iter().map(|file| (file.to_owned(), relative(file, target))).collect()
    }

    fn instruction(&self) -> Option<Instruction> {
        if !matches!(self.judgement.answer, Answer::Bypassed | Answer::Absent) {
            return None;
        }
        let mut sorts = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        for report in &self.judgement.sorts {
            if matches!(report.answer, Answer::Bypassed | Answer::Absent) {
                sorts.push(report.sort);
                values.extend(report.common.iter().cloned());
            }
        }
        values.sort_by(|first, second| {
            let counts = second.places.len().cmp(&first.places.len());
            counts.then_with(|| (first.sort, &first.text).cmp(&(second.sort, &second.text)))
        });
        let more = values.len().saturating_sub(CITED);
        values.truncate(CITED);
        let mut taken = BTreeSet::new();
        let entries: Vec<Entry> = values.into_iter().map(|value| self.entry(value, &mut taken)).collect();
        let paths: BTreeSet<&str> = entries.iter().map(|entry| entry.destination.as_str()).collect();
        let targets: Vec<Target> = paths
            .into_iter()
            .map(|path| {
                let file = self.files.by_path.get(path);
                let is_library = file.is_none_or(|file| file.is_library);
                let importers = if is_library { self.importers(path, &entries) } else { Vec::new() };
                Target { path: path.to_owned(), is_new: file.is_none(), is_library, importers }
            })
            .collect();
        let places = || entries.iter().flat_map(|entry| &entry.value.places);
        let scenes: BTreeSet<&str> = entries.iter().flat_map(|entry| self.readers(&entry.value)).collect();
        Some(Instruction {
            sorts,
            more,
            scenes: scenes.into_iter().map(str::to_owned).collect(),
            has_strict: places().any(|place| self.is_strict(&place.path)),
            has_mounted: places().any(|place| self.map.mounted.contains(&place.path)),
            targets,
            entries,
        })
    }
}

/// The judgement of the values of a project and, when something is to be done, the first step.
#[must_use]
pub fn advice(sources: &[Source<'_>], map: &Construction) -> (Judgement, Option<Instruction>) {
    let files = Files::new(sources, map);
    let judgement = judgement(&files, map);
    let project = Project { files, map, judgement: &judgement };
    let instruction = project.instruction();
    (judgement, instruction)
}
