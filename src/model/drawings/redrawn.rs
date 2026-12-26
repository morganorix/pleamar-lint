//! What each scene draws and moves, place by place, and the faces of the components it reaches:
//! what `redrawn-shape` and `redrawn-motion` judge.

use super::faces::{Declared, Face, Fill, Places, covered, face_of, is_round, is_shape, lets_of};
use super::measure::Env;
use super::reading::Drawn;
use super::{Candidate, Carriers, Lets, Outline, Spot, carrier_of, carriers, fixed_in, moves, outline_of, stacks_of};
use crate::core::parallel::map_all;
use crate::model::files::Files;
use crate::model::maps::Maps;
use crate::model::source::Source;
use crate::model::structure::{Construction, SceneMap, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

/// One animation at one place, as one scene sees it.
#[derive(Debug, Clone)]
pub(in crate::model) struct Seen {
    pub spot: Spot,
    /// The same for two places that do the same.
    pub what: String,
    /// The generic or shared component it is written in.
    pub carrier: Option<Candidate>,
}

/// The shapes one above the other at one place, as one scene sees them.
#[derive(Debug, Clone)]
pub(in crate::model) struct Shape<'files> {
    pub spot: Spot,
    /// Kind, measures and corner, as told.
    pub what: String,
    pub size: Vec<i64>,
    /// Empty when the corners are square.
    pub corner: Vec<i64>,
    pub fill: Fill,
    /// Whether one of its own measures, a zone apart, is written with a name.
    pub is_named: bool,
    /// The `let`s its size is written with.
    pub lets: Declared<'files>,
    /// The component it is written in.
    pub component: Option<String>,
}

/// The shapes of one scene and the faces of the components it reaches.
#[derive(Debug, Default)]
pub(in crate::model) struct ShapeScene<'files> {
    pub shapes: Vec<Shape<'files>>,
    pub faces: Vec<Face<'files>>,
}

/// The shapes of the file `path` whose measures are fixed, images apart.
fn shapes_of<'files>(lets: &mut Lets<'files, 'files>, path: &'files str, drawn: &'files Drawn) -> Vec<Shape<'files>> {
    let env = Env::new();
    let stacks = stacks_of(drawn, &mut fixed_in(lets, path, &env));
    let mut found = Vec::new();
    for mut stack in stacks.into_values() {
        stack.elements.retain(|element| is_shape(element));
        let outline = outline_of(&stack, &mut fixed_in(lets, path, &env));
        let Some(Outline { first, told, size, corner }) = outline else { continue };
        // An ellipse covers a square that its radius rounds.
        let corner = if is_round(first) { size.clone() } else { corner };
        let size = covered(first, size);
        let shapes = || stack.elements.iter().copied().filter(|element| !element.is_zone);
        let fill = Fill::of(shapes());
        let is_named = shapes().any(|element| element.is_named);
        let declared = lets_of(lets, path, shapes().flat_map(|element| &element.measures.size));
        let spot = Spot { path: path.to_owned(), line: first.line };
        let component = first.component.clone();
        found.push(Shape { spot, what: told, size, corner, fill, is_named, lets: declared, component });
    }
    found
}

/// What `seen` finds in each scene of the project whose scene files are `sources`.
fn by_scene<'sources, Found: Send>(
    maps: &Maps<'sources>,
    sources: &[Source<'sources>],
    seen: impl for<'files> Fn(
        &mut Lets<'files, 'files>,
        &'files Construction,
        &Carriers<'_>,
        &'files Files<'files>,
        &'files SceneMap,
    ) -> Found
    + Sync,
) -> Vec<Found> {
    // The libraries only tell why a component is never called: it is no carrier either way.
    let mapped = maps.of(sources, &BTreeSet::new());
    let (map, files) = (mapped.map(), mapped.files());
    let carriers = carriers(map);
    map_all(&map.scenes, |scene| {
        let mut lets = Lets { files, scene, seen: BTreeMap::new(), values: BTreeMap::new() };
        seen(&mut lets, map, &carriers, files, scene)
    })
}

/// What `judged` tells of the shapes and faces of each scene, those of generated files left out.
pub(in crate::model) fn shapes_by_scene<'sources, Found: Send>(
    maps: &Maps<'sources>,
    sources: &[Source<'sources>],
    judged: impl Fn(&ShapeScene<'_>) -> Found + Sync,
) -> Vec<Found> {
    by_scene(maps, sources, |lets, map, _, files, scene| {
        let mut found = ShapeScene::default();
        let mut places = Places::new();
        for path in &scene.files {
            let Some(drawn) = files.drawn.get(path.as_str()) else { continue };
            places.extend(drawn.components.keys().map(|name| (name.as_str(), path.as_str())));
            if !files.is_generated(path) {
                found.shapes.extend(shapes_of(lets, path, drawn));
            }
        }
        for unit in scene.reached.iter().filter_map(|unit| map.units.get(*unit)) {
            if !matches!(unit.kind, UnitKind::Component(_)) || files.is_generated(&unit.path) {
                continue;
            }
            let component = Candidate { name: unit.name.clone(), path: unit.path.clone(), line: unit.line };
            found.faces.extend(face_of(lets, &places, &unit.path, component));
        }
        judged(&found)
    })
}

/// The animations of each scene, those of generated files left out. The members of one group
/// (`lag.x`, `lag.y`) declared in one block are one animation.
pub(in crate::model) fn motions_by_scene<'sources>(
    maps: &Maps<'sources>,
    sources: &[Source<'sources>],
) -> Vec<Vec<Seen>> {
    by_scene(maps, sources, |lets, _, carriers, _, _| {
        let mut found: Vec<Seen> = Vec::new();
        let mut groups = BTreeMap::new();
        // What each member of each animation of `found` says.
        let mut parts: Vec<Vec<String>> = Vec::new();
        for (what, path, motion) in moves(lets) {
            if let Some(group) = &motion.group {
                let at = *groups.entry((path, motion.block, group.as_str())).or_insert(found.len());
                if let Some(members) = parts.get_mut(at) {
                    members.push(what);
                    continue;
                }
            }
            let spot = Spot { path: path.to_owned(), line: motion.line };
            let carrier = carrier_of(carriers, path, motion.component.as_deref());
            found.push(Seen { spot, what: String::new(), carrier });
            parts.push(vec![what]);
        }
        // The members are told in one order, whatever that they are written in.
        for (one, mut members) in found.iter_mut().zip(parts) {
            members.sort();
            one.what = members.join(" & ");
        }
        found
    })
}
