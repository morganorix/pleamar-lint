//! The drawings and animations a project writes several times, and whether generic components
//! exist for them, scene by scene (`docs/structure.md`). Nothing is read here and nothing is
//! written for the user.

mod faces;
mod measure;
mod reading;
mod redrawn;

pub(in crate::model) use faces::Face;
pub(in crate::model) use reading::{Drawn, drawn_by, written_of};
pub(in crate::model) use redrawn::{Seen, Shape, ShapeScene, motions_by_scene, shapes_by_scene};

use crate::model::structure::{Construction, Role, SceneMap, UnitKind};
use crate::model::values::{Answer, COMMON, Files, Unread};
use measure::{Atom, Env, shown, value_of};
use reading::{Element, Measures, Motion, VARYING, Word};
use std::collections::{BTreeMap, BTreeSet};

/// How deep a `let` may read other `let`s.
const DEPTH: usize = 12;

/// A place, the line of its first shape.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    /// The file, from the root of the project.
    pub path: String,
    /// Its line.
    pub line: usize,
}

/// A generic or shared component that already carries a drawing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Candidate {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// The line that declares it.
    pub line: usize,
}

/// Adds `value` unless it is there.
pub(in crate::model) fn push_new(found: &mut Vec<String>, value: &str) {
    if !found.iter().any(|one| one == value) {
        found.push(value.to_owned());
    }
}

/// One writing of a property by one layer of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Writing {
    /// As written.
    pub text: String,
    /// Whether the layer is a zone.
    pub is_zone: bool,
    /// The rank of the layer among the shapes of the place, or among its zones, in the order they are written.
    pub layer: usize,
    /// The names of values it reads that nothing around it declares.
    pub reads: Vec<String>,
}

/// What is written at one place of a drawing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    /// The state of the scene read at this place.
    pub reads: Vec<String>,
    /// The block of its file that holds it.
    pub block: usize,
    /// `at:` or `from:`, as written.
    pub position: Option<String>,
    /// Each property of its shapes and zones, layer by layer.
    pub written: BTreeMap<String, Vec<Writing>>,
}

/// One drawing written at three places or more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawing {
    /// Kind, measures and corner, as told.
    pub shape: String,
    /// Its places.
    pub places: Vec<Spot>,
    /// What each place writes, in the order of `places`.
    pub sites: Vec<Site>,
    /// What differs between them.
    pub varies: Vec<&'static str>,
    /// The state of the scene they read.
    pub reads: Vec<String>,
    /// The components that carry it.
    pub candidates: Vec<Candidate>,
}

/// One animation written at three places or more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animation {
    /// Its spring.
    pub spring: String,
    /// Its places.
    pub places: Vec<Spot>,
    /// The state of the scene they read.
    pub reads: Vec<String>,
}

/// What one scene writes several times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneDrawings {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// A test, an example or a prototype.
    pub aside: bool,
    /// Whether generic components are there for what it repeats.
    pub answer: Answer,
    /// The most copied first.
    pub drawings: Vec<Drawing>,
    /// The most copied first.
    pub animations: Vec<Animation>,
    /// Every comparable drawing, repeated or not.
    drawn: BTreeSet<String>,
}

/// The judgement of a project: that of its main scenes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawings {
    /// Every scene, the main ones first.
    pub scenes: Vec<SceneDrawings>,
    /// The gravest answer of the main scenes.
    pub answer: Answer,
    /// Repeated drawings; scenes that share no file are counted apart.
    pub repeated: usize,
    /// Their places.
    pub places: usize,
    /// Generic components the main scenes reach.
    pub generics: usize,
    /// Drawings also written in scenes that share no file with those that repeat them.
    pub apart: usize,
}

/// A value with the depth it needs, or the depth that was not enough to find one.
type Worth = Result<(i64, usize), usize>;

