//! The second step: which copied drawings become a component, what is fixed in it, what becomes a
//! parameter and where it goes. Data only: the words are written by the view.

use super::project::{Placement, common_folder, default_name, folder_of};
use crate::model::drawings::{Candidate, Drawing, Drawings, Site, Spot};
use crate::model::structure::{Role, Unit, UnitKind, is_aside};
use crate::model::values::Answer;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// How many drawings a scene cites.
const CITED_PIECES: usize = 5;

/// How many components of the project are cited as examples of their names.
const KNOWN_NAMES: usize = 3;

/// The properties that are the measures of the drawing: the same at every place.
const MEASURES: [&str; 3] = ["size", "radius", "corner"];

/// What differs from a place to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    /// The property.
    pub property: String,
    /// What each place writes, `-` when it writes nothing.
    pub values: Vec<String>,
}

/// A component that already draws the piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    /// Its name, file and line.
    pub component: Candidate,
    /// Whether it is generic: called twice or more, and reading no state of the scene.
    pub is_generic: bool,
    /// The state of the scene it reads.
    pub uses: Vec<String>,
    /// How many units call it.
    pub callers: usize,
}

/// Where the component of a piece is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Home {
    /// It exists: the most called first.
    Call(Vec<Called>),
    /// A new component in the library of the folder of the generic ones.
    Folder(String),
    /// A new component in the file that holds every place.
    SameFile(String),
    /// A new component in a library for the places of several files.
    Library {
        /// Its path.
        path: String,
        /// Whether it does not exist yet.
        is_new: bool,
    },
}

/// One drawing, or the layers of one, to make a component of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Kind, measures and corner, the layers joined with `+`.
    pub shape: String,
    /// Each place: the first line of each layer.
    pub places: Vec<Vec<Spot>>,
    /// What every place writes alike.
    pub fixed: Vec<(String, String)>,
    /// What differs.
    pub parameters: Vec<Parameter>,
    /// The state of the scene the places read.
    pub reads: Vec<String>,
    /// Where it goes.
    pub home: Home,
    /// The files that have to import its file, with the path to write.
    pub importers: Vec<(String, String)>,
}

/// What one scene has to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneStep {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// The most copied first.
    pub pieces: Vec<Piece>,
    /// How many are left out.
    pub more: usize,
}

/// The second step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentStep {
    /// What each main scene has to do.
    pub scenes: Vec<SceneStep>,
    /// The scenes to check.
    pub check: Vec<String>,
    /// The scenes to film: those that draw a piece.
    pub filmed: Vec<String>,
    /// Names of components of the project, as examples.
    pub known_names: Vec<String>,
    /// The files of the step that a scene to check reads too, with those scenes.
    pub unchecked: Vec<(String, Vec<String>)>,
    /// The files set aside that draw cited pieces too, with how many places: they are not changed.
    pub left_aside: Vec<(String, usize)>,
    /// Whether some file involved is a `strict` library.
    pub has_strict: bool,
}

/// A piece with no home yet: its scene, its rank there and the files of its places.
type Homeless<'drawn> = (usize, usize, BTreeSet<&'drawn str>);

/// Pieces that share a library: the scenes that need it, the files of their places, the pieces.
type Group<'drawn> = (BTreeSet<&'drawn str>, BTreeSet<&'drawn str>, Vec<(usize, usize)>);

/// The positions of the places, when each has one: two drawings with the same are layers.
fn positions(drawing: &Drawing) -> Option<Vec<(&str, usize, &str)>> {
    let each = drawing.places.iter().zip(&drawing.sites);
    let mut found = each
        .map(|(spot, site)| Some((spot.path.as_str(), site.block, site.position.as_deref()?)))
        .collect::<Option<Vec<_>>>()?;
    found.sort_unstable();
    Some(found)
}

