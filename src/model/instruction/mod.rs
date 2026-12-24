//! What to do for the common values: which files to create or complete, which values to name, and
//! where. Data only: the words are written by the view. Only the first step is told.

mod destination;

use crate::model::rule::Source;
use crate::model::structure::Construction;
use crate::model::values::{Answer, Files, Judgement, Local, Sort, Value, judgement};
use destination::Placement;
use std::collections::{BTreeMap, BTreeSet};

/// How many values an instruction cites.
pub const CITED: usize = 10;

/// How many names of the project are cited as examples of their form.
const KNOWN_NAMES: usize = 3;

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
    /// Whether the name repeats the value until someone names it after its role.
    pub is_provisional: bool,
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
    /// The scenes to check: those that read a value, and those that reach a file of the step.
    pub scenes: Vec<String>,
    /// The scenes to film: those that read a value.
    pub filmed: Vec<String>,
    /// Whether some file involved is a `strict` library.
    pub has_strict: bool,
    /// Whether some file involved is brought by `mount`.
    pub has_mounted: bool,
    /// The local declarations to delete.
    pub duplicates: Vec<Local>,
    /// Names the project already uses, as examples of their form.
    pub known_names: Vec<String>,
    /// The files of the step that a scene to check reads too, with those scenes.
    pub unchecked: Vec<(String, Vec<String>)>,
    /// The files set aside that write cited values too, with how many places: they are not changed.
    pub left_aside: Vec<(String, usize)>,
}

impl Placement<'_> {
    /// The names the project gives, those of libraries first.
    fn known_names(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for in_library in [true, false] {
            let files = self.files.by_path.values().filter(|file| file.is_library == in_library && !file.is_generated);
            for named in files.flat_map(|file| &file.named) {
                if found.len() < KNOWN_NAMES && !found.contains(&named.name) {
                    found.push(named.name.clone());
                }
            }
        }
        found
    }

    /// The scenes, set aside or not, that reach a file of `touched`.
    fn reaching(&self, touched: &BTreeSet<&str>) -> impl Iterator<Item = &str> {
        let scenes =
            self.map.scenes.iter().filter(|scene| scene.files.iter().any(|file| touched.contains(file.as_str())));
        scenes.filter_map(|scene| self.path_of(scene.scene))
    }

    /// The files of `touched` that a scene to check reaches too.
    fn unchecked(&self, touched: &BTreeSet<&str>) -> Vec<(String, Vec<String>)> {
        let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for scene in self.judgement.scenes.iter().filter(|scene| scene.is_to_check()) {
            let map = self.map.scenes.iter().find(|map| self.path_of(map.scene) == Some(scene.path.as_str()));
            let files = map.into_iter().flat_map(|map| &map.files);
            for file in files.filter(|file| touched.contains(file.as_str())) {
                found.entry(file).or_default().push(scene.path.clone());
            }
        }
        found.into_iter().map(|(file, scenes)| (file.to_owned(), scenes)).collect()
    }

    /// The files that only scenes set aside reach and that write a value of `entries`.
    fn left_aside(&self, entries: &[Entry]) -> Vec<(String, usize)> {
        let files = |aside: bool| {
            let scenes = self.map.scenes.iter().filter(move |scene| scene.aside == aside);
            scenes.flat_map(|scene| scene.files.iter()).collect::<BTreeSet<&String>>()
        };
        let main = files(false);
        let cited: BTreeSet<(Sort, &str)> =
            entries.iter().map(|entry| (entry.value.sort, entry.value.text.as_str())).collect();
        let found = files(true).into_iter().filter(|file| !main.contains(file)).map(|file| {
            let written = self.files.written_values(std::slice::from_ref(file));
            let count = written.iter().filter(|(sort, text)| cited.contains(&(*sort, text.as_str()))).count();
            (file.clone(), count)
        });
        found.filter(|&(_, count)| count > 0).collect()
    }

    /// The common values of the sorts that are to be named.
    fn wanted(&self) -> (Vec<Sort>, Vec<Value>) {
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
        (sorts, values)
    }

    fn instruction(&self) -> Option<Instruction> {
        let (sorts, values) = self.wanted();
        let duplicates = self.judgement.shadows.duplicates.clone();
        if sorts.is_empty() && duplicates.is_empty() {
            return None;
        }
        let more = values.len().saturating_sub(CITED);
        let mut taken = BTreeSet::new();
        let mut entries: Vec<Entry> = values.into_iter().map(|value| self.entry(value, &mut taken)).collect();
        // Every destination is decided before the list is cut: a sort is not scattered by a value
        // that is not cited.
        self.gather(&mut entries);
        entries.truncate(CITED);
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
        let mut scenes: BTreeSet<&str> = entries.iter().flat_map(|entry| self.readers(&entry.value)).collect();
        scenes.extend(duplicates.iter().flat_map(|local| self.scenes_reading(&local.path)));
        let mut touched: BTreeSet<&str> = places().map(|place| place.path.as_str()).collect();
        touched.extend(duplicates.iter().map(|local| local.path.as_str()));
        touched.extend(targets.iter().map(|target| target.path.as_str()));
        touched.extend(targets.iter().flat_map(|target| target.importers.iter().map(|(file, _)| file.as_str())));
        let mut checked = scenes.clone();
        checked.extend(self.reaching(&touched));
        Some(Instruction {
            sorts,
            more,
            scenes: checked.into_iter().map(str::to_owned).collect(),
            filmed: scenes.into_iter().map(str::to_owned).collect(),
            has_strict: places().any(|place| self.is_strict(&place.path)),
            has_mounted: places().any(|place| self.map.mounted.contains(&place.path)),
            known_names: self.known_names(),
            unchecked: self.unchecked(&touched),
            left_aside: self.left_aside(&entries),
            duplicates,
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
    let project = Placement { files, map, judgement: &judgement };
    let instruction = project.instruction();
    (judgement, instruction)
}
