//! Whether the file of a new component sees the names that the fixed values of its drawing read.
//! Which names a drawing reads is told by the drawing, who sees what by [`Placement::sees`] and which
//! `let` a name means by [`Files::let_file`](crate::model::values::Files).

use super::components::Need;
use super::project::Placement;
use crate::model::drawings::Spot;
use std::collections::BTreeSet;

/// A name of a fixed value that the destination does not see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unseen {
    /// The name.
    pub name: String,
    /// The file that declares it for the places.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// The other `let` that the name already means in the destination.
    pub taken: Option<Spot>,
}

impl Placement<'_> {
    /// The line of the `let` called `name` that `file` declares outside any component.
    fn let_line(&self, file: &str, name: &str) -> Option<usize> {
        let mut lets = self.files.by_path.get(file)?.declarations.iter();
        lets.find(|one| one.component.is_none() && !one.is_spring && one.name == name).map(|one| one.line)
    }

    /// The files of the `let` that `name` means in `path`, one for each scene that reads it.
    fn meant<'of>(&'of self, path: &'of str, name: &str) -> Vec<Option<&'of str>> {
        let mut scenes = self.scenes_reading(path);
        // A file that no scene reads sees what it imports.
        if scenes.is_empty() {
            scenes.push(path);
        }
        scenes.into_iter().map(|scene| self.files.let_file(path, name, self.files_of(scene))).collect()
    }

    /// The file and line of the `let` that `name` means at one of `places`: nothing when it is not
    /// resolved.
    fn declared_for(&self, name: &str, places: &BTreeSet<&str>) -> Option<(String, usize)> {
        places.iter().find_map(|place| {
            let file = self.meant(place, name).into_iter().flatten().next()?;
            Some((file.to_owned(), self.let_line(file, name)?))
        })
    }

    /// What `library` misses to read `name` as the `let` of `path`: nothing when it means that one.
    fn missed(&self, library: &str, name: String, path: String, line: usize) -> Option<Unseen> {
        let meant = self.meant(library, &name);
        if meant.iter().all(|file| *file == Some(path.as_str())) {
            return None;
        }
        let taken = meant
            .into_iter()
            .flatten()
            .filter(|file| *file != path)
            .find_map(|file| Some(Spot { path: file.to_owned(), line: self.let_line(file, &name)? }));
        Some(Unseen { name, path, line, taken })
    }

    /// The names of the fixed values that `library` cannot write, layer by layer.
    pub(super) fn unseen(&self, library: &str, needs: &[Need<'_>], places: &BTreeSet<&str>) -> Vec<Unseen> {
        let mut found: Vec<Unseen> = Vec::new();
        for need in needs {
            let each: Vec<Vec<Unseen>> = need
                .iter()
                .map(|names| {
                    let resolved = names.iter().filter_map(|name| {
                        let (path, line) = self.declared_for(name, places)?;
                        self.missed(library, name.clone(), path, line)
                    });
                    resolved.collect()
                })
                .collect();
            // One writing seen as a whole is enough to write the value of the layer.
            if each.iter().all(|writing| !writing.is_empty()) {
                for one in each.into_iter().flatten() {
                    if !found.contains(&one) {
                        found.push(one);
                    }
                }
            }
        }
        found
    }
}