/// The drawings that are always at the same positions, together.
fn layered(drawings: &[Drawing]) -> Vec<Vec<&Drawing>> {
    let mut found: Vec<Vec<&Drawing>> = Vec::new();
    let mut at: BTreeMap<Vec<(&str, usize, &str)>, usize> = BTreeMap::new();
    for drawing in drawings {
        let Some(key) = positions(drawing) else {
            found.push(vec![drawing]);
            continue;
        };
        if let Some(layers) = at.get(&key).and_then(|one| found.get_mut(*one)) {
            layers.push(drawing);
        } else {
            at.insert(key, found.len());
            found.push(vec![drawing]);
        }
    }
    // Layers are told in the order they are written, which is the order they are painted in.
    for layers in &mut found {
        layers.sort_by_key(|one| one.places.first().map(|spot| (spot.path.as_str(), spot.line)));
    }
    found
}

/// The place of `layer` that stands where `(spot, site)` does.
fn beside<'drawing>(layer: &'drawing Drawing, spot: &Spot, site: &Site) -> Option<(&'drawing Spot, &'drawing Site)> {
    let mut each = layer.places.iter().zip(&layer.sites);
    each.find(|(other, its)| other.path == spot.path && its.block == site.block && its.position == site.position)
}

/// What the layers write at each place, as fixed values and parameters.
fn written(places: &[Vec<(&Spot, &Site)>]) -> (Vec<(String, String)>, Vec<Parameter>) {
    let merged: Vec<BTreeMap<&str, String>> = places
        .iter()
        .map(|layers| {
            let mut found: BTreeMap<&str, String> = BTreeMap::new();
            for (name, value) in layers.iter().flat_map(|(_, site)| &site.written) {
                let value = value.replace(" , ", ", ").replace(" . ", ".");
                let said = found.entry(name).or_default();
                if said.is_empty() {
                    *said = value;
                } else if !said.split(" / ").any(|one| one == value) {
                    *said = format!("{said} / {value}");
                }
            }
            found
        })
        .collect();
    let names: BTreeSet<&str> = merged.iter().flat_map(|one| one.keys().copied()).collect();
    let (mut fixed, mut parameters) = (Vec::new(), Vec::new());
    for name in names {
        let values: Vec<String> =
            merged.iter().map(|one| one.get(name).cloned().unwrap_or_else(|| "-".to_owned())).collect();
        let is_same = values.windows(2).all(|pair| pair.first() == pair.last());
        // The measures are those of the drawing, however each place writes them: each writing is told.
        if is_same || MEASURES.contains(&name) {
            let mut writings: Vec<&str> = Vec::new();
            for value in &values {
                if !writings.contains(&value.as_str()) {
                    writings.push(value);
                }
            }
            fixed.push((name.to_owned(), writings.join(" / ")));
        } else {
            parameters.push(Parameter { property: name.to_owned(), values });
        }
    }
    (fixed, parameters)
}

