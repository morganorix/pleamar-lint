//! The face of a component: the measures that its `size:` declares and the corner that covers them.

use super::measure::{Atom, Env};
use super::reading::{Component, Element};
use super::{Candidate, Lets, fixed_in, is_drawn};
use std::collections::{BTreeMap, BTreeSet};

/// How many calls are followed to find the corner of a face.
const CALLS: usize = 4;

/// Whether shapes are filled, ringed (`stroke:`) or both, one above the other.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::model) struct Fill {
    solid: bool,
    ring: bool,
}

impl Fill {
    pub(super) fn of<'element>(shapes: impl Iterator<Item = &'element Element>) -> Self {
        shapes.fold(Self::default(), |fill, shape| {
            let is_ring = shape.written.contains_key("stroke");
            Self { solid: fill.solid || !is_ring, ring: fill.ring || is_ring }
        })
    }

    /// Whether one is filled or ringed as the other is.
    pub(in crate::model) fn shares(self, other: Self) -> bool {
        (self.solid && other.solid) || (self.ring && other.ring)
    }
}

/// A `let`, by the file that declares it and its name.
pub(in crate::model) type Declared<'files> = BTreeSet<(&'files str, String)>;

/// The `let`s that `measures`, written in the file `path`, are written with.
pub(super) fn lets_of<'files, 'atoms>(
    lets: &mut Lets<'files, 'files>,
    path: &'files str,
    measures: impl Iterator<Item = &'atoms Vec<Atom>>,
) -> Declared<'files> {
    let names = measures.flatten().filter_map(|atom| if let Atom::Name(name) = atom { Some(name) } else { None });
    names.filter_map(|name| Some((lets.declaration(path, name)?.0, name.clone()))).collect()
}

/// Whether an ellipse is stretched: what it covers is then not its radius, and it is not a round one.
fn is_stretched(element: &Element) -> bool {
    let is_one = |scale: &String| {
        scale.split(',').all(|one| one.trim().parse::<f64>().is_ok_and(|value| (value - 1.0).abs() < f64::EPSILON))
    };
    element.kind == "ellipse" && element.written.get("scale").is_some_and(|scale| !is_one(scale))
}

/// Whether an element can be compared and tell a face: what an image holds makes it, not its size.
/// A stretched ellipse is not compared.
pub(super) fn is_shape(element: &Element) -> bool {
    element.kind != "image" && !is_stretched(element) && is_drawn(element)
}

/// Whether `element` is an ellipse of one radius.
pub(super) fn is_round(element: &Element) -> bool {
    element.kind == "ellipse" && element.measures.size.len() == 1
}

/// The size that an element of these `values` covers: twice its radius both ways for an ellipse.
pub(super) fn covered(element: &Element, values: Vec<i64>) -> Vec<i64> {
    match values.first() {
        Some(radius) if is_round(element) => vec![radius.saturating_mul(2); 2],
        _ => values,
    }
}

/// The measures of the corner of an element: an ellipse is rounded by its radius.
fn corner_measures(element: &Element) -> &[Vec<Atom>] {
    if is_round(element) { &element.measures.size } else { &element.measures.corner }
}

/// A component as what it declares to be.
#[derive(Debug, Clone)]
pub(in crate::model) struct Face<'files> {
    pub component: Candidate,
    /// The two measures of its `size:`.
    pub size: Vec<i64>,
    /// They are only known by the default value of a parameter.
    pub is_default: bool,
    /// Empty when square; nothing when it is not known.
    pub corner: Option<Vec<i64>>,
    /// Nothing when no shape tells it.
    pub fill: Option<Fill>,
    /// The `let`s its `size:` is written with.
    pub lets: Declared<'files>,
}

/// Where each component of the files of a scene is written.
pub(super) type Places<'files> = BTreeMap<&'files str, &'files str>;

/// The values of the parameters of `component`: those of `arguments`, by name or by rank, else the
/// default ones.
fn env_of<'files>(
    lets: &mut Lets<'files, 'files>,
    path: &'files str,
    component: &Component,
    arguments: &[(Option<&str>, Option<i64>)],
) -> Env {
    let mut env = Env::new();
    for (rank, (name, default)) in component.parameters.iter().enumerate() {
        let by_rank = || arguments.get(rank).filter(|(named, _)| named.is_none());
        let given = arguments.iter().find(|(named, _)| *named == Some(name.as_str())).or_else(by_rank);
        let value = match given {
            Some((_, value)) => *value,
            None => default
                .as_ref()
                .and_then(|atoms| fixed_in(lets, path, &env)(std::slice::from_ref(atoms)))
                .and_then(|found| found.first().copied()),
        };
        if let Some(value) = value {
            env.insert(name.clone(), value);
        }
    }
    env
}