impl Files<'_> {
    /// Whether the file `path` says that it is generated.
    fn is_generated(&self, path: &str) -> bool {
        self.by_path.get(path).is_some_and(|file| file.is_generated)
    }

    /// The first file of `seen` that declares a `let` called `name`, with what it holds.
    fn let_among<'of>(&'of self, name: &str, seen: &[&'of str]) -> Option<(&'of str, &'of Vec<Atom>)> {
        seen.iter()
            .find_map(|file| self.drawn.get(*file).and_then(|drawn| drawn.lets.get(name)).map(|atoms| (*file, atoms)))
    }

    /// The file of the `let` that `name` means in `path`, in the scene that reaches `scene_files`.
    pub(in crate::model) fn let_file<'of>(
        &'of self,
        path: &str,
        name: &str,
        scene_files: &'of [String],
    ) -> Option<&'of str> {
        self.let_among(name, &self.sees(path, scene_files)).map(|(file, _)| file)
    }
}

/// The values of the `let`s as one scene sees them, each looked up once.
struct Lets<'scene, 'files> {
    files: &'files Files<'files>,
    scene: &'scene SceneMap,
    /// The files that each file sees.
    seen: BTreeMap<&'scene str, Vec<&'scene str>>,
    /// The value of each name in each file with the depth it needs, or the depth that was not
    /// enough: a lookup answers the same whatever was asked before it.
    values: BTreeMap<(&'scene str, String), Worth>,
}

impl<'scene, 'files: 'scene> Lets<'scene, 'files> {
    /// The file and the atoms of the `let` that `name` means in `path`.
    fn declaration(&mut self, path: &'scene str, name: &str) -> Option<(&'scene str, &'scene Vec<Atom>)> {
        let (files, scene) = (self.files, self.scene);
        let seen = self.seen.entry(path).or_insert_with(|| files.sees(path, &scene.files));
        files.let_among(name, seen)
    }

    /// The value of the `let` that `name` means in `path`.
    fn value(&mut self, path: &'scene str, name: &str, depth: usize) -> Option<i64> {
        self.worth(path, name, depth).map(|(value, _)| value)
    }

    /// The same, with the depth that working it out needs.
    fn worth(&mut self, path: &'scene str, name: &str, depth: usize) -> Option<(i64, usize)> {
        let below = depth.checked_sub(1)?;
        match self.values.get(&(path, name.to_owned())) {
            Some(&Ok((value, needed))) => return (needed <= depth).then_some((value, needed)),
            Some(&Err(tried)) if depth <= tried => return None,
            _ => {}
        }
        let mut needed = 1;
        let value = self.declaration(path, name).and_then(|(file, atoms)| {
            value_of(atoms, &Env::new(), |one| {
                let (value, deeper) = self.worth(file, one, below)?;
                if deeper >= needed {
                    needed = deeper + 1;
                }
                Some(value)
            })
        });
        self.values.insert((path, name.to_owned()), value.map(|value| (value, needed)).ok_or(depth));
        value.map(|value| (value, needed))
    }
}

/// The most `let`s that are replaced by what they hold in one word of an animation.
const ROOM: usize = 64;

/// Shapes and zones of one block, at one position and of one size.
struct Layers<'drawn> {
    /// The values of the measures, or nothing when one of them is not fixed.
    size: Option<Vec<i64>>,
    elements: Vec<&'drawn Element>,
}

/// One place where a comparable drawing is written.
struct Copy<'drawn> {
    spot: Spot,
    component: Option<&'drawn str>,
    site: Site,
    /// What each of [`VARYING`] says there.
    varying: Vec<String>,
    reads: BTreeSet<&'drawn str>,
    is_generated: bool,
}

/// The measures of a shape beside its size (`width 2, span 90`), empty when it has none; nothing
/// when one of them is not fixed.
fn extent_of(shape: &Measures, fixed: &mut impl FnMut(&[Vec<Atom>]) -> Option<Vec<i64>>) -> Option<String> {
    let mut found = Vec::new();
    for name in ["width", "span"] {
        let Some(atoms) = shape.extent.get(name) else { continue };
        let value = fixed(std::slice::from_ref(atoms))?;
        found.push(format!("{name} {}", shown(*value.first()?)));
    }
    Some(found.join(", "))
}

/// The values of `measures` as the file `path` sees them, `env` giving those of parameters.
fn fixed_in<'lets, 'files>(
    lets: &'lets mut Lets<'files, 'files>,
    path: &'files str,
    env: &'lets Env,
) -> impl FnMut(&[Vec<Atom>]) -> Option<Vec<i64>> + 'lets {
    move |measures| measures.iter().map(|atoms| value_of(atoms, env, |name| lets.value(path, name, DEPTH))).collect()
}

