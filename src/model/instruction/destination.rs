//! Where each value goes, under which name, and who has to import it.

use super::project::{Placement, common_folder, first_free};
use crate::core::path::folder_of;
use crate::model::folders::{default_name, is_folder_named};
use crate::model::structure::{Role, UnitKind, is_aside};
use crate::model::values::{Name, Sort, Value, name_rank, shown};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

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

/// A name that a step moves to a file, while a scene set aside would get it from another `let` too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SameName {
    /// The name of the project.
    pub name: String,
    /// The name proposed for the second `let`, one that moves.
    pub other_name: String,
    /// For each of the two: the file of the `let` once the step is done, and the `let` it comes
    /// from when it moves. Only the first may be in place already.
    pub files: [(String, Option<String>); 2],
    /// Whether the first `let` is the own one of a scene set aside, which is then the first file.
    pub is_scene_own: bool,
    /// The scenes set aside that would get the name twice.
    pub scenes: Vec<String>,
}

/// What the values placed so far keep for their group of scenes.
#[derive(Default)]
pub(super) struct Taken {
    /// The names proposed.
    names: BTreeMap<Option<usize>, BTreeSet<String>>,
    /// The new libraries of values.
    libraries: BTreeMap<String, usize>,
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

    /// The group of the places of a value: a value of several groups is split before.
    fn group_of_value(&self, value: &Value) -> Option<usize> {
        value.places.first().and_then(|place| self.group_of(&place.path))
    }

