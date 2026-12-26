//! Which files give their names to a file, for one scene. The only answer to that question: the
//! names, the duplicates and the destinations all ask it.

use crate::model::files::Files;
use crate::model::structure::{Construction, SceneMap, is_aside};

impl Files<'_> {
    /// `path`, then every file that its imports without a surname reach, the nearest first.
    pub(in crate::model) fn reached_by(&self, path: &str) -> Vec<&str> {
        let Some(start) = self.links.number(path) else { return Vec::new() };
        let written = |number: usize| {
            let file = self.links.files.get(number).and_then(|source| self.by_path.get(source.path));
            file.into_iter().flat_map(|file| file.imports.iter().map(String::as_str))
        };
        let found = self.links.walk(start, written).into_iter();
        found.filter_map(|number| self.links.files.get(number).map(|source| source.path)).collect()
    }

    /// Whether `path` is the scene or one of its parts: a library and a mounted file are not.
    pub(in crate::model) fn is_part_of_a_scene(&self, path: &str) -> bool {
        !self.mounted.contains(path) && self.by_path.get(path).is_some_and(|file| !file.is_library)
    }

    /// Whether `path` sees the names of `target` in every scene of `map` that reads it.
    pub(in crate::model) fn sees_everywhere(&self, map: &Construction, path: &str, target: &str) -> bool {
        let mut scenes = map.scenes_reading(path).peekable();
        if scenes.peek().is_none() {
            return self.sees(path, &[]).contains(&target);
        }
        scenes.all(|scene| self.sees(path, &scene.files).contains(&target))
    }

    /// A file that an advice may change: neither generated nor set aside.
    pub(in crate::model) fn is_editable(&self, path: &str) -> bool {
        !is_aside(path) && self.by_path.get(path).is_some_and(|file| !file.is_generated)
    }

    /// Whether some file of `places` that does not see `library` is imported by it.
    pub(in crate::model) fn is_circle<'path>(
        &self,
        map: &Construction,
        library: &str,
        mut places: impl Iterator<Item = &'path str>,
    ) -> bool {
        let imported = self.reached_by(library);
        places.any(|path| path != library && imported.contains(&path) && !self.sees_everywhere(map, path, library))
    }

    /// Whether every one of `paths` sees the names of `target` in each of `scenes` that reaches it.
    pub(in crate::model) fn is_seen_by_all<'of>(
        &self,
        target: &str,
        mut paths: impl Iterator<Item = &'of str>,
        scenes: &[&SceneMap],
    ) -> bool {
        paths.all(|path| {
            let mut reading = scenes.iter().filter(|scene| scene.files.iter().any(|file| file == path));
            reading.all(|scene| self.sees(path, &scene.files).contains(&target))
        })
    }

    /// The files whose names `path` sees in the scene that reaches `scene_files`, its own first. A
    /// library and a mounted file see themselves and what they import. The scene and its parts see
    /// each other, then what any of them imports.
    pub(in crate::model) fn sees<'of>(&'of self, path: &str, scene_files: &'of [String]) -> Vec<&'of str> {
        let mut found = Vec::new();
        if self.is_part_of_a_scene(path) {
            let parts: Vec<&str> =
                scene_files.iter().map(String::as_str).filter(|file| self.is_part_of_a_scene(file)).collect();
            found.extend(self.reached_by(path).into_iter().take(1));
            found.extend(parts.iter().copied().filter(|part| *part != path));
            for part in std::iter::once(path).chain(parts.iter().copied()) {
                for file in self.reached_by(part) {
                    if !found.contains(&file) {
                        found.push(file);
                    }
                }
            }
        } else {
            found = self.reached_by(path);
        }
        found
    }
}