/// Whether `element` draws something: a layout without a fill does not.
fn is_drawn(element: &Element) -> bool {
    !matches!(element.kind.as_str(), "row" | "column") || element.written.contains_key("fill")
}

/// The elements of `drawn` that are one above the other, by block, position and size.
fn stacks_of<'drawn>(
    drawn: &'drawn Drawn,
    fixed: &mut impl FnMut(&[Vec<Atom>]) -> Option<Vec<i64>>,
) -> BTreeMap<(usize, &'drawn str, String), Layers<'drawn>> {
    let mut stacks: BTreeMap<(usize, &str, String), Layers<'drawn>> = BTreeMap::new();
    for (number, element) in drawn.elements.iter().enumerate() {
        if element.measures.size.is_empty() || !is_drawn(element) {
            continue;
        }
        let size = fixed(&element.measures.size);
        let same = size.as_ref().map_or_else(|| element.size_written.clone(), |found| format!("{found:?}"));
        // Without a written position nothing says that two shapes are one above the other.
        let (position, same) = match &element.position {
            Some(position) => (position.as_str(), same),
            None => ("", format!("{same}#{number}")),
        };
        let stack =
            stacks.entry((element.block, position, same)).or_insert_with(|| Layers { size, elements: Vec::new() });
        stack.elements.push(element);
    }
    stacks
}

/// Kind, measures and corner of a stack that draws.
struct Outline<'drawn> {
    first: &'drawn Element,
    told: String,
    size: Vec<i64>,
    /// Empty when the corners are square.
    corner: Vec<i64>,
}

/// The outline of `stack`, or nothing when it draws nothing or a measure is not fixed.
fn outline_of<'drawn>(
    stack: &Layers<'drawn>,
    fixed: &mut impl FnMut(&[Vec<Atom>]) -> Option<Vec<i64>>,
) -> Option<Outline<'drawn>> {
    let shapes: Vec<&Element> = stack.elements.iter().copied().filter(|element| !element.is_zone).collect();
    let (first, size) = (shapes.first().copied()?, stack.size.as_ref()?);
    let corners = shapes.iter().map(|shape| fixed(&shape.measures.corner)).collect::<Option<Vec<_>>>()?;
    let extents = shapes.iter().map(|shape| extent_of(&shape.measures, fixed)).collect::<Option<BTreeSet<_>>>()?;
    let corner = corners.into_iter().find(|corner| corner.iter().any(|one| *one != 0)).unwrap_or_default();
    let measures = |values: &[i64]| values.iter().map(|one| shown(*one)).collect::<Vec<_>>().join(", ");
    let radius = if first.written.contains_key("size") { "" } else { "radius " };
    let told_corner = if corner.is_empty() { String::new() } else { format!(", corner {}", measures(&corner)) };
    let extents = extents.into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(" + ");
    let extents = if extents.is_empty() { extents } else { format!(", {extents}") };
    let told = format!("{} {radius}{}{extents}{told_corner}", first.kind, measures(size));
    Some(Outline { first, told, size: size.clone(), corner })
}