    /// The libraries that values of `sort` already have, the best first: one that the scenes
    /// reading `value` see, then the one that names the most such values; among those that may be
    /// edited.
    fn naming_libraries(&self, value: &Value) -> Vec<&str> {
        let reached = self.reached();
        let readers = self.readers(value);
        let group = self.group_of_value(value);
        let libraries = self.files.by_path.iter().filter(|(path, _)| {
            reached.contains(*path) && self.is_of_group(path, group) && self.is_editable_library(path)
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
        self.circle(library, value.places.iter().map(|place| place.path.as_str()))
    }

    /// The names that exist for `value` in the scenes that read it, the best ranked first.
    fn candidates(&self, value: &Value) -> Vec<Name> {
        let all_in_libraries = value.places.iter().all(|place| self.is_library(&place.path));
        let mut found: Vec<Name> = Vec::new();
        for scene in self.readers(value) {
            for ((sort, key), name) in self.files.every_name(self.files_of(scene), scene) {
                let is_it = sort == value.sort && shown(sort, key) == value.text;
                let is_known = found.iter().any(|one| one.path == name.path && one.line == name.line);
                let is_here = self.is_of_group(&name.path, self.group_of_value(value));
                if is_it && is_here && !is_known && (!name.is_overridden || all_in_libraries) {
                    found.push(name);
                }
            }
        }
        let places: Vec<&str> = value.places.iter().map(|place| place.path.as_str()).collect();
        found
            .sort_by_cached_key(|name| name_rank(name, places.iter().all(|path| self.sees(path, &name.path)), &places));
        found
    }

    /// Whether the new library `path` is free for `group`.
    fn is_free(&self, path: &str, group: Option<usize>, taken: &Taken) -> bool {
        self.is_new(path) && taken.libraries.get(path).is_none_or(|one| Some(*one) == group)
    }

    /// Keeps the new library `path` for `group`.
    fn claim(&self, path: &str, group: Option<usize>, taken: &mut Taken) {
        if let Some(group) = group.filter(|_| self.is_new(path)) {
            taken.libraries.insert(path.to_owned(), group);
        }
    }

    /// The file of values to create, or the one of that name, for `group`.
    fn theme(&self, group: Option<usize>, taken: &Taken) -> String {
        let paths =
            || self.files.by_path.keys().copied().filter(move |path| !is_aside(path) && self.is_of_group(path, group));
        let file_name = format!("{}.plm", default_name::THEME);
        let existing = paths().find(|path| {
            let name = path.rsplit('/').next().unwrap_or_default();
            name.eq_ignore_ascii_case(&file_name) && self.is_editable_library(path)
        });
        if let Some(path) = existing {
            return path.to_owned();
        }
        // Else beside the library that names the most values.
        let reached: BTreeSet<&str> = self.reached().into_iter().filter(|path| self.is_of_group(path, group)).collect();
        let mut libraries: Vec<_> = paths()
            .filter(|path| reached.contains(path) && self.is_editable_library(path))
            .filter_map(|path| {
                let file = self.files.by_path.get(path)?;
                (!file.named.is_empty()).then_some((Reverse(file.named.len()), path))
            })
            .collect();
        libraries.sort();
        let beside = libraries.first().map(|&(_, path)| folder_of(path));
        let name = self.cased(default_name::THEME);
        let inside = paths().map(folder_of).find(|folder| is_folder_named(folder, default_name::THEME));
        // Else beside the scenes: the folder that all of them are in.
        let scenes = self.judgement.scenes.iter().filter(|scene| !scene.aside);
        let common = common_folder(scenes.map(|scene| scene.path.as_str()));
        // Scenes that share no file with the others keep their values in the folder of their group.
        let common = if self.is_split() { Some(self.folder_of_group(group)) } else { common };
        let theme = format!("{}{name}.plm", beside.or(inside).or(common).unwrap_or_default());
        if !self.is_split() {
            return theme;
        }
        first_free(theme.trim_end_matches(".plm"), ".plm", |path| self.is_free(path, group, taken))
    }

    /// A name that no file declares and no other value got.
    fn free_name(&self, value: &Value, taken: &mut Taken) -> String {
        let group = self.group_of_value(value);
        let text = value.text.trim_start_matches('#').replace('.', "_");
        let base = format!("{}_{text}", word_of(value.sort, main_role(value)));
        let base = base.strip_suffix("ms").map_or_else(|| base.clone(), |number| format!("{number}ms"));
        self.unused_name(&base, group, taken)
    }

    /// `base`, `base_2`, `base_3`…: the first that `group` can take.
    fn unused_name(&self, base: &str, group: Option<usize>, taken: &mut Taken) -> String {
        let groups = std::iter::once(None).chain((0..self.groups.len()).map(Some));
        let together: BTreeSet<Option<usize>> = groups.filter(|one| self.is_read_together(group, *one)).collect();
        let is_taken = |name: &str| {
            let mut proposed = taken.names.iter().filter(|(of, _)| together.contains(of));
            let is_apart = |path: &str| self.group_of(path).is_some_and(|one| !together.contains(&Some(one)));
            let mut files = self.files.by_path.iter().filter(|(path, _)| !is_apart(path));
            proposed.any(|(_, names)| names.contains(name)) || files.any(|(_, file)| file.declared.contains_key(name))
        };
        let name = first_free(base, "", |name| !is_taken(name));
        taken.names.entry(group).or_default().insert(name.clone());
        name
    }

    /// The names moved to a file that a scene set aside would get twice: from another `let` moved
    /// for another group, from one already in a library of another group, or from its own `let` of
    /// another value. A name chosen by the project is not changed here: the instruction asks, with
    /// another name for the one that moves.
    pub(super) fn same_names(&self, entries: &[Entry], targets: &[Target], taken: &mut Taken) -> Vec<SameName> {
        let gets = |scene: &str, destination: &str| {
            let target = targets.iter().find(|target| target.path == destination);
            self.files_of(scene).iter().any(|file| {
                file == destination || target.is_some_and(|target| target.importers.iter().any(|(one, _)| one == file))
            })
        };
        let moved_away: BTreeSet<(&str, &str)> = entries
            .iter()
            .filter_map(|entry| Some((entry.moved_from.as_deref()?.rsplit_once(':')?.0, entry.name.as_str())))
            .collect();
        let mut kept: Vec<&Entry> = Vec::new();
        let mut found = Vec::new();
        for entry in entries.iter().filter(|entry| entry.moved_from.is_some()) {
            let group = self.group_of_value(&entry.value);
            let both = |other: Option<usize>, destination: &str| -> Vec<String> {
                let scenes = self.aside_reading_both(other, group);
                let twice = scenes.filter(|scene| gets(scene, destination) && gets(scene, &entry.destination));
                twice.map(str::to_owned).collect()
            };
            let moved = kept.iter().find_map(|first| {
                let other = self.group_of_value(&first.value);
                if first.name != entry.name || other == group {
                    return None;
                }
                let scenes = both(other, &first.destination);
                (!scenes.is_empty()).then(|| (first.destination.clone(), first.moved_from.clone(), false, scenes))
            });
            let in_library = || {
                self.files.by_path.iter().find_map(|(&path, file)| {
                    let other = self.group_of(path);
                    let is_in_place = file.is_library
                        && file.declared.contains_key(&entry.name)
                        && !moved_away.contains(&(path, entry.name.as_str()));
                    if !is_in_place || other.is_none() || other == group {
                        return None;
                    }
                    let scenes = both(other, path);
                    (!scenes.is_empty()).then(|| (path.to_owned(), None, false, scenes))
                })
            };
            // The engine puts imports before the scene, whose own `let` then replaces theirs
            // (pleamar, `src/language/mod.rs:887` and `src/language/compiler.rs:5039`).
            let in_scene = || {
                let value = Some((entry.value.sort, entry.value.key));
                let aside = self.map.scenes.iter().filter(|scene| scene.aside);
                aside.filter_map(|scene| self.path_of(scene.scene)).find_map(|scene| {
                    let own = self.files.by_path.get(scene)?.declared.get(&entry.name)?;
                    let is_changed = *own != value && gets(scene, &entry.destination);
                    is_changed.then(|| (scene.to_owned(), None, true, vec![scene.to_owned()]))
                })
            };
            let Some((destination, moved_from, is_scene_own, scenes)) = moved.or_else(in_library).or_else(in_scene)
            else {
                kept.push(entry);
                continue;
            };
            found.push(SameName {
                name: entry.name.clone(),
                other_name: self.unused_name(&entry.name, group, taken),
                files: [(destination, moved_from), (entry.destination.clone(), entry.moved_from.clone())],
                is_scene_own,
                scenes,
            });
        }
        found
    }

    /// The library that a value goes to: one that names such values, else the theme, else a new
    /// file that imports nothing. Never one that imports a file that would then have to import it.
    fn library_for(&self, value: &Value, taken: &mut Taken) -> String {
        if let Some(path) = self.naming_libraries(value).into_iter().find(|path| !self.is_a_circle(path, value)) {
            return path.to_owned();
        }
        let group = self.group_of_value(value);
        let theme = self.theme(group, taken);
        let path = if self.is_a_circle(&theme, value) {
            first_free(theme.trim_end_matches(".plm"), ".plm", |path| {
                self.is_free(path, group, taken) && !self.is_a_circle(path, value)
            })
        } else {
            theme
        };
        self.claim(&path, group, taken);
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
    pub(super) fn entry(&self, mut value: Value, taken: &mut Taken) -> Entry {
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
                let home = if needs_library { self.library_for(&value, taken) } else { self.home_of(&value) };
                (home, Some(origin), false)
            }
            None if needs_library => (self.library_for(&value, taken), None, false),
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
        let shared: Vec<(Sort, Option<usize>, String, Vec<String>)> = entries
            .iter()
            .filter(|entry| self.is_library(&entry.destination) || self.is_new(&entry.destination))
            .map(|entry| {
                let readers = self.readers(&entry.value).into_iter().map(str::to_owned).collect();
                (entry.value.sort, self.group_of_value(&entry.value), entry.destination.clone(), readers)
            })
            .collect();
        for entry in entries {
            if self.is_library(&entry.destination) || self.is_new(&entry.destination) {
                continue;
            }
            let readers = self.readers(&entry.value);
            let group = self.group_of_value(&entry.value);
            let library = shared.iter().find(|(sort, of, _, scenes)| {
                *sort == entry.value.sort
                    && *of == group
                    && scenes.iter().any(|scene| readers.contains(&scene.as_str()))
            });
            let Some((_, _, library, _)) = library else { continue };
            if entry.is_declared {
                entry.moved_from = entry.value.named.as_ref().map(|named| format!("{}:{}", named.path, named.line));
                entry.is_declared = false;
            }
            entry.destination.clone_from(library);
        }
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
        self.importing(target, files)
    }
}
