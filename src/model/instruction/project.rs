//! What both steps need to know of the project: folders, who sees what and who has to import it.

use crate::core::path::parent_folder;
use crate::model::files::Files;
use crate::model::structure::{Construction, is_aside};
use crate::model::values::{Judgement, Value};
use std::collections::{BTreeMap, BTreeSet};

/// What is known of the project while a step gets its destinations.
pub(super) struct Placement<'files> {
    pub files: Files<'files>,
    pub map: &'files Construction,
    pub judgement: &'files Judgement,
    /// The files of each group of scenes (`Construction::groups`).
    pub groups: Vec<BTreeSet<&'files str>>,
}

/// `word`, with a capital when most of `names` start with one.
fn cased_like<'name>(word: &str, names: impl Iterator<Item = &'name str> + Clone) -> String {
    let capitals = names.clone().filter(|name| name.starts_with(char::is_uppercase)).count();
    let mut letters = word.chars();
    match letters.next() {
        Some(first) if capitals * 2 > names.count() => first.to_uppercase().chain(letters).collect(),
        _ => word.to_owned(),
    }
}

/// The folder of `path`, with its last `/`; empty at the root.
pub(super) fn folder_of(path: &str) -> &str {
    path.rfind('/').and_then(|end| path.get(..=end)).unwrap_or_default()
}

/// `stem` then `suffix`, else `stem_2`, `stem_3`… before `suffix`: the first that `accepts` takes.
pub(super) fn first_free(stem: &str, suffix: &str, mut accepts: impl FnMut(&str) -> bool) -> String {
    let mut found = format!("{stem}{suffix}");
    let mut number = 1;
    while !accepts(&found) {
        number += 1;
        found = format!("{stem}_{number}{suffix}");
    }
    found
}

/// What `from` writes to import `to`.
pub(super) fn relative(from: &str, to: &str) -> String {
    let mut here: Vec<&str> = folder_of(from).split_terminator('/').collect();
    let mut there: Vec<&str> = to.split('/').collect();
    while !here.is_empty() && there.len() > 1 && here.first() == there.first() {
        here.remove(0);
        there.remove(0);
    }
    let up = "../".repeat(here.len());
    format!("{up}{}", there.join("/"))
}

/// The folder that all of `paths` are in.
pub(super) fn common_folder<'path>(paths: impl Iterator<Item = &'path str>) -> Option<&'path str> {
    paths.map(folder_of).reduce(|first, second| {
        let same = first.split_inclusive('/').zip(second.split_inclusive('/'));
        let length = same.take_while(|(one, other)| one == other).map(|(one, _)| one.len()).sum();
        first.get(..length).unwrap_or_default()
    })
}

