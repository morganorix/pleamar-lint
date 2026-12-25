//! What each scene draws and moves, place by place, with the generic or shared component that holds
//! the place: what `redrawn-shape` and `redrawn-motion` judge.

use super::{Candidate, Lets, Outline, Reads, Spot, carriers, fixed_in, moves, outline_of, stacks_of};
use crate::model::drawings::measure::Atom;
use crate::model::drawings::reading::{Drawn, Element};
use crate::model::rule::Source;
use crate::model::structure::{Construction, SceneMap, construction};
use crate::model::values::Files;
use std::collections::{BTreeMap, BTreeSet};

/// One shape or animation at one place, as one scene sees it.
#[derive(Debug, Clone)]
pub(in crate::model) struct Seen {
    pub spot: Spot,
    /// The same for two places that draw or do the same.
    pub what: String,
    /// The generic or shared component it is written in.
    pub carrier: Option<Candidate>,
    /// Its measures are only known by the default value of a parameter.
    pub by_default: bool,
}

/// The generic and shared components, by file and name.
type Carriers<'map> = BTreeMap<(&'map str, &'map str), usize>;

fn carrier_of(carriers: &Carriers<'_>, path: &str, component: Option<&str>) -> Option<Candidate> {
    let name = component?;
    let line = *carriers.get(&(path, name))?;
    Some(Candidate { name: name.to_owned(), path: path.to_owned(), line })
}

/// Whether a measure of `element` is written with a name.
fn is_named(element: &Element, reads: Reads) -> bool {
    let measures = reads(element);
    measures.size.iter().chain(measures.extent.values()).flatten().any(|atom| matches!(atom, Atom::Name(_)))
}

/// The shapes of the file `path` that may be compared. A shape without a corner whose measures are
/// bare numbers is too common to be compared.
fn shapes_of<'files>(
    lets: &mut Lets<'files, 'files>,
    carriers: &Carriers<'_>,
    path: &'files str,
    drawn: &'files Drawn,
) -> Vec<Seen> {
    let sure: Reads = |element| &element.measures;
    let defaulted: Reads = |element| &element.by_default;
    let mut fixed = fixed_in(lets, path);
    let mut found = Vec::new();
    let mut sure_lines = BTreeSet::new();
    for (reads, by_default) in [(sure, false), (defaulted, true)] {
        for stack in stacks_of(drawn, reads, &mut fixed).into_values() {
            let Some(Outline { first, told, has_corner }) = outline_of(&stack, reads, &mut fixed) else { continue };
            if !has_corner && !stack.elements.iter().any(|element| is_named(element, reads)) {
                continue;
            }
            let carrier = carrier_of(carriers, path, first.component.as_deref());
            // Only a component is compared by the default values of its parameters.
            if by_default && (carrier.is_none() || sure_lines.contains(&first.line)) {
                continue;
            }
            if !by_default {
                sure_lines.insert(first.line);
            }
            let spot = Spot { path: path.to_owned(), line: first.line };
            found.push(Seen { spot, what: told, carrier, by_default });
        }
    }
    found
}

/// What `seen` finds in each scene of the project whose scene files are `sources`.
fn by_scene(
    sources: &[Source<'_>],
    seen: impl for<'files> Fn(
        &mut Lets<'files, 'files>,
        &Carriers<'_>,
        &'files Files<'files>,
        &'files SceneMap,
    ) -> Vec<Seen>,
) -> Vec<Vec<Seen>> {
    // The libraries only tell why a component is never called: it is no carrier either way.
    let map: Construction = construction(sources, &BTreeSet::new());
    let files = Files::new(sources, &map);
    let carriers = carriers(&map);
    let each = map.scenes.iter().map(|scene| {
        let mut lets = Lets { files: &files, scene, seen: BTreeMap::new(), values: BTreeMap::new() };
        seen(&mut lets, &carriers, &files, scene)
    });
    each.collect()
}

fn is_generated(files: &Files<'_>, path: &str) -> bool {
    files.by_path.get(path).is_some_and(|file| file.is_generated)
}

/// The shapes of each scene, those of generated files left out.
pub(in crate::model) fn shapes_by_scene(sources: &[Source<'_>]) -> Vec<Vec<Seen>> {
    by_scene(sources, |lets, carriers, files, scene| {
        let mut found = Vec::new();
        for path in scene.files.iter().filter(|path| !is_generated(files, path)) {
            if let Some(drawn) = files.drawn.get(path.as_str()) {
                found.extend(shapes_of(lets, carriers, path, drawn));
            }
        }
        found
    })
}

/// The animations of each scene, those of generated files left out.
pub(in crate::model) fn motions_by_scene(sources: &[Source<'_>]) -> Vec<Vec<Seen>> {
    by_scene(sources, |lets, carriers, _, _| {
        let each = moves(lets).into_iter().map(|(what, path, motion)| Seen {
            spot: Spot { path: path.to_owned(), line: motion.line },
            what,
            carrier: carrier_of(carriers, path, motion.component.as_deref()),
            by_default: false,
        });
        each.collect()
    })
}
