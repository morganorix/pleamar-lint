//! The second step: which copied drawings become a component, what is fixed in it, what becomes a
//! parameter and where it goes. Data only: the words are written by the view.

use super::measures::Unseen;
use super::project::{Placement, common_folder, default_name, folder_of};
use crate::model::drawings::{Candidate, Drawing, Drawings, Site, Spot, push_new};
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
    /// What each place writes, `-` when it writes nothing: several writings when its layers differ.
    pub values: Vec<Vec<String>>,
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
    /// A new component in a library of the folder of the generic ones.
    Folder {
        /// Its path.
        path: String,
        /// How many generic components it declares.
        generics: usize,
        /// The libraries ranked before it, which would be imported in a circle.
        passed_over: Vec<String>,
        /// The libraries of that folder ranked before it that do not see the fixed values.
        without_values: Vec<String>,
        /// The folders ranked before it that hold generic components but no library to edit.
        without_library: Vec<String>,
        /// Whether no folder holds more generic components than its own.
        is_top: bool,
    },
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

/// Why a component that draws some of a piece is not its destination as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// It carries only these layers.
    Layers(Vec<String>),
    /// Importing its library from the places would make a circle of imports.
    Circle,
    /// It is outside a library, this file cannot see it, and it reads state: it cannot move.
    Unseen(String),
}

/// A component that draws some of a piece and is not its destination.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The component.
    pub called: Called,
    /// Why.
    pub why: Why,
}

/// A component to move into the library of the destination, then to call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The component.
    pub called: Called,
    /// A file of the places that cannot see it.
    pub unseen_by: String,
    /// The other components that could be moved instead, the most called first.
    pub others: Vec<Called>,
}

/// One drawing, or the layers of one, to make a component of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Kind, measures and corner, the layers joined with `+`.
    pub shape: String,
    /// Each place: the first line of each layer.
    pub places: Vec<Vec<Spot>>,
    /// What every place writes alike.
    pub fixed: Vec<(String, Vec<String>)>,
    /// What differs.
    pub parameters: Vec<Parameter>,
    /// Whether the values of `parameters` go on with places that later scenes tell.
    pub has_later_values: bool,
    /// The state of the scene the places read.
    pub reads: Vec<String>,
    /// Where it goes: nothing until the libraries of all the pieces are decided.
    pub home: Option<Home>,
    /// The component to move there.
    pub moved: Option<Moved>,
    /// The components that are not the destination.
    pub refused: Vec<Refused>,
    /// The names of its fixed values that the library of a new component does not see.
    pub unseen: Vec<Unseen>,
    /// The files that have to import its file, with the path to write.
    pub importers: Vec<(String, String)>,
}

/// A drawing told under an earlier scene, with the places that scene does not reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeat {
    /// Kind, measures and corner.
    pub shape: String,
    /// The scene that tells it.
    pub scene: String,
    /// The new places.
    pub places: Vec<Vec<Spot>>,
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
    /// What an earlier scene already tells.
    pub repeats: Vec<Repeat>,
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
    /// Whether some animation is written several times.
    pub has_animations: bool,
}

/// A piece with no home yet: its scene, its rank there, the files of its places, and those that
/// will import its library, the callers of a moved component included.
type Homeless<'drawn> = (usize, usize, BTreeSet<&'drawn str>, BTreeSet<&'drawn str>);

/// Pieces that share a library: the scenes that need it, the files of their places, those that
/// will import it, the pieces.
type Group<'drawn> = (BTreeSet<&'drawn str>, BTreeSet<&'drawn str>, BTreeSet<&'drawn str>, Vec<(usize, usize)>);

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

/// Each place of the layers: the spot and the site of every layer that stands there.
fn places_of<'drawn>(layers: &[&'drawn Drawing]) -> Vec<Vec<(&'drawn Spot, &'drawn Site)>> {
    let Some(first) = layers.first() else { return Vec::new() };
    let each = first.places.iter().zip(&first.sites);
    if layers.len() == 1 {
        return each.map(|one| vec![one]).collect();
    }
    // Two places of one position in one block find the same layer.
    each.map(|(spot, site)| layers.iter().filter_map(|layer| beside(layer, spot, site)).collect()).collect()
}