/// The places of the file `path`, each with its drawing.
fn copies_of<'drawn>(
    lets: &mut Lets<'drawn, 'drawn>,
    path: &'drawn str,
    drawn: &'drawn Drawn,
) -> Vec<(String, Copy<'drawn>)> {
    let files = lets.files;
    let env = Env::new();
    let mut fixed = fixed_in(lets, path, &env);
    let stacks = stacks_of(drawn, &mut fixed);
    let is_generated = files.is_generated(path);
    let mut found = Vec::new();
    for ((block, position, _), stack) in stacks {
        let Some(Outline { first, told: shape, corner, .. }) = outline_of(&stack, &mut fixed) else { continue };
        if corner.is_empty() && stack.elements.len() < 2 {
            continue;
        }
        let varying = VARYING
            .iter()
            .map(|(_, names)| {
                let each = stack.elements.iter().flat_map(|element| {
                    names
                        .iter()
                        .filter_map(|name| element.written.get(*name).map(|written| format!("{name} {written}")))
                });
                each.collect::<Vec<_>>().join(";")
            })
            .collect();
        let spot = Spot { path: path.to_owned(), line: first.line };
        let mut written: BTreeMap<String, Vec<Writing>> = BTreeMap::new();
        let (mut shapes, mut zones) = (0, 0);
        for element in &stack.elements {
            let next = if element.is_zone { &mut zones } else { &mut shapes };
            let (is_zone, layer) = (element.is_zone, *next);
            *next += 1;
            for (name, text) in &element.written {
                let reads = element.reads_of.get(name).cloned().unwrap_or_default();
                written.entry(name.clone()).or_default().push(Writing { text: text.clone(), is_zone, layer, reads });
            }
        }
        let position = (!position.is_empty()).then(|| position.to_owned());
        // The state is told once the scene is known.
        let there = Site { block, position, written, reads: Vec::new() };
        let reads = stack.elements.iter().flat_map(|element| element.reads.iter().map(String::as_str)).collect();
        found.push((
            shape,
            Copy { spot, component: first.component.as_deref(), site: there, varying, reads, is_generated },
        ));
    }
    found
}

/// The names of the state among `reads`, a dotted one by its longest known start.
fn state_read<'reads>(scene: &SceneMap, reads: impl Iterator<Item = &'reads str>) -> Vec<String> {
    let known = reads.filter_map(|read| {
        let mut starts = std::iter::successors(Some(read), |one| one.rsplit_once('.').map(|(start, _)| start));
        starts.find(|one| scene.state.contains(*one))
    });
    let found: BTreeSet<&str> = known.collect();
    found.into_iter().map(str::to_owned).collect()
}

/// The generic and shared components of a project, by file and name, with their lines.
type Carriers<'map> = BTreeMap<(&'map str, &'map str), usize>;

/// The generic or shared component that `component` of the file `path` is.
fn carrier_of(carriers: &Carriers<'_>, path: &str, component: Option<&str>) -> Option<Candidate> {
    let name = component?;
    let line = *carriers.get(&(path, name))?;
    Some(Candidate { name: name.to_owned(), path: path.to_owned(), line })
}

/// The generic and shared components of `map`.
fn carriers(map: &Construction) -> Carriers<'_> {
    let units = map
        .units
        .iter()
        .filter(|unit| matches!(unit.kind, UnitKind::Component(Role::Generic { .. } | Role::Shared { .. })));
    units.map(|unit| ((unit.path.as_str(), unit.name.as_str()), unit.line)).collect()
}

/// The generic components a scene reaches (their numbers).
fn generics_of<'map>(map: &'map Construction, scene: &'map SceneMap) -> impl Iterator<Item = usize> + 'map {
    scene.reached.iter().copied().filter(|unit| {
        map.units.get(*unit).is_some_and(|unit| matches!(unit.kind, UnitKind::Component(Role::Generic { .. })))
    })
}

/// The repeated drawings among `copies`, and whether generated files hide one.
fn repeated(
    scene: &SceneMap,
    carriers: &Carriers<'_>,
    copies: BTreeMap<String, Vec<Copy<'_>>>,
) -> (Vec<Drawing>, bool) {
    let mut found = Vec::new();
    let mut is_hidden = false;
    for (shape, all) in copies {
        let mut originals: BTreeMap<Candidate, Vec<Copy<'_>>> = BTreeMap::new();
        let (mut counted, mut generated) = (Vec::new(), 0);
        for copy in all {
            let carrier = carrier_of(carriers, &copy.spot.path, copy.component);
            match carrier {
                Some(carrier) if !copy.is_generated => originals.entry(carrier).or_default().push(copy),
                Some(_) => {}
                None if copy.is_generated => generated += 1,
                None => counted.push(copy),
            }
        }
        // One component that carries the drawing is its original; several are copies.
        let is_copied = originals.len() > 1;
        let mut candidates = Vec::new();
        for (candidate, inside) in originals {
            candidates.push(candidate);
            if is_copied {
                counted.extend(inside);
            }
        }
        if counted.len() < COMMON {
            is_hidden |= counted.len() + generated >= COMMON;
            continue;
        }
        counted.sort_by(|first, second| first.spot.cmp(&second.spot));
        let varies = VARYING.iter().enumerate().filter(|(at, _)| {
            let each: BTreeSet<Option<&String>> = counted.iter().map(|copy| copy.varying.get(*at)).collect();
            each.len() > 1
        });
        found.push(Drawing {
            varies: varies.map(|(_, (name, _))| *name).collect(),
            reads: state_read(scene, counted.iter().flat_map(|copy| copy.reads.iter().copied())),
            places: counted.iter().map(|copy| copy.spot.clone()).collect(),
            sites: counted
                .into_iter()
                .map(|copy| Site { reads: state_read(scene, copy.reads.into_iter()), ..copy.site })
                .collect(),
            candidates,
            shape,
        });
    }
    // A stable sort: the shapes come sorted.
    found.sort_by_key(|drawing| std::cmp::Reverse(drawing.places.len()));
    (found, is_hidden)
}

