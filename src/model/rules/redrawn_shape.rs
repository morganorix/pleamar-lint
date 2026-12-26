//! `redrawn-shape`: a shape of the size and corner that a component declares to be (its `size:`),
//! written again in a scene that reaches that component: it would not follow a change of the
//! component. The corner of a component is that of its shape, its zone or the component it calls
//! at these measures; an ellipse of radius `r` covers `2r, 2r` with a corner of `r`. Each scene is
//! judged by itself. A fault when one component has this face with sure measures and a `let` writes
//! a measure of both sizes; a doubt when several do, when its measures are only known by the default
//! value of a parameter, when its corner is not known, when the shape is in a component of the same
//! size, or when only the numbers are equal. Never judged: the shapes of the one component of that
//! size, a component with a measure that cannot be worked out, a generated file, an image, a ring
//! against a filled shape, and a shape without a corner whose own measures are bare numbers.

use crate::core::path::extension;
use crate::model::configuration::NoOptions;
use crate::model::drawings::{Candidate, Face, Shape, ShapeScene, Spot, shapes_by_scene};
use crate::model::finding::LineFinding;
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::with_file_index;
use crate::model::rules::redrawn::{Layers, named, one_by_place};
use crate::model::source::Source;
use std::collections::BTreeMap;

/// Name of the kind of rule.
pub const NAME: &str = "redrawn-shape";

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct RedrawnShape;

impl Configurable for RedrawnShape {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// What is known of one component whose face a place draws.
#[derive(Default)]
struct Known {
    /// Its measures are sure.
    is_sure: bool,
    has_corner: bool,
    /// A `let` writes a measure of its size and one of the shape.
    is_shared: bool,
}

/// What is known of the components whose face one place draws.
#[derive(Default)]
struct Place {
    originals: BTreeMap<Candidate, Known>,
    /// The place is in a component of the same size.
    is_in_one: bool,
}

/// Whether the shape is written in the component of `face`.
fn is_inside(shape: &Shape<'_>, face: &Face<'_>) -> bool {
    shape.spot.path == face.component.path && shape.component.as_ref() == Some(&face.component.name)
}

/// Whether `shape` draws what `face` declares.
fn is_drawn_by(shape: &Shape<'_>, face: &Face<'_>) -> bool {
    face.size == shape.size
        && face.corner.as_ref().is_none_or(|corner| *corner == shape.corner)
        && face.fill.is_none_or(|fill| fill.shares(shape.fill))
}

/// The places of one scene that draw the face of a component.
fn gather(scene: &ShapeScene<'_>) -> BTreeMap<(Spot, String), Place> {
    let mut places: BTreeMap<(Spot, String), Place> = BTreeMap::new();
    // A shape without a corner whose measures are bare numbers is too common to be compared.
    for shape in scene.shapes.iter().filter(|shape| shape.is_named || !shape.corner.is_empty()) {
        let is_in_one = scene.faces.iter().any(|face| face.size == shape.size && is_inside(shape, face));
        for face in scene.faces.iter().filter(|face| !is_inside(shape, face) && is_drawn_by(shape, face)) {
            let place = places.entry((shape.spot.clone(), shape.what.clone())).or_default();
            place.is_in_one |= is_in_one;
            let known = place.originals.entry(face.component.clone()).or_default();
            known.is_sure |= !face.is_default;
            known.has_corner |= face.corner.is_some();
            known.is_shared |= !shape.lets.is_disjoint(&face.lets);
        }
    }
    places
}

/// The finding of a place.
fn judged(line: usize, place: &Place) -> LineFinding {
    let names = named(place.originals.keys());
    let is_any_corner_unknown = place.originals.values().any(|known| !known.has_corner);
    if place.originals.len() > 1 && is_any_corner_unknown {
        let message = format!("same size as {names}, where a corner is unknown: which one should this call?");
        LineFinding::doubt(line, message)
    } else if place.originals.len() > 1 && place.is_in_one {
        let message =
            format!("same shape as {names}, in a component of that size too: should one component draw it for all?");
        LineFinding::doubt(line, message)
    } else if place.originals.len() > 1 {
        LineFinding::doubt(line, format!("same shape as {names}: which one should this call?"))
    } else if place.is_in_one {
        LineFinding::doubt(line, format!("same size as {names}, in a component of that size too: should it call it?"))
    } else if is_any_corner_unknown {
        LineFinding::doubt(line, format!("same size as {names}, whose corner is unknown: should this call it?"))
    } else if place.originals.values().any(|known| !known.is_sure) {
        LineFinding::doubt(line, format!("same shape as {names} with its default values: should this call it?"))
    } else if place.originals.values().any(|known| !known.is_shared) {
        LineFinding::doubt(line, format!("same numbers as {names}: should this call it?"))
    } else {
        LineFinding::new(line, format!("same shape as component {names}: call it"))
    }
}

impl Rule for RedrawnShape {
    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for RedrawnShape {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let scenes: Vec<Source<'files>> =
            files.iter().copied().filter(|source| extension(source.path) == Some("plm")).collect();
        let layers = Layers::new(maps, &scenes);
        let judged_by_scene = shapes_by_scene(maps, &scenes, |scene| {
            let places = gather(scene).into_iter();
            let judged = places.map(|(at, place)| {
                (layers.with_ways_out(judged(at.0.line, &place), &at.0.path, place.originals.keys()), at)
            });
            judged.collect::<Vec<_>>()
        });
        with_file_index(files, one_by_place(judged_by_scene.into_iter().flatten()))
    }
}
