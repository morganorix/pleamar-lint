//! Whether the file of a new component sees the names that the fixed values of its drawing read.
//! Which names a drawing reads is told by the drawing, who sees what by [`Placement::sees`] and which
//! `let` a name means by [`Files::let_file`](crate::model::values::Files).

use super::project::Placement;
use crate::model::drawings::{Site, Spot};
use std::collections::BTreeMap;

/// The names each writing of one layer reads, one writing for each place, with the file of that place.
pub(super) type Need<'drawn> = Vec<(&'drawn str, &'drawn [String])>;

/// What each layer has to be able to write for the fixed values: one need by property and layer. A
/// layer is known by its drawing, whether it is a zone, and its rank among those.
pub(super) fn needs<'drawn>(
    places: &[Vec<(&'drawn Spot, &'drawn Site)>],
    fixed: &[(String, Vec<Vec<String>>)],
) -> Vec<Need<'drawn>> {
    let mut found: BTreeMap<(&str, usize, bool, usize), Need<'drawn>> = BTreeMap::new();
    for layers in places {
        for (drawing, (spot, site)) in layers.iter().enumerate() {
            for (name, _) in fixed {
                for one in site.written.get(name).into_iter().flatten() {
                    let need = found.entry((name, drawing, one.is_zone, one.layer)).or_default();
                    need.push((spot.path.as_str(), &one.reads));
                }
            }
        }
    }
    found.into_values().collect()
}

/// The declaration that a name already means in the destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// Where it is.
    pub spot: Spot,
    /// Whether it is a `let`.
    pub is_let: bool,
}

/// A name of a fixed value that the destination does not see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unseen {
    /// The name.
    pub name: String,
    /// The file that declares it for the places.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// What the name already means in the destination.
    pub taken: Option<Taken>,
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

    /// The file and line of the `let` that `name` means in `place`: nothing when it is not resolved.
    fn declared_for(&self, name: &str, place: &str) -> Option<(String, usize)> {
        let file = self.meant(place, name).into_iter().flatten().next()?;
        Some((file.to_owned(), self.let_line(file, name)?))
    }

    /// The declaration of `name` in `file`, a `let` or anything else that takes the name.
    fn taken_in(&self, file: &str, name: &str) -> Option<Taken> {
        let (line, is_let) = match self.let_line(file, name) {
            Some(line) => (line, true),
            None => (*self.files.drawn.get(file)?.lines.get(name)?, false),
        };
        Some(Taken { spot: Spot { path: file.to_owned(), line }, is_let })
    }

    /// What `library` misses to read `name` as the `let` of `path`: nothing when it means that one.
    fn missed(&self, library: &str, name: String, path: String, line: usize) -> Option<Unseen> {
        let meant = self.meant(library, &name);
        if meant.iter().all(|file| *file == Some(path.as_str())) {
            return None;
        }
        let others = meant.into_iter().flatten().filter(|file| *file != path);
        let taken = others.into_iter().find_map(|file| self.taken_in(file, &name));
        Some(Unseen { name, path, line, taken })
    }

    /// What `library` misses for one writing: the names it reads, at each place that writes it.
    fn missed_by(&self, library: &str, names: &[String], places: &[&str]) -> Vec<Unseen> {
        let mut found: Vec<Unseen> = Vec::new();
        for name in names {
            for (path, line) in places.iter().filter_map(|place| self.declared_for(name, place)) {
                if let Some(one) = self.missed(library, name.clone(), path, line)
                    && !found.contains(&one)
                {
                    found.push(one);
                }
            }
        }
        found
    }

    /// The names of the fixed values that `library` cannot write, layer by layer.
    pub(super) fn unseen(&self, library: &str, needs: &[Need<'_>]) -> Vec<Unseen> {
        let mut found: Vec<Unseen> = Vec::new();
        for need in needs {
            let mut writings: Vec<(&[String], Vec<&str>)> = Vec::new();
            for &(place, names) in need {
                match writings.iter_mut().find(|(others, _)| *others == names) {
                    // A file is asked once, however many of its places write it.
                    Some((_, places)) if places.contains(&place) => {}
                    Some((_, places)) => places.push(place),
                    None => writings.push((names, vec![place])),
                }
            }
            let each: Vec<Vec<Unseen>> =
                writings.iter().map(|(names, places)| self.missed_by(library, names, places)).collect();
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
