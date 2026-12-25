//! What each scene draws and moves, place by place, and the faces of the components it reaches:
//! what `redrawn-shape` and `redrawn-motion` judge.

use super::faces::{Face, Fill, Places, face_of};
use super::measure::Env;
use super::reading::Drawn;
use super::{Candidate, Carriers, Lets, Outline, Spot, carrier_of, carriers, fixed_in, moves, outline_of, stacks_of};
use crate::model::rule::Source;
use crate::model::structure::{Construction, SceneMap, UnitKind, construction};
use crate::model::values::Files;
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
pub(in crate::model) struct Shape {
    pub spot: Spot,
    /// Kind, measures and corner, as told.
    pub what: String,
    pub size: Vec<i64>,
    /// Empty when the corners are square.
    pub corner: Vec<i64>,
    pub fill: Fill,
    /// Whether one of its measures is written with a name.
    pub is_named: bool,
    /// The component it is written in.
    pub component: Option<String>,
}

/// The shapes of one scene and the faces of the components it reaches.
#[derive(Debug, Default)]
pub(in crate::model) struct ShapeScene {
    pub shapes: Vec<Shape>,
    pub faces: Vec<Face>,
}

/// The shapes of the file `path` whose measures are fixed.
fn shapes_of<'files>(lets: &mut Lets<'files, 'files>, path: &'files str, drawn: &'files Drawn) -> Vec<Shape> {
    let env = Env::new();
    let mut fixed = fixed_in(lets, path, &env);
    let mut found = Vec::new();
    for stack in stacks_of(drawn, &mut fixed).into_values() {
        let Some(Outline { first, told, size, corner }) = outline_of(&stack, &mut fixed) else { continue };
        let fill = Fill::of(stack.elements.iter().copied().filter(|element| !element.is_zone));
        let is_named = stack.elements.iter().any(|element| element.is_named);
        let spot = Spot { path: path.to_owned(), line: first.line };
        found.push(Shape { spot, what: told, size, corner, fill, is_named, component: first.component.clone() });
    }
    found
}

/// What `seen` finds in each scene of the project whose scene files are `sources`.
fn by_scene<Found>(
    sources: &[Source<'_>],
    seen: impl for<'files> Fn(
        &mut Lets<'files, 'files>,
        &'files Construction,
        &Carriers<'_>,
        &'files Files<'files>,
        &'files SceneMap,
    ) -> Found,
) -> Vec<Found> {
    // The libraries only tell why a component is never called: it is no carrier either way.
    let map: Construction = construction(sources, &BTreeSet::new());
    let files = Files::new(sources, &map);
    let carriers = carriers(&map);
    let each = map.scenes.iter().map(|scene| {
        let mut lets = Lets { files: &files, scene, seen: BTreeMap::new(), values: BTreeMap::new() };
        seen(&mut lets, &map, &carriers, &files, scene)
    });
    each.collect()
}

/// The shapes and faces of each scene, those of generated files left out.
pub(in crate::model) fn shapes_by_scene(sources: &[Source<'_>]) -> Vec<ShapeScene> {
    by_scene(sources, |lets, map, _, files, scene| {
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
        found
    })
}

/// The animations of each scene, those of generated files left out. The members of one group
/// (`lag.x`, `lag.y`) declared in one block are one animation.
pub(in crate::model) fn motions_by_scene(sources: &[Source<'_>]) -> Vec<Vec<Seen>> {
    by_scene(sources, |lets, _, carriers, _, _| {
        let mut found: Vec<Seen> = Vec::new();
        let mut groups = BTreeMap::new();
        for (what, path, motion) in moves(lets) {
            if let Some(group) = &motion.group {
                let at = *groups.entry((path, motion.block, group.as_str())).or_insert(found.len());
                if let Some(one) = found.get_mut(at) {
                    one.what = format!("{} & {what}", one.what);
                    continue;
                }
            }
            let spot = Spot { path: path.to_owned(), line: motion.line };
            let carrier = carrier_of(carriers, path, motion.component.as_deref());
            found.push(Seen { spot, what, carrier });
        }
        found
    })
}
