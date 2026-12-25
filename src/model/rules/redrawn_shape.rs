//! `redrawn-shape`: a shape of the size and corner that a component declares to be (its `size:`),
//! written again in a scene that reaches that component: it would not follow a change of the
//! component. The corner of a component is that of its shape, its zone or the component it calls
//! at these measures. A fault when one component has this face with sure measures; a doubt when
//! several do, when its measures are only known by the default value of a parameter, when its corner
//! is not known, or when the shape is in a component of the same size. Never judged: the shapes of
//! the one component of that size, a component with a measure that cannot be worked out, a
//! generated file, a ring against a filled shape, and a shape without a corner whose measures are
//! bare numbers.

use crate::core::path::extension;
use crate::model::drawings::{Candidate, Face, Shape, ShapeScene, Spot, shapes_by_scene};
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::redrawn::{NoOptions, located, named};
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

/// What is known of the components whose face one place draws.
#[derive(Default)]
struct Place {
    /// For each one, whether its measures are sure and whether its corner is known.
    originals: BTreeMap<Candidate, (bool, bool)>,
    /// The place is in a component of the same size.
    is_in_one: bool,
}

/// Whether the shape is written in the component of `face`.
fn is_inside(shape: &Shape, face: &Face) -> bool {
    shape.spot.path == face.component.path && shape.component.as_ref() == Some(&face.component.name)
}

/// Whether `shape` draws what `face` declares.
fn is_drawn_by(shape: &Shape, face: &Face) -> bool {
    face.size == shape.size
        && face.corner.as_ref().is_none_or(|corner| *corner == shape.corner)
        && face.fill.is_none_or(|fill| fill.shares(shape.fill))
}

/// The places of one scene that draw the face of a component.
fn gather(scene: &ShapeScene, places: &mut BTreeMap<(Spot, String), Place>) {
    // A shape without a corner whose measures are bare numbers is too common to be compared.
    for shape in scene.shapes.iter().filter(|shape| shape.is_named || !shape.corner.is_empty()) {
        let is_in_one = scene.faces.iter().any(|face| face.size == shape.size && is_inside(shape, face));
        for face in scene.faces.iter().filter(|face| !is_inside(shape, face) && is_drawn_by(shape, face)) {
            let place = places.entry((shape.spot.clone(), shape.what.clone())).or_default();
            place.is_in_one |= is_in_one;
            let known = place.originals.entry(face.component.clone()).or_default();
            known.0 |= !face.is_default;
            known.1 |= face.corner.is_some();
        }
    }
}

/// The finding of a place.
fn judged(line: usize, place: &Place) -> LineFinding {
    let names = named(place.originals.keys());
    if place.originals.len() > 1 {
        LineFinding::doubt(line, format!("same shape as {names}: which one should this call?"))
    } else if place.is_in_one {
        LineFinding::doubt(line, format!("same size as {names}, in a component of that size too: should it call it?"))
    } else if place.originals.values().any(|(_, has_corner)| !has_corner) {
        LineFinding::doubt(line, format!("same size as {names}, whose corner is unknown: should this call it?"))
    } else if place.originals.values().any(|(is_sure, _)| !is_sure) {
        LineFinding::doubt(line, format!("same shape as {names} with its default values: should this call it?"))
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
        let scenes: Vec<Source<'_>> =
            files.iter().copied().filter(|source| extension(source.path) == Some("plm")).collect();
        let mut places = BTreeMap::new();
        for scene in shapes_by_scene(&scenes) {
            gather(&scene, &mut places);
        }
        let findings = places.into_iter().map(|((spot, _), place)| {
            let finding = judged(spot.line, &place);
            (spot.path, finding)
        });
        located(files, findings)
    }
}