impl Placement<'_> {
    /// The path of the unit numbered `unit`.
    pub(super) fn path_of(&self, unit: usize) -> Option<&str> {
        self.map.units.get(unit).map(|unit| unit.path.as_str())
    }

    /// The scenes that reach `path`, the main ones first.
    pub(super) fn scenes_reading(&self, path: &str) -> Vec<&str> {
        let scenes = self.map.scenes.iter().filter(|scene| scene.files.iter().any(|file| file == path));
        scenes.filter_map(|scene| self.path_of(scene.scene)).collect()
    }

    /// The scenes whose files hold a place of the value, the main ones first.
    pub(super) fn readers(&self, value: &Value) -> Vec<&str> {
        let reads = |files: &[String]| value.places.iter().any(|place| files.contains(&place.path));
        let scenes = self.map.scenes.iter().filter(|scene| reads(&scene.files));
        scenes.filter_map(|scene| self.path_of(scene.scene)).collect()
    }

    /// Whether some scenes share no file with the others: nothing then links their groups.
    pub(super) fn is_split(&self) -> bool {
        self.groups.len() > 1
    }

    /// The group whose scenes reach `path`.
    pub(super) fn group_of(&self, path: &str) -> Option<usize> {
        self.groups.iter().position(|files| files.contains(path))
    }

    /// The scenes set aside that reach files of both groups.
    pub(super) fn aside_reading_both(&self, one: Option<usize>, other: Option<usize>) -> impl Iterator<Item = &str> {
        let reaches = move |files: &[String], group| files.iter().any(|file| self.group_of(file) == group);
        let aside = self.map.scenes.iter().filter(|scene| scene.aside);
        let both = aside.filter(move |scene| reaches(&scene.files, one) && reaches(&scene.files, other));
        both.filter_map(|scene| self.path_of(scene.scene))
    }

    /// Whether some file reads names of both groups: they are one, or a scene set aside reaches both.
    pub(super) fn is_read_together(&self, one: Option<usize>, other: Option<usize>) -> bool {
        one == other || self.aside_reading_both(one, other).next().is_some()
    }

    /// Whether a step may complete `path` for `group`: when the project has several groups, only a
    /// file that the group reaches already.
    pub(super) fn is_of_group(&self, path: &str, group: Option<usize>) -> bool {
        !self.is_split() || self.group_of(path) == group
    }

    /// The folder that all the files of `group` are in.
    pub(super) fn folder_of_group(&self, group: Option<usize>) -> &str {
        let files = group.and_then(|one| self.groups.get(one)).into_iter().flatten().copied();
        common_folder(files).unwrap_or_default()
    }

    pub(super) fn is_strict(&self, path: &str) -> bool {
        self.files.by_path.get(path).is_some_and(|file| file.is_strict)
    }

    pub(super) fn is_library(&self, path: &str) -> bool {
        self.files.by_path.get(path).is_some_and(|file| file.is_library)
    }

    /// The files of the scene of file `scene`.
    pub(super) fn files_of(&self, scene: &str) -> &[String] {
        let map = self.map.scenes.iter().find(|map| self.path_of(map.scene) == Some(scene));
        map.map_or(&[], |map| map.files.as_slice())
    }

    /// Whether `file` sees the names of `target` in every scene that reads it.
    pub(super) fn sees(&self, file: &str, target: &str) -> bool {
        let scenes = self.scenes_reading(file);
        if scenes.is_empty() {
            return self.files.sees(file, &[]).contains(&target);
        }
        scenes.into_iter().all(|scene| self.files.sees(file, self.files_of(scene)).contains(&target))
    }

    /// A file that a step may change: neither generated nor set aside.
    pub(super) fn is_editable(&self, path: &str) -> bool {
        !is_aside(path) && self.files.by_path.get(path).is_some_and(|file| !file.is_generated)
    }

    /// A library that a step may change.
    pub(super) fn is_editable_library(&self, path: &str) -> bool {
        self.is_editable(path) && self.is_library(path)
    }

    pub(super) fn is_new(&self, path: &str) -> bool {
        !self.files.by_path.contains_key(path)
    }

    /// `word`, with a capital when most files of the project start with one.
    pub(super) fn cased(&self, word: &str) -> String {
        cased_like(word, self.files.by_path.keys().filter_map(|path| path.rsplit('/').next()))
    }

    /// The name of a new folder: `word`, with a capital when most folders of the project start with one. Without
    /// any folder, the files tell.
    pub(super) fn cased_folder(&self, word: &str) -> String {
        let folders: BTreeSet<&str> = self.files.by_path.keys().map(|path| parent_folder(path)).collect();
        let names = folders.iter().flat_map(|folder| folder.split('/')).filter(|name| !name.is_empty());
        let names: BTreeSet<&str> = names.collect();
        if names.is_empty() { self.cased(word) } else { cased_like(word, names.iter().copied()) }
    }

    /// Whether some file of `places` that does not see `library` is imported by it.
    pub(super) fn circle<'path>(&self, library: &str, places: impl Iterator<Item = &'path str>) -> bool {
        let imported = self.files.reached_by(library);
        places.into_iter().any(|path| path != library && imported.contains(&path) && !self.sees(path, library))
    }

    /// The files of `needing` that have to import `target`, with the path each one writes.
    pub(super) fn importing(&self, target: &str, mut needing: BTreeSet<&str>) -> Vec<(String, String)> {
        needing.remove(target);
        // A file that already sees it has nothing to add.
        needing.retain(|file| !self.sees(file, target));
        needing.into_iter().map(|file| (file.to_owned(), relative(file, target))).collect()
    }

    /// The files of `touched` that a scene of `open`, which is to check, reaches too.
    pub(super) fn unchecked(&self, touched: &BTreeSet<&str>, open: &[&str]) -> Vec<(String, Vec<String>)> {
        let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for &scene in open {
            let files = self.files_of(scene).iter();
            for file in files.filter(|file| touched.contains(file.as_str())) {
                found.entry(file).or_default().push(scene.to_owned());
            }
        }
        found.into_iter().map(|(file, scenes)| (file.to_owned(), scenes)).collect()
    }
}