fn spots_of(places: &[Vec<(&Spot, &Site)>]) -> Vec<Vec<Spot>> {
    places.iter().map(|one| one.iter().map(|(spot, _)| (*spot).clone()).collect()).collect()
}

/// The names each writing of one layer reads, one writing for each place: any of them will do.
pub(super) type Need<'drawn> = Vec<&'drawn [String]>;

/// What each layer has to be able to write for the fixed values: one need by property and layer.
fn needs<'drawn>(places: &[Vec<(&Spot, &'drawn Site)>], fixed: &[(String, Vec<String>)]) -> Vec<Need<'drawn>> {
    let mut found: BTreeMap<(&str, usize, usize), Need<'drawn>> = BTreeMap::new();
    for layers in places {
        for (drawing, (_, site)) in layers.iter().enumerate() {
            for (name, _) in fixed {
                for one in site.written.get(name).into_iter().flatten() {
                    found.entry((name, drawing, one.layer)).or_default().push(&one.reads);
                }
            }
        }
    }
    found.into_values().collect()
}

/// What the layers write at each place, as fixed values and parameters.
fn written(places: &[Vec<(&Spot, &Site)>]) -> (Vec<(String, Vec<String>)>, Vec<Parameter>) {
    let merged: Vec<BTreeMap<&str, Vec<String>>> = places
        .iter()
        .map(|layers| {
            let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
            for (name, values) in layers.iter().flat_map(|(_, site)| &site.written) {
                for writing in values {
                    let value = writing.text.replace(" , ", ", ").replace(" . ", ".");
                    push_new(found.entry(name).or_default(), &value);
                }
            }
            found
        })
        .collect();
    let names: BTreeSet<&str> = merged.iter().flat_map(|one| one.keys().copied()).collect();
    let (mut fixed, mut parameters) = (Vec::new(), Vec::new());
    for name in names {
        let values: Vec<Vec<String>> =
            merged.iter().map(|one| one.get(name).cloned().unwrap_or_else(|| vec!["-".to_owned()])).collect();
        let is_same = values.windows(2).all(|pair| pair.first() == pair.last());
        // The measures are those of the drawing, however each place writes them: each writing is told.
        if is_same || MEASURES.contains(&name) {
            let mut writings = Vec::new();
            values.iter().flatten().for_each(|value| push_new(&mut writings, value));
            fixed.push((name.to_owned(), writings));
        } else {
            parameters.push(Parameter { property: name.to_owned(), values });
        }
    }
    (fixed, parameters)
}

/// The library of a generic folder, when one can be used.
struct GenericLibrary {
    path: String,
    generics: usize,
    passed_over: Vec<String>,
    without_values: Vec<String>,
    without_library: Vec<String>,
    is_top: bool,
}

/// What is decided of the destination of a piece.
struct Decided<'path> {
    home: Option<Home>,
    moved: Option<Moved>,
    refused: Vec<Refused>,
    /// The files of the places, and the callers of the component to move.
    files: BTreeSet<&'path str>,
}

/// A piece before its destination: the files of its places, those of other scenes included.
struct Draft<'drawn> {
    scene: usize,
    layers: Vec<&'drawn Drawing>,
    places: Vec<Vec<Spot>>,
    /// What the places write, those that later scenes tell included.
    written: Vec<Vec<(&'drawn Spot, &'drawn Site)>>,
    files: BTreeSet<&'drawn str>,
}

/// The files that need the destination of each piece: its scene, its rank there.
type Asking<'path> = Vec<(usize, usize, BTreeSet<&'path str>)>;