impl Placement<'_> {
    fn unit(&self, component: &Candidate) -> Option<&Unit> {
        self.map.units.iter().find(|unit| unit.path == component.path && unit.name == component.name)
    }

    /// The candidates of the layers, the most called first.
    fn called(&self, layers: &[&Drawing]) -> Vec<Called> {
        let candidates: BTreeSet<&Candidate> = layers.iter().flat_map(|layer| &layer.candidates).collect();
        let mut found: Vec<Called> = candidates
            .into_iter()
            .map(|component| {
                let (is_generic, uses, callers) = match self.unit(component).map(|unit| &unit.kind) {
                    Some(UnitKind::Component(Role::Generic { callers })) => (true, Vec::new(), callers.len()),
                    Some(UnitKind::Component(Role::Shared { callers, uses })) => (false, uses.clone(), callers.len()),
                    _ => (false, Vec::new(), 0),
                };
                Called { component: component.clone(), is_generic, uses, callers }
            })
            .collect();
        found.sort_by_key(|one| (Reverse(one.callers), one.component.clone()));
        found
    }

    fn is_editable_library(&self, path: &str) -> bool {
        !is_aside(path) && self.files.by_path.get(path).is_some_and(|file| file.is_library && !file.is_generated)
    }

    /// The library of the folder that holds the most generic components the scene reaches, among
    /// those that the places can import without a circle.
    fn generic_library(&self, scene: &str, places: &BTreeSet<&str>) -> Option<String> {
        let map = self.map.scenes.iter().find(|map| self.path_of(map.scene) == Some(scene))?;
        let generics = map.reached.iter().filter_map(|unit| self.map.units.get(*unit)).filter(|unit| {
            matches!(unit.kind, UnitKind::Component(Role::Generic { .. })) && self.is_editable_library(&unit.path)
        });
        let mut folders: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
        for unit in generics {
            *folders.entry(folder_of(&unit.path)).or_default().entry(&unit.path).or_default() += 1;
        }
        let mut ranked: Vec<(Reverse<usize>, &str, &BTreeMap<&str, usize>)> =
            folders.iter().map(|(folder, files)| (Reverse(files.values().sum()), *folder, files)).collect();
        ranked.sort_by_key(|&(count, folder, _)| (count, folder));
        ranked.into_iter().find_map(|(_, _, files)| {
            let mut files: Vec<(Reverse<usize>, &str)> =
                files.iter().map(|(path, count)| (Reverse(*count), *path)).collect();
            files.sort_unstable();
            let found = files.into_iter().find(|(_, path)| !self.circle(path, places.iter().copied()));
            found.map(|(_, path)| path.to_owned())
        })
    }

    /// The files that need the names of a library to write the places of `files`.
    fn needing<'path>(&'path self, files: &BTreeSet<&'path str>) -> BTreeSet<&'path str> {
        let scenes = self.map.scenes.iter().filter(|scene| !scene.aside);
        let readers = scenes.filter(|scene| scene.files.iter().any(|file| files.contains(file.as_str())));
        let mut found: BTreeSet<&str> = readers.filter_map(|scene| self.path_of(scene.scene)).collect();
        // A part reads the names of the file that includes it: a library and a mounted file do not.
        found.extend(files.iter().copied().filter(|path| self.map.mounted.contains(*path) || self.is_library(path)));
        found
    }

    /// The home of a piece, or nothing when it needs a library of its own.
    fn home(&self, scene: &str, called: Vec<Called>, files: &BTreeSet<&str>) -> Option<Home> {
        if !called.is_empty() {
            return Some(Home::Call(called));
        }
        if let Some(library) = self.generic_library(scene, files) {
            return Some(Home::Folder(library));
        }
        let mut each = files.iter();
        match (each.next(), each.next()) {
            (Some(one), None) => Some(Home::SameFile((*one).to_owned())),
            _ => None,
        }
    }

    /// The libraries for the groups of places that have none: one for the scenes that share a
    /// piece; a folder for them only when there are two.
    fn libraries(&self, groups: &[BTreeSet<&str>]) -> Vec<(String, bool)> {
        let name = self.cased(default_name::COMPONENTS);
        let paths = || self.files.by_path.keys().copied().filter(|path| !is_aside(path));
        let folder = paths().map(folder_of).find_map(|folder| {
            let end = folder.to_lowercase().find(&format!("{}/", default_name::COMPONENTS))?;
            folder.get(..end + default_name::COMPONENTS.len() + 1)
        });
        let mut found: Vec<(String, bool)> = Vec::new();
        for files in groups {
            let folder = match (folder, groups.len()) {
                (Some(folder), _) => folder.to_owned(),
                (None, 1) => common_folder(files.iter().copied()).unwrap_or_default().to_owned(),
                (None, _) => format!("{name}/"),
            };
            let mut path = format!("{folder}{name}.plm");
            let mut number = 1;
            let is_taken = |path: &str, found: &[(String, bool)]| {
                found.iter().any(|(one, _)| one == path)
                    || (!self.is_new(path)
                        && (!self.is_editable_library(path) || self.circle(path, files.iter().copied())))
            };
            while is_taken(&path, &found) {
                number += 1;
                path = format!("{folder}{name}_{number}.plm");
            }
            let is_new = self.is_new(&path);
            found.push((path, is_new));
        }
        found
    }

    /// Names of components of the project, the generic ones first.
    fn component_names(&self) -> Vec<String> {
        let mut units: Vec<(usize, &str)> = self
            .map
            .units
            .iter()
            .filter(|unit| !is_aside(&unit.path))
            .filter_map(|unit| match unit.kind {
                UnitKind::Component(Role::Generic { .. }) => Some((0, unit.name.as_str())),
                UnitKind::Component(Role::Shared { .. }) => Some((1, unit.name.as_str())),
                UnitKind::Component(_) => Some((2, unit.name.as_str())),
                _ => None,
            })
            .collect();
        units.sort_by_key(|&(rank, _)| rank);
        let mut found: Vec<String> = Vec::new();
        for (_, name) in units {
            if found.len() < KNOWN_NAMES && !found.iter().any(|one| one == name) {
                found.push(name.to_owned());
            }
        }
        found
    }

    /// The pieces of each main scene, and the places that need a library for each.
    fn scene_steps<'drawn>(&self, drawn: &'drawn Drawings) -> (Vec<SceneStep>, Vec<Homeless<'drawn>>) {
        let mut told: BTreeSet<(&str, &Spot)> = BTreeSet::new();
        let mut scenes = Vec::new();
        let mut homeless = Vec::new();
        let judged = drawn.scenes.iter().filter(|scene| !scene.aside);
        for scene in judged.filter(|scene| matches!(scene.answer, Answer::Absent | Answer::Bypassed)) {
            // What a scene above told is not told again.
            let fresh: Vec<Vec<&Drawing>> = layered(&scene.drawings)
                .into_iter()
                .filter(|layers| {
                    let each = layers
                        .iter()
                        .flat_map(|layer| layer.places.iter().map(move |spot| (layer.shape.as_str(), spot)));
                    !each.clone().all(|one| told.contains(&one))
                })
                .collect();
            let more = fresh.len().saturating_sub(CITED_PIECES);
            let mut pieces = Vec::new();
            for layers in fresh.into_iter().take(CITED_PIECES) {
                told.extend(
                    layers.iter().flat_map(|layer| layer.places.iter().map(move |spot| (layer.shape.as_str(), spot))),
                );
                let Some(first) = layers.first() else { continue };
                let places: Vec<Vec<(&Spot, &Site)>> = first
                    .places
                    .iter()
                    .zip(&first.sites)
                    .map(|(spot, site)| layers.iter().filter_map(|layer| beside(layer, spot, site)).collect())
                    .collect();
                // Two places of one position in one block find the same layer.
                let places = if layers.len() == 1 {
                    first.places.iter().zip(&first.sites).map(|one| vec![one]).collect()
                } else {
                    places
                };
                let (fixed, parameters) = written(&places);
                let files: BTreeSet<&str> =
                    layers.iter().flat_map(|layer| layer.places.iter().map(|spot| spot.path.as_str())).collect();
                let home = self.home(&scene.path, self.called(&layers), &files);
                if home.is_none() {
                    homeless.push((scenes.len(), pieces.len(), files));
                }
                let reads: BTreeSet<&str> =
                    layers.iter().flat_map(|layer| layer.reads.iter().map(String::as_str)).collect();
                pieces.push(Piece {
                    shape: layers.iter().map(|layer| layer.shape.as_str()).collect::<Vec<_>>().join(" + "),
                    places: places.iter().map(|one| one.iter().map(|(spot, _)| (*spot).clone()).collect()).collect(),
                    fixed,
                    parameters,
                    reads: reads.into_iter().map(str::to_owned).collect(),
                    home: home.unwrap_or_else(|| Home::SameFile(String::new())),
                    importers: Vec::new(),
                });
            }
            scenes.push(SceneStep { name: scene.name.clone(), path: scene.path.clone(), pieces, more });
        }
        (scenes, homeless)
    }

    /// Gives a library to each piece that has no home: pieces of scenes that meet share one.
    fn settle(&self, scenes: &mut [SceneStep], homeless: Vec<Homeless<'_>>) {
        let mut groups: Vec<Group> = Vec::new();
        for (scene, piece, files) in homeless {
            let readers: BTreeSet<&str> =
                self.needing(&files).into_iter().filter(|path| !self.is_library(path)).collect();
            let mut group = (readers, files, vec![(scene, piece)]);
            let (meeting, apart): (Vec<_>, Vec<_>) =
                groups.into_iter().partition(|(others, _, _)| !others.is_disjoint(&group.0));
            for (readers, files, pieces) in meeting {
                group.0.extend(readers);
                group.1.extend(files);
                group.2.extend(pieces);
            }
            groups = apart;
            groups.push(group);
        }
        groups.sort_by(|first, second| first.1.cmp(&second.1));
        let files: Vec<BTreeSet<&str>> = groups.iter().map(|(_, files, _)| files.clone()).collect();
        for ((path, is_new), (_, _, pieces)) in self.libraries(&files).into_iter().zip(groups) {
            for (scene, piece) in pieces {
                if let Some(one) = scenes.get_mut(scene).and_then(|scene| scene.pieces.get_mut(piece)) {
                    one.home = Home::Library { path: path.clone(), is_new };
                }
            }
        }
    }

    /// The places of the cited shapes in the files that only scenes set aside reach.
    fn drawn_aside(&self, drawn: &Drawings, scenes: &[SceneStep]) -> Vec<(String, usize)> {
        let main: BTreeSet<&str> = self
            .map
            .scenes
            .iter()
            .filter(|scene| !scene.aside)
            .flat_map(|scene| scene.files.iter().map(String::as_str))
            .collect();
        let cited: BTreeSet<&str> =
            scenes.iter().flat_map(|scene| &scene.pieces).flat_map(|piece| piece.shape.split(" + ")).collect();
        let mut found: BTreeSet<(&str, &str, usize)> = BTreeSet::new();
        for drawing in drawn.scenes.iter().filter(|scene| scene.aside).flat_map(|scene| &scene.drawings) {
            if cited.contains(drawing.shape.as_str()) {
                let spots = drawing.places.iter().filter(|spot| !main.contains(spot.path.as_str()));
                found.extend(spots.map(|spot| (spot.path.as_str(), drawing.shape.as_str(), spot.line)));
            }
        }
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (path, _, _) in found {
            *counts.entry(path).or_default() += 1;
        }
        counts.into_iter().map(|(path, count)| (path.to_owned(), count)).collect()
    }

    /// The second step for what `drawn` found.
    pub(super) fn components(&self, drawn: &Drawings) -> ComponentStep {
        let (mut scenes, homeless) = self.scene_steps(drawn);
        self.settle(&mut scenes, homeless);
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for piece in scenes.iter_mut().flat_map(|scene| &mut scene.pieces) {
            let files: BTreeSet<&str> = piece.places.iter().flatten().map(|spot| spot.path.as_str()).collect();
            let target = match &piece.home {
                Home::Call(called) => called.first().map(|one| one.component.path.clone()),
                Home::Folder(path) | Home::SameFile(path) | Home::Library { path, .. } => Some(path.clone()),
            };
            if let Some(target) = target {
                if self.is_new(&target) || self.is_library(&target) {
                    piece.importers = self.importing(&target, self.needing(&files));
                }
                touched.insert(target);
            }
            touched.extend(files.iter().map(|path| (*path).to_owned()));
            touched.extend(piece.importers.iter().map(|(file, _)| file.clone()));
        }
        let touched: BTreeSet<&str> = touched.iter().map(String::as_str).collect();
        let mut check: BTreeSet<&str> = scenes.iter().map(|scene| scene.path.as_str()).collect();
        check.extend(touched.iter().flat_map(|path| self.scenes_reading(path)));
        let open: Vec<&str> = drawn
            .scenes
            .iter()
            .filter(|scene| {
                !scene.aside
                    && (scene.answer == Answer::ToCheck
                        || self.judgement.scenes.iter().any(|one| one.path == scene.path && one.is_to_check()))
            })
            .map(|scene| scene.path.as_str())
            .collect();
        let has_strict = touched.iter().any(|path| self.is_strict(path));
        ComponentStep {
            filmed: scenes.iter().filter(|scene| !scene.pieces.is_empty()).map(|scene| scene.path.clone()).collect(),
            check: check.into_iter().map(str::to_owned).collect(),
            known_names: self.component_names(),
            unchecked: self.unchecked(&touched, &open),
            left_aside: self.drawn_aside(drawn, &scenes),
            has_strict,
            scenes,
        }
    }
}