/// The corner of `elements`: the first rounded one, square when all are known to be.
fn corner_of<'files>(
    lets: &mut Lets<'files, 'files>,
    path: &'files str,
    env: &Env,
    elements: &[&Element],
) -> Option<Vec<i64>> {
    let mut fixed = fixed_in(lets, path, env);
    let each: Vec<Option<Vec<i64>>> = elements.iter().map(|one| fixed(corner_measures(one))).collect();
    let rounded = each.iter().flatten().find(|corner| corner.iter().any(|one| *one != 0));
    match rounded {
        Some(corner) => Some(corner.clone()),
        None => each.iter().all(Option::is_some).then(Vec::new),
    }
}

/// The corner and fill that cover `size` in the component `name`: a shape of that size, else a
/// zone, else a component called with these measures.
fn covering<'files>(
    lets: &mut Lets<'files, 'files>,
    places: &Places<'files>,
    path: &'files str,
    name: &str,
    env: &Env,
    size: &[i64],
    calls: usize,
) -> Option<(Option<Vec<i64>>, Option<Fill>)> {
    let files = lets.files;
    let drawn = files.drawn.get(path)?;
    let at_size: Vec<&Element> = drawn
        .elements
        .iter()
        .filter(|one| one.component.as_deref() == Some(name) && is_shape(one))
        .filter(|one| {
            fixed_in(lets, path, env)(&one.measures.size).map(|found| covered(one, found)).as_deref() == Some(size)
        })
        .collect();
    let (zones, shapes): (Vec<&Element>, Vec<&Element>) = at_size.into_iter().partition(|one| one.is_zone);
    if !shapes.is_empty() {
        return Some((corner_of(lets, path, env, &shapes), Some(Fill::of(shapes.iter().copied()))));
    }
    if !zones.is_empty() {
        return Some((corner_of(lets, path, env, &zones), None));
    }
    let below = calls.checked_sub(1)?;
    for call in &drawn.components.get(name)?.calls {
        let Some((&callee, &there)) = places.get_key_value(call.name.as_str()) else { continue };
        let Some(component) = files.drawn.get(there).and_then(|drawn| drawn.components.get(callee)) else { continue };
        let arguments: Vec<(Option<&str>, Option<i64>)> = call
            .arguments
            .iter()
            .map(|(named, atoms)| {
                let value = fixed_in(lets, path, env)(std::slice::from_ref(atoms));
                (named.as_deref(), value.and_then(|found| found.first().copied()))
            })
            .collect();
        let mut given: Vec<i64> = arguments.iter().filter_map(|(_, value)| *value).collect();
        let is_given = size.iter().all(|one| {
            let found = given.iter().position(|other| other == one);
            found.map(|at| given.swap_remove(at)).is_some()
        });
        if !is_given {
            continue;
        }
        let env = env_of(lets, there, component, &arguments);
        if let Some(found) = covering(lets, places, there, callee, &env, size, below) {
            return Some(found);
        }
    }
    None
}

/// The face of `component`, written in the file `path`, or nothing when its `size:` is not two
/// measures that can be worked out.
pub(super) fn face_of<'files>(
    lets: &mut Lets<'files, 'files>,
    places: &Places<'files>,
    path: &'files str,
    component: Candidate,
) -> Option<Face<'files>> {
    let files = lets.files;
    let found = files.drawn.get(path)?.components.get(&component.name)?;
    if found.size.len() != 2 {
        return None;
    }
    let env = env_of(lets, path, found, &[]);
    let sure = fixed_in(lets, path, &Env::new())(&found.size);
    let is_default = sure.is_none();
    let size = sure.or_else(|| fixed_in(lets, path, &env)(&found.size))?;
    let (corner, fill) = covering(lets, places, path, &component.name, &env, &size, CALLS).unwrap_or((None, None));
    let declared = lets_of(lets, path, found.size.iter());
    Some(Face { component, size, is_default, corner, fill, lets: declared })
}
