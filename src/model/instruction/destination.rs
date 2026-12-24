//! Where each value goes, under which name, and who has to import it.

use super::Entry;
use crate::model::structure::{Construction, Role, UnitKind, is_aside};
use crate::model::values::{Files, Judgement, Name, Sort, Value, shown};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The name of the file of values when the project has none.
const THEME: &str = "theme";

/// What is known of the project while the values get a place.
pub(super) struct Placement<'files> {
    pub files: Files<'files>,
    pub map: &'files Construction,
    pub judgement: &'files Judgement,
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

    pub(super) fn is_strict(&self, path: &str) -> bool {
        self.files.by_path.get(path).is_some_and(|file| file.is_strict)
    }

    fn is_library(&self, path: &str) -> bool {
        self.files.by_path.get(path).is_some_and(|file| file.is_library)
    }

    /// Whether a `let` of one file cannot serve every place of the value.
    fn needs_library(&self, value: &Value) -> bool {
        let is_shared_component = |name: &str, path: &str| {
            self.map.units.iter().any(|unit| {
                unit.name == name
                    && unit.path == path
                    && matches!(unit.kind, UnitKind::Component(Role::Generic { .. } | Role::Shared { .. }))
            })
        };
        // A place in a library only takes a name of a library: one `let` there serves it alone.
        let in_libraries: BTreeSet<&str> =
            value.places.iter().map(|place| place.path.as_str()).filter(|path| self.is_library(path)).collect();
        let is_mixed = !in_libraries.is_empty()
            && (in_libraries.len() > 1 || value.places.iter().any(|place| !self.is_library(&place.path)));
        is_mixed
            || self.readers(value).len() > 1
            || value.places.iter().any(|place| {
                self.is_strict(&place.path)
                    || self.map.mounted.contains(&place.path)
                    || place.component.as_deref().is_some_and(|name| is_shared_component(name, &place.path))
            })
    }

    /// The files that the main scenes reach.
    fn reached(&self) -> BTreeSet<&str> {
        let scenes = self.map.scenes.iter().filter(|scene| !scene.aside);
        scenes.flat_map(|scene| scene.files.iter().map(String::as_str)).collect()
    }

    /// The files of the scene of file `scene`.
    fn files_of(&self, scene: &str) -> &[String] {
        let map = self.map.scenes.iter().find(|map| self.path_of(map.scene) == Some(scene));
        map.map_or(&[], |map| map.files.as_slice())
    }

    /// Whether `file` sees the names of `target` in every scene that reads it.
    fn sees(&self, file: &str, target: &str) -> bool {
        let scenes = self.scenes_reading(file);
        if scenes.is_empty() {
            return self.files.sees(file, &[]).contains(&target);
        }
        scenes.into_iter().all(|scene| self.files.sees(file, self.files_of(scene)).contains(&target))
    }

    /// The libraries that values of `sort` already have, the best first: one that the scenes
    /// reading `value` see, then the one that names the most such values; among those that may be
    /// edited.
    fn naming_libraries(&self, value: &Value) -> Vec<&str> {
        let reached = self.reached();
        let readers = self.readers(value);
        let libraries =
            self.files.by_path.iter().filter(|(path, file)| {
                reached.contains(*path) && file.is_library && !file.is_generated && !is_aside(path)
            });
        let mut ranked: Vec<(usize, usize, &str)> = libraries
            .map(|(path, file)| {
                let count = file.named.iter().filter(|named| named.sort == value.sort).count();
                let seeing = readers.iter().filter(|scene| self.sees(scene, path)).count();
                (seeing, count, *path)
            })
            .filter(|&(_, count, _)| count > 0)
            .collect();
        ranked.sort_by_key(|&(seeing, count, path)| (Reverse(seeing), Reverse(count), path));
        ranked.into_iter().map(|(_, _, path)| path).collect()
    }

    /// Whether some place of `value` that does not see `library` is imported by it.
    fn is_a_circle(&self, library: &str, value: &Value) -> bool {
        let imported = self.files.reached_by(library);
        value.places.iter().any(|place| {
            place.path != library && imported.contains(&place.path.as_str()) && !self.sees(&place.path, library)
        })
    }

    /// The names that exist for `value` in the scenes that read it, the best first: one that every
    /// place sees, of a library, declared in the file of a place.
    fn candidates(&self, value: &Value) -> Vec<Name> {
        let all_in_libraries = value.places.iter().all(|place| self.is_library(&place.path));
        let mut found: Vec<Name> = Vec::new();
        for scene in self.readers(value) {
            for ((sort, key), name) in self.files.every_name(self.files_of(scene), scene) {
                let is_it = sort == value.sort && shown(sort, key) == value.text;
                let is_known = found.iter().any(|one| one.path == name.path && one.line == name.line);
                if is_it && !is_known && (!name.is_overridden || all_in_libraries) {
                    found.push(name);
                }
            }
        }
        found.sort_by_cached_key(|name| {
            let blind = value.places.iter().filter(|place| !self.sees(&place.path, &name.path)).count();
            let is_own = value.places.iter().any(|place| place.path == name.path);
            (blind > 0, !name.in_library, !is_own, blind, name.path.clone(), name.line)
        });
        found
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
        // Else beside the library that names the most values.
        let reached: BTreeSet<&str> = self.reached();
        let mut libraries: Vec<_> = paths()
            .filter(|path| reached.contains(path))
            .filter_map(|path| {
                let file = self.files.by_path.get(path).filter(|file| file.is_library && !file.is_generated)?;
                (!file.named.is_empty()).then_some((Reverse(file.named.len()), path))
            })
            .collect();
        libraries.sort();
        let beside = libraries.first().map(|&(_, path)| folder_of(path));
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
        format!("{}{name}.plm", beside.or(inside).or(common).unwrap_or_default())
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

    /// The library that a value goes to: one that names such values, else the theme, else a new
    /// file that imports nothing. Never one that imports a file that would then have to import it.
    fn library_for(&self, value: &Value) -> String {
        if let Some(path) = self.naming_libraries(value).into_iter().find(|path| !self.is_a_circle(path, value)) {
            return path.to_owned();
        }
        let theme = self.theme();
        if !self.is_a_circle(&theme, value) {
            return theme;
        }
        let stem = theme.strip_suffix(".plm").unwrap_or(&theme);
        let mut number = 2;
        let mut path = format!("{stem}_{number}.plm");
        while !self.is_new(&path) {
            number += 1;
            path = format!("{stem}_{number}.plm");
        }
        path
    }

    /// The file that the `let` of a value without a name belongs to, when one file is enough.
    fn home_of(&self, value: &Value) -> String {
        let library = self.naming_libraries(value).first().copied();
        if let Some(own) = value.places.iter().map(|place| place.path.as_str()).find(|path| self.is_library(path)) {
            return library.filter(|path| self.sees(own, path)).unwrap_or(own).to_owned();
        }
        let scene = self.readers(value).first().copied().unwrap_or_default();
        let library = library.filter(|path| self.files_of(scene).iter().any(|file| file == path));
        library.unwrap_or(scene).to_owned()
    }

    /// Where the value goes and under which name.
    pub(super) fn entry(&self, mut value: Value, taken: &mut BTreeSet<String>) -> Entry {
        let needs_library = self.needs_library(&value);
        let candidates = self.candidates(&value);
        // A name of a library that a place would have to import in a circle is passed over.
        let usable = candidates.iter().find(|name| !name.in_library || !self.is_a_circle(&name.path, &value));
        value.named = usable.or_else(|| candidates.first()).cloned();
        let is_reachable = usable.is_some();
        let (destination, moved_from, is_declared) = match &value.named {
            Some(named) if is_reachable && (named.in_library || !needs_library && !self.holds_library(&value)) => {
                (named.path.clone(), None, true)
            }
            Some(named) => {
                let origin = format!("{}:{}", named.path, named.line);
                let home = if needs_library { self.library_for(&value) } else { self.home_of(&value) };
                (home, Some(origin), false)
            }
            None if needs_library => (self.library_for(&value), None, false),
            None => (self.home_of(&value), None, false),
        };
        let is_provisional = value.named.is_none();
        let name = value.named.as_ref().map_or_else(|| self.free_name(&value, taken), |named| named.name.clone());
        Entry { value, name, destination, moved_from, is_declared, is_provisional }
    }

    fn holds_library(&self, value: &Value) -> bool {
        value.places.iter().any(|place| self.is_library(&place.path))
    }

    /// Keeps a sort of values of a scene together: once one of them goes to a library, the others
    /// that the scene reads go there too.
    pub(super) fn gather(&self, entries: &mut [Entry]) {
        let shared: Vec<(Sort, String, Vec<String>)> = entries
            .iter()
            .filter(|entry| self.is_library(&entry.destination) || self.is_new(&entry.destination))
            .map(|entry| {
                let readers = self.readers(&entry.value).into_iter().map(str::to_owned).collect();
                (entry.value.sort, entry.destination.clone(), readers)
            })
            .collect();
        for entry in entries {
            if self.is_library(&entry.destination) || self.is_new(&entry.destination) {
                continue;
            }
            let readers = self.readers(&entry.value);
            let library = shared.iter().find(|(sort, _, scenes)| {
                *sort == entry.value.sort && scenes.iter().any(|scene| readers.contains(&scene.as_str()))
            });
            let Some((_, library, _)) = library else { continue };
            if entry.is_declared {
                entry.moved_from = entry.value.named.as_ref().map(|named| format!("{}:{}", named.path, named.line));
                entry.is_declared = false;
            }
            entry.destination.clone_from(library);
        }
    }

    fn is_new(&self, path: &str) -> bool {
        !self.files.by_path.contains_key(path)
    }

    /// The files that have to import `target`, a library, and the path each one writes.
    pub(super) fn importers(&self, target: &str, entries: &[Entry]) -> Vec<(String, String)> {
        let mut files: BTreeSet<&str> = BTreeSet::new();
        for entry in entries.iter().filter(|entry| entry.destination == target) {
            files.extend(self.readers(&entry.value));
            // A part reads the names of the file that includes it: a library and a mounted file do not.
            let own = entry.value.places.iter().map(|place| place.path.as_str()).filter(|path| {
                self.map.mounted.contains(*path) || self.files.by_path.get(path).is_some_and(|file| file.is_library)
            });
            files.extend(own);
            // The file a `let` leaves may read its name elsewhere.
            let origin = entry.moved_from.as_deref().and_then(|origin| origin.rsplit_once(':'));
            files.extend(origin.map(|(path, _)| path));
        }
        files.remove(target);
        // A file that already sees it has nothing to add.
        files.retain(|file| !self.sees(file, target));
        files.into_iter().map(|file| (file.to_owned(), relative(file, target))).collect()
    }
}