/// What one word of an animation says, the same for two places that do the same. A `let` is told
/// by what it holds, `room` names deep at most: beyond, its name stays written.
fn said<'scene>(
    lets: &mut Lets<'scene, 'scene>,
    path: &'scene str,
    word: &Word,
    depth: usize,
    room: &mut usize,
) -> String {
    match word {
        Word::Written(written) => written.clone(),
        Word::Own => "_".to_owned(),
        Word::Local(atoms, text, name) => match value_of(atoms, &Env::new(), |name| lets.value(path, name, DEPTH)) {
            Some(value) => shown(value),
            None => match depth.checked_sub(1) {
                Some(below) => held(lets, path, text, below, room),
                None => name.clone(),
            },
        },
        Word::Name(name) if !state_read(lets.scene, std::iter::once(name.as_str())).is_empty() => "_".to_owned(),
        Word::Name(name) => {
            if let Some(value) = lets.value(path, name, DEPTH) {
                return shown(value);
            }
            let files = lets.files;
            let text = lets
                .declaration(path, name)
                .and_then(|(file, _)| Some((file, files.drawn.get(file)?.texts.get(name)?)));
            match (text, depth.checked_sub(1), room.checked_sub(1)) {
                (Some((file, text)), Some(below), Some(left)) => {
                    *room = left;
                    held(lets, file, text, below, room)
                }
                _ => name.clone(),
            }
        }
    }
}

/// The words a `let` holds, in parentheses when there are several.
fn held<'scene>(
    lets: &mut Lets<'scene, 'scene>,
    path: &'scene str,
    text: &[Word],
    depth: usize,
    room: &mut usize,
) -> String {
    let each: Vec<String> = text.iter().map(|word| said(lets, path, word, depth, room)).collect();
    if let [one] = each.as_slice() { one.clone() } else { format!("( {} )", each.join(" ")) }
}

/// Each animation of the files of a scene, with what it says.
fn moves<'scene>(lets: &mut Lets<'scene, 'scene>) -> Vec<(String, &'scene str, &'scene Motion)> {
    let (files, scene) = (lets.files, lets.scene);
    let mut found = Vec::new();
    for path in &scene.files {
        if files.is_generated(path) {
            continue;
        }
        for motion in files.drawn.get(path.as_str()).into_iter().flat_map(|drawn| &drawn.motions) {
            let words: Vec<String> =
                motion.words.iter().map(|word| said(lets, path, word, DEPTH, &mut { ROOM })).collect();
            found.push((format!("{} ~{}", words.join(" "), motion.spring), path.as_str(), motion));
        }
    }
    found
}