impl Placement<'_> {
    fn unit(&self, component: &Candidate) -> Option<&Unit> {
        self.map.units.iter().find(|unit| unit.path == component.path && unit.name == component.name)
    }

    /// What is known of a component.
    fn called(&self, component: &Candidate) -> Called {
        let (is_generic, uses, callers) = match self.unit(component).map(|unit| &unit.kind) {
            Some(UnitKind::Component(Role::Generic { callers })) => (true, Vec::new(), callers.len()),
            Some(UnitKind::Component(Role::Shared { callers, uses })) => (false, uses.clone(), callers.len()),
            _ => (false, Vec::new(), 0),
        };
        Called { component: component.clone(), is_generic, uses, callers }
    }

    /// The files that call a component.
    fn caller_files(&self, component: &Candidate) -> impl Iterator<Item = &str> {
        let callers = match self.unit(component).map(|unit| &unit.kind) {
            Some(UnitKind::Component(Role::Generic { callers } | Role::Shared { callers, .. })) => callers.as_slice(),
            _ => &[],
        };
        callers.iter().filter_map(|caller| self.path_of(*caller))
    }

    /// A library of the folder that holds the most generic components the scene reaches, in a
    /// library or not, among the folders with a library that the places can import without a circle.
    /// In that folder, a library that sees the fixed values comes before one that does not.
    fn generic_library(
        &self,
        scene: &str,
        places: &BTreeSet<&str>,
        sees_values: impl Fn(&str) -> bool,
    ) -> Option<GenericLibrary> {
        let map = self.map.scenes.iter().find(|map| self.path_of(map.scene) == Some(scene))?;
        let mut folders: BTreeMap<&str, usize> = BTreeMap::new();
        let mut in_file: BTreeMap<&str, usize> = BTreeMap::new();
        for unit in map.reached.iter().filter_map(|unit| self.map.units.get(*unit)) {
            let is_editable = !is_aside(&unit.path)
                && self.files.by_path.get(unit.path.as_str()).is_some_and(|one| !one.is_generated);
            if matches!(unit.kind, UnitKind::Component(Role::Generic { .. })) && is_editable {
                *folders.entry(folder_of(&unit.path)).or_default() += 1;
                *in_file.entry(&unit.path).or_default() += 1;
            }
        }
        let mut ranked: Vec<(Reverse<usize>, &str)> =
            folders.into_iter().map(|(folder, count)| (Reverse(count), folder)).collect();
        ranked.sort_unstable();
        let most = ranked.first().map(|&(count, _)| count);
        let (mut passed_over, mut without_library) = (Vec::new(), Vec::new());
        for (count, folder) in ranked {
            let mut libraries: Vec<(Reverse<usize>, &str)> = map
                .files
                .iter()
                .map(String::as_str)
                .filter(|path| folder_of(path) == folder && self.is_editable_library(path))
                .map(|path| (Reverse(in_file.get(path).copied().unwrap_or_default()), path))
                .collect();
            libraries.sort_unstable();
            if libraries.is_empty() {
                without_library.push(if folder.is_empty() { "./".to_owned() } else { folder.to_owned() });
            }
            let mut chosen = None;
            let mut unseeing = Vec::new();
            for (Reverse(generics), path) in libraries {
                if self.circle(path, places.iter().copied()) {
                    passed_over.push(path.to_owned());
                } else if sees_values(path) {
                    chosen = Some((generics, path));
                    break;
                } else {
                    unseeing.push(path.to_owned());
                    chosen.get_or_insert((generics, path));
                }
            }
            if let Some((generics, path)) = chosen {
                let path = path.to_owned();
                let is_top = most == Some(count);
                // None sees them: the first one is kept and nothing was preferred to the others.
                if unseeing.contains(&path) {
                    unseeing.clear();
                }
                let without_values = unseeing;
                return Some(GenericLibrary { path, generics, passed_over, without_values, without_library, is_top });
            }
        }
        None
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

    /// The destination of the layers drawn in `files`: a component that exists and can be called
    /// from all of them, else one to move, else a new one. No home: a library of its own.
    fn decide<'path>(
        &'path self,
        scene: &str,
        layers: &[&Drawing],
        places: &BTreeSet<&'path str>,
        needs: &[Need<'_>],
    ) -> Decided<'path> {
        let candidates: BTreeSet<&Candidate> = layers.iter().flat_map(|layer| &layer.candidates).collect();
        let (mut callable, mut movable, mut refused) = (Vec::new(), Vec::new(), Vec::new());
        for component in candidates {
            let called = self.called(component);
            let carried: Vec<String> = layers
                .iter()
                .filter(|layer| layer.candidates.contains(component))
                .map(|layer| layer.shape.clone())
                .collect();
            let path = component.path.as_str();
            let unseen = places.iter().find(|file| **file != path && !self.sees(file, path));
            if carried.len() < layers.len() {
                refused.push(Refused { called, why: Why::Layers(carried) });
            } else if self.is_library(path) {
                if self.circle(path, places.iter().copied()) {
                    refused.push(Refused { called, why: Why::Circle });
                } else {
                    callable.push(called);
                }
            } else if let Some(file) = unseen {
                if called.uses.is_empty() {
                    movable.push(Moved { called, unseen_by: (*file).to_owned(), others: Vec::new() });
                } else {
                    refused.push(Refused { called, why: Why::Unseen((*file).to_owned()) });
                }
            } else {
                callable.push(called);
            }
        }
        let order = |one: &Called| (Reverse(one.callers), one.component.clone());
        callable.sort_by_key(order);
        movable.sort_by_key(|one| order(&one.called));
        refused.sort_by_key(|one| order(&one.called));
        let mut files = places.clone();
        if !callable.is_empty() {
            return Decided { home: Some(Home::Call(callable)), moved: None, refused, files };
        }
        let mut movable = movable.into_iter();
        let mut moved = movable.next();
        if let Some(moved) = &mut moved {
            moved.others = movable.map(|one| one.called).collect();
            // Who calls a component that moves imports its library too: known before choosing it.
            files.extend(self.caller_files(&moved.called.component));
        }
        // A component that moves holds its values already.
        let sees_values = |library: &str| moved.is_some() || self.unseen(library, needs, places).is_empty();
        let home = self.generic_library(scene, &files, sees_values).map(|one| Home::Folder {
            path: one.path,
            generics: one.generics,
            passed_over: one.passed_over,
            without_values: one.without_values,
            without_library: one.without_library,
            is_top: one.is_top,
        });
        let mut each = places.iter();
        let home = home.or_else(|| match (each.next(), each.next()) {
            // What is moved goes to a library.
            (Some(one), None) if moved.is_none() => Some(Home::SameFile((*one).to_owned())),
            _ => None,
        });
        Decided { home, moved, refused, files }
    }

    /// The first folder named for components, by its whole name, among what the scenes of `files`
    /// reach.
    fn components_folder(&self, files: &BTreeSet<&str>) -> Option<&str> {
        let scenes = self.map.scenes.iter().filter(|scene| !scene.aside);
        let reading = scenes.filter(|scene| scene.files.iter().any(|file| files.contains(file.as_str())));
        let reached: BTreeSet<&str> = reading
            .flat_map(|scene| scene.files.iter())
            .filter_map(|file| self.files.by_path.get_key_value(file.as_str()).map(|(path, _)| *path))
            .filter(|path| !is_aside(path))
            .collect();
        reached.into_iter().map(folder_of).find_map(|folder| {
            let mut length = 0;
            folder.split_inclusive('/').find_map(|part| {
                length += part.len();
                let is_it = part.trim_end_matches('/').eq_ignore_ascii_case(default_name::COMPONENTS);
                folder.get(..length).filter(|_| is_it)
            })
        })
    }

    /// The libraries for the groups of places that have none: one for the scenes that share a
    /// piece; a folder for them only when there are two.
    fn libraries(&self, groups: &[(BTreeSet<&str>, BTreeSet<&str>)]) -> Vec<(String, bool)> {
        let name = self.cased(default_name::COMPONENTS);
        let mut found: Vec<(String, bool)> = Vec::new();
        // The places say where it goes; every file that imports it says where it cannot.
        for (files, importing) in groups {
            let folder = match (self.components_folder(files), groups.len()) {
                (Some(folder), _) => folder.to_owned(),
                (None, 1) => common_folder(files.iter().copied()).unwrap_or_default().to_owned(),
                (None, _) => format!("{name}/"),
            };
            let mut path = format!("{folder}{name}.plm");
            let mut number = 1;
            let is_taken = |path: &str, found: &[(String, bool)]| {
                found.iter().any(|(one, _)| one == path)
                    || (!self.is_new(path)
                        && (!self.is_editable_library(path) || self.circle(path, importing.iter().copied())))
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
            if found.len() < KNOWN_NAMES {
                push_new(&mut found, name);
            }
        }
        found
    }

    /// The pieces of each main scene, before their destinations.
    fn drafts<'drawn>(drawn: &'drawn Drawings) -> (Vec<SceneStep>, Vec<Draft<'drawn>>) {
        let mut told: BTreeMap<(&str, &Spot), usize> = BTreeMap::new();
        let mut scenes: Vec<SceneStep> = Vec::new();
        let mut drafts: Vec<Draft<'drawn>> = Vec::new();
        let judged = drawn.scenes.iter().filter(|scene| !scene.aside);
        for scene in judged.filter(|scene| matches!(scene.answer, Answer::Absent | Answer::Bypassed)) {
            let (mut fresh, mut repeats) = (Vec::new(), Vec::new());
            for layers in layered(&scene.drawings) {
                let is_told =
                    |layer: &&Drawing| layer.places.iter().any(|spot| told.contains_key(&(layer.shape.as_str(), spot)));
                // A layer that no scene above told is proposed: it is not lost under the others.
                let (above, unsaid): (Vec<&Drawing>, Vec<&Drawing>) = layers.into_iter().partition(is_told);
                if !unsaid.is_empty() {
                    let places = places_of(&unsaid);
                    fresh.push((unsaid, places));
                }
                // Each layer goes to the draft that told it: two drawings piled here may be two components.
                let mut by_draft: Vec<(usize, Vec<&Drawing>)> = Vec::new();
                for layer in above {
                    let shape = layer.shape.as_str();
                    let Some(earlier) = layer.places.iter().find_map(|spot| told.get(&(shape, spot)).copied()) else {
                        continue;
                    };
                    match by_draft.iter_mut().find(|(draft, _)| *draft == earlier) {
                        Some((_, layers)) => layers.push(layer),
                        None => by_draft.push((earlier, vec![layer])),
                    }
                }
                for (earlier, above) in by_draft {
                    let Some(first) = above.first() else { continue };
                    // What a scene above told is told by its new places only.
                    let shape = first.shape.as_str();
                    let new: Vec<Vec<(&Spot, &Site)>> = places_of(&above)
                        .into_iter()
                        .filter(|one| one.first().is_some_and(|(spot, _)| !told.contains_key(&(shape, *spot))))
                        .collect();
                    if let Some(draft) = drafts.get_mut(earlier).filter(|_| !new.is_empty()) {
                        let spots =
                            || above.iter().flat_map(|layer| layer.places.iter().map(move |spot| (*layer, spot)));
                        draft.files.extend(spots().map(|(_, spot)| spot.path.as_str()));
                        told.extend(spots().map(|(layer, spot)| ((layer.shape.as_str(), spot), earlier)));
                        let shapes: Vec<&str> = above.iter().map(|layer| layer.shape.as_str()).collect();
                        let scene = scenes.get(draft.scene).map(|one| one.name.clone()).unwrap_or_default();
                        repeats.push(Repeat { shape: shapes.join(" + "), scene, places: spots_of(&new) });
                        draft.written.extend(new);
                    }
                }
            }
            let more = fresh.len().saturating_sub(CITED_PIECES);
            for (layers, places) in fresh.into_iter().take(CITED_PIECES) {
                let spots = || layers.iter().flat_map(|layer| layer.places.iter().map(move |spot| (layer, spot)));
                told.extend(spots().map(|(layer, spot)| ((layer.shape.as_str(), spot), drafts.len())));
                drafts.push(Draft {
                    scene: scenes.len(),
                    files: spots().map(|(_, spot)| spot.path.as_str()).collect(),
                    places: spots_of(&places),
                    written: places,
                    layers,
                });
            }
            let (name, path) = (scene.name.clone(), scene.path.clone());
            scenes.push(SceneStep { name, path, pieces: Vec::new(), repeats, more });
        }
        (scenes, drafts)
    }

    /// The pieces of each main scene, the places that need a library, and the files that need each
    /// destination.
    fn scene_steps<'drawn>(
        &'drawn self,
        drawn: &'drawn Drawings,
    ) -> (Vec<SceneStep>, Vec<Homeless<'drawn>>, Asking<'drawn>) {
        let (mut scenes, drafts) = Self::drafts(drawn);
        let (mut homeless, mut asking) = (Vec::new(), Vec::new());
        for draft in drafts {
            let Some(scene) = scenes.get_mut(draft.scene) else { continue };
            let (fixed, parameters) = written(&draft.written);
            let needs = needs(&draft.written, &fixed);
            let Decided { home, moved, refused, files } = self.decide(&scene.path, &draft.layers, &draft.files, &needs);
            let unseen = match &home {
                Some(Home::Folder { path, .. }) if moved.is_none() => self.unseen(path, &needs, &draft.files),
                _ => Vec::new(),
            };
            let rank = scene.pieces.len();
            if home.is_none() {
                homeless.push((draft.scene, rank, draft.files.clone(), files.clone()));
            }
            asking.push((draft.scene, rank, files));
            let reads: BTreeSet<&str> =
                draft.layers.iter().flat_map(|layer| layer.reads.iter().map(String::as_str)).collect();
            let has_later_values = draft.written.len() > draft.places.len() && !parameters.is_empty();
            scene.pieces.push(Piece {
                shape: draft.layers.iter().map(|layer| layer.shape.as_str()).collect::<Vec<_>>().join(" + "),
                places: draft.places,
                fixed,
                parameters,
                has_later_values,
                reads: reads.into_iter().map(str::to_owned).collect(),
                home,
                moved,
                refused,
                unseen,
                importers: Vec::new(),
            });
        }
        (scenes, homeless, asking)
    }

    /// Gives a library to each piece that has no home: pieces of scenes that meet share one.
    fn settle(&self, scenes: &mut [SceneStep], homeless: Vec<Homeless<'_>>) {
        let mut groups: Vec<Group> = Vec::new();
        for (scene, piece, files, importing) in homeless {
            let readers: BTreeSet<&str> =
                self.needing(&files).into_iter().filter(|path| !self.is_library(path)).collect();
            let mut group = (readers, files, importing, vec![(scene, piece)]);
            let (meeting, apart): (Vec<_>, Vec<_>) =
                groups.into_iter().partition(|(others, ..)| !others.is_disjoint(&group.0));
            for (readers, files, importing, pieces) in meeting {
                group.0.extend(readers);
                group.1.extend(files);
                group.2.extend(importing);
                group.3.extend(pieces);
            }
            groups = apart;
            groups.push(group);
        }
        groups.sort_by(|first, second| first.1.cmp(&second.1));
        let files: Vec<_> = groups.iter().map(|(_, files, importing, _)| (files.clone(), importing.clone())).collect();
        for ((path, is_new), (.., pieces)) in self.libraries(&files).into_iter().zip(groups) {
            for (scene, piece) in pieces {
                if let Some(one) = scenes.get_mut(scene).and_then(|scene| scene.pieces.get_mut(piece)) {
                    one.home = Some(Home::Library { path: path.clone(), is_new });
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
        let (mut scenes, homeless, asking) = self.scene_steps(drawn);
        self.settle(&mut scenes, homeless);
        let mut touched: BTreeSet<String> = BTreeSet::new();
        for (scene, rank, files) in asking {
            let Some(piece) = scenes.get_mut(scene).and_then(|scene| scene.pieces.get_mut(rank)) else { continue };
            let target = match &piece.home {
                Some(Home::Call(called)) => called.first().map(|one| one.component.path.clone()),
                Some(Home::Folder { path, .. } | Home::SameFile(path) | Home::Library { path, .. }) => {
                    Some(path.clone())
                }
                None => None,
            };
            if let Some(target) = target {
                if self.is_new(&target) || self.is_library(&target) {
                    piece.importers = self.importing(&target, self.needing(&files));
                }
                touched.insert(target);
            }
            touched.extend(piece.moved.iter().map(|one| one.called.component.path.clone()));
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
            filmed: scenes
                .iter()
                .filter(|scene| !scene.pieces.is_empty() || !scene.repeats.is_empty())
                .map(|scene| scene.path.clone())
                .collect(),
            check: check.into_iter().map(str::to_owned).collect(),
            known_names: self.component_names(),
            unchecked: self.unchecked(&touched, &open),
            left_aside: self.drawn_aside(drawn, &scenes),
            has_strict,
            has_animations: drawn.scenes.iter().any(|scene| !scene.aside && !scene.animations.is_empty()),
            scenes,
        }
    }
}