/// The animations written three times or more in the files of a scene.
fn animations<'scene>(lets: &mut Lets<'scene, 'scene>) -> Vec<Animation> {
    let scene = lets.scene;
    let mut found: BTreeMap<String, (&str, Vec<Spot>, BTreeSet<&str>)> = BTreeMap::new();
    for (key, path, motion) in moves(lets) {
        let one = found.entry(key).or_insert_with(|| (&motion.spring, Vec::new(), BTreeSet::new()));
        one.1.push(Spot { path: path.to_owned(), line: motion.line });
        one.2.extend(motion.reads.iter().map(String::as_str));
    }
    let mut found: Vec<Animation> = found
        .into_values()
        .filter(|(_, places, _)| places.len() >= COMMON)
        .map(|(spring, mut places, reads)| {
            places.sort();
            Animation { spring: spring.to_owned(), places, reads: state_read(scene, reads.into_iter()) }
        })
        .collect();
    found.sort_by(|first, second| {
        second.places.len().cmp(&first.places.len()).then_with(|| first.places.cmp(&second.places))
    });
    found
}

/// What one scene writes several times.
fn scene_drawings<'scene>(
    files: &'scene Files<'scene>,
    map: &Construction,
    scene: &'scene SceneMap,
    carriers: &Carriers<'_>,
) -> Option<SceneDrawings> {
    let unit = map.units.get(scene.scene)?;
    let mut copies: BTreeMap<String, Vec<Copy<'_>>> = BTreeMap::new();
    let mut lets = Lets { files, scene, seen: BTreeMap::new(), values: BTreeMap::new() };
    for path in &scene.files {
        if let Some(drawn) = files.drawn.get(path.as_str()) {
            for (shape, copy) in copies_of(&mut lets, path, drawn) {
                copies.entry(shape).or_default().push(copy);
            }
        }
    }
    let drawn = copies.keys().cloned().collect();
    let (drawings, is_hidden) = repeated(scene, carriers, copies);
    let has_generics = generics_of(map, scene).next().is_some();
    let answer = Answer::of_scene(
        !drawings.is_empty(),
        has_generics,
        Unread { has_missing: !scene.missing.is_empty(), is_hidden, has_ignored: !scene.ignored.is_empty() },
    );
    Some(SceneDrawings {
        name: unit.name.clone(),
        path: unit.path.clone(),
        aside: scene.aside,
        answer,
        drawings,
        animations: animations(&mut lets),
        drawn,
    })
}

/// The judgement of the drawings of the project whose map is `map` and whose files are `files`.
pub(in crate::model) fn drawings(files: &Files<'_>, map: &Construction) -> Drawings {
    let carriers = carriers(map);
    let scenes: Vec<SceneDrawings> =
        map.scenes.iter().filter_map(|scene| scene_drawings(files, map, scene, &carriers)).collect();
    let main: Vec<&SceneMap> = map.scenes.iter().filter(|scene| !scene.aside).collect();
    let judged: Vec<&SceneDrawings> = scenes.iter().filter(|scene| !scene.aside).collect();
    let joined = map.groups();
    let groups: Vec<Option<usize>> =
        judged.iter().map(|scene| joined.iter().position(|files| files.contains(scene.path.as_str()))).collect();
    let mut shapes = BTreeSet::new();
    // A place that two scenes reach counts once; two on one line are two.
    let mut places: BTreeMap<(&str, &Spot), usize> = BTreeMap::new();
    for (group, scene) in groups.iter().zip(&judged) {
        for drawing in &scene.drawings {
            shapes.insert((*group, drawing.shape.as_str()));
            let mut here: BTreeMap<&Spot, usize> = BTreeMap::new();
            for spot in &drawing.places {
                *here.entry(spot).or_default() += 1;
            }
            places.extend(here.into_iter().map(|(spot, count)| ((drawing.shape.as_str(), spot), count)));
        }
    }
    let apart: BTreeSet<&str> = shapes
        .iter()
        .filter(|(group, shape)| {
            groups.iter().zip(&judged).any(|(other, scene)| other != group && scene.drawn.contains(*shape))
        })
        .map(|(_, shape)| *shape)
        .collect();
    let mut answer = Answer::of_project(&judged.iter().map(|scene| scene.answer).collect::<Vec<_>>());
    if map.is_skewed && answer != Answer::Bypassed {
        answer = Answer::ToCheck;
    }
    let generics: BTreeSet<usize> = main.iter().flat_map(|scene| generics_of(map, scene)).collect();
    Drawings {
        answer,
        repeated: shapes.len(),
        places: places.values().sum(),
        generics: generics.len(),
        apart: apart.len(),
        scenes,
    }
}
