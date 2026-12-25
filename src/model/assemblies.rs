//! Stage 3: the same sequence of calls to two different components or more, next to each other in
//! one block, written three times or more (`docs/structure.md`). Data only.

use crate::core::plm::{Kind, Token, name_of};
use crate::model::blocks::{Call, Reader, Written, walk};
use crate::model::drawings::{Spot, written_of};
use crate::model::rule::Source;
use crate::model::rules::scenes::{between_commas, bracketed, names_in, root_of};
use crate::model::structure::{Construction, Role, SceneMap, UnitKind};
use crate::model::triage::{Found, LeftOnPurpose, Position, Sorted, markers_of, order, sorted, stroke_units, unused};
use crate::model::values::{Answer, COMMON, Files, Unread};
use std::collections::{BTreeMap, BTreeSet};

/// One argument of one call: its position or name, and what is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Argument {
    label: String,
    text: String,
    /// The names it reads.
    names: Vec<String>,
}

/// What a generic or shared component writes, to tell whether it is the original of a sequence.
#[derive(Debug, Default)]
struct Body {
    /// Its parameters, and the `let` of its body that read one.
    parameters: BTreeSet<String>,
    /// How many calls it writes, at any depth.
    calls: usize,
    /// It writes something else that is seen or acts: a shape, a zone, a rule…
    has_more: bool,
}

/// The blocks that only arrange what they hold.
const ARRANGING_BLOCKS: [&str; 3] = ["row", "column", "group"];

/// The properties that only arrange, in such a block or in the body of a component.
const ARRANGING_PROPERTIES: [&str; 4] = ["size", "gap", "align", "padding"];

/// What stands for what a call holds between braces.
const BETWEEN_BRACES: &str = "block between braces";

/// A call in a block.
#[derive(Debug, Clone)]
struct Item {
    /// The component: the unit it calls, else the name as written.
    key: String,
    name: String,
    spot: Spot,
    arguments: Vec<Argument>,
}

/// The names that `value` reads, those in its texts included, each cut at its first dot.
fn names_of(value: &[Token]) -> Vec<String> {
    let names = names_in(value).into_iter();
    names.map(|name| root_of(&name).to_owned()).collect()
}

/// Calls that follow one another in one block.
#[derive(Debug, Clone)]
struct Run {
    /// The generic or shared component that writes them.
    carrier: Option<usize>,
    is_generated: bool,
    items: Vec<Item>,
}

/// A sequence written three times or more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// The components called, in order.
    pub calls: Vec<String>,
    /// The line of the first call of each place.
    pub places: Vec<Spot>,
    /// What is written differently from one place to another.
    pub varies: Vec<String>,
    /// What is written alike at every place.
    pub fixed: Vec<String>,
    /// The component whose own body is the original, when one is.
    pub original: Option<String>,
    /// The file of that original.
    pub original_in: Option<String>,
    /// The component whose body writes this sequence alone but with values of its own, when one
    /// does and no original.
    pub near: Option<Near>,
    /// The files of the components called, for those that are of the project, each with the
    /// surname that the calls give it (`menu.Row`).
    pub from: Vec<(String, Option<String>)>,
    /// The calls of the other cuts of the same lines, told here only.
    pub folded: Vec<Vec<String>>,
}

/// A component that may play the role of a sequence without being its original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Near {
    pub name: String,
    /// The arguments that it does not take from a parameter nor write as every place does.
    pub own_values: Vec<String>,
}

/// The other cuts folded into a sequence, as they are said of it.
#[must_use]
pub fn folded_note(folded: &[Vec<String>]) -> Option<String> {
    let cuts: Vec<String> = folded.iter().map(|calls| calls.join(" + ")).collect();
    let what = if cuts.len() == 1 { "cut" } else { "cuts" };
    (!cuts.is_empty()).then(|| format!("{} other {what} of these lines folded here: {}", cuts.len(), cuts.join("; ")))
}

/// What one scene assembles several times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneAssemblies {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// A test, an example or a prototype.
    pub aside: bool,
    /// Whether a shared component that calls others is there.
    pub answer: Answer,
    /// The most written first.
    pub sequences: Vec<Sequence>,
}

/// The sequences of the project.
#[derive(Debug, Clone, Default)]
pub struct Assemblies {
    /// Those of each scene, in the order of the map.
    pub scenes: Vec<SceneAssemblies>,
    /// Those of the main scenes, each once.
    pub told: Vec<Sequence>,
    /// How many sequences of the main scenes only assemble strokes.
    pub strokes_only: usize,
    /// Those of the main scenes that a comment leaves.
    pub left_on_purpose: Vec<LeftOnPurpose>,
    /// The comments that leave no told sequence.
    pub unused_markers: Vec<Spot>,
}

/// The calls of each line of each file.
pub(in crate::model) type Sites<'map> = BTreeMap<(&'map str, usize, &'map str), Option<usize>>;

fn arguments_of(statement: &[Token]) -> Vec<Argument> {
    let inside = bracketed(statement.get(1..).unwrap_or_default());
    let mut found = Vec::new();
    for (at, argument) in between_commas(inside).into_iter().filter(|one| !one.is_empty()).enumerate() {
        let is_named = argument.get(1).is_some_and(|token| token.kind == Kind::Mark(":"));
        let (label, value) = match (is_named, name_of(argument.first())) {
            (true, Some(name)) => (format!("`{name}:`"), argument.get(2..).unwrap_or_default()),
            _ => (format!("argument {}", at + 1), argument),
        };
        found.push(Argument { label, text: written_of(value), names: names_of(value) });
    }
    let after = if statement.get(1).is_some_and(|token| token.kind == Kind::Mark("(")) {
        statement.get(inside.len() + 3..).unwrap_or_default()
    } else {
        statement.get(1..).unwrap_or_default()
    };
    if !after.is_empty() {
        found.push(Argument { label: "what follows".to_owned(), text: written_of(after), names: names_of(after) });
    }
    found
}

/// The parameters of the declaration `component Name(a: number, …)`.
fn parameters_of(declaration: &[Token]) -> BTreeSet<String> {
    let after = declaration.get(2..).unwrap_or_default();
    if after.first().is_none_or(|token| token.kind != Kind::Mark("(")) {
        return BTreeSet::new();
    }
    let each = between_commas(bracketed(after)).into_iter();
    each.filter_map(|one| name_of(one.first()).map(str::to_owned)).collect()
}

impl Body {
    /// Reads one statement of the body that is not a component call.
    fn read(&mut self, statement: &[Token], ends: Option<&str>) {
        let Some(head) = name_of(statement.first()) else {
            self.has_more |= !statement.is_empty();
            return;
        };
        if head == "let" {
            let reads_one =
                names_of(statement.get(2..).unwrap_or_default()).iter().any(|name| self.parameters.contains(name));
            if let Some(name) = name_of(statement.get(1)).filter(|_| reads_one) {
                self.parameters.insert(name.to_owned());
            }
        } else if ARRANGING_BLOCKS.contains(&head) {
            // Its name at most: what is written on the line of a block is not judged.
            self.has_more |= ends != Some("{") || statement.len() > 2;
        } else {
            self.has_more |= !ARRANGING_PROPERTIES.contains(&head);
        }
    }
}

/// Gathers the calls that follow one another in one block, and what the generic and shared
/// components of a file write.
struct Runs<'walk> {
    path: &'walk str,
    map: &'walk Construction,
    is_generated: bool,
    bodies: &'walk mut BTreeMap<usize, Body>,
    found: Vec<Run>,
}

/// What `Runs` keeps of an open block: the component around it and its calls that follow one another.
type OpenRun = (Option<usize>, Vec<Item>);

impl Runs<'_> {
    fn end(&mut self, carrier: Option<usize>, items: &mut Vec<Item>) {
        if items.len() > 1 {
            self.found.push(Run { carrier, is_generated: self.is_generated, items: std::mem::take(items) });
        }
        items.clear();
    }
}

impl Reader for Runs<'_> {
    type Block = OpenRun;

    fn read(&mut self, block: Option<&mut OpenRun>, written: &Written<'_>) -> OpenRun {
        let Written { statement, ends, head, line, site, declared } = *written;
        let mut is_call = false;
        let around = block.as_ref().and_then(|block| block.0);
        if let (Some(head), Some((carrier, items))) = (head, block) {
            match site {
                Some(Call { unit }) => {
                    is_call = true;
                    let key = unit.map_or_else(|| head.to_owned(), |unit| format!("{unit}"));
                    let mut arguments = arguments_of(statement);
                    if ends == Some("{") {
                        // What a call holds between braces is not compared: it is told as varying.
                        arguments.push(Argument {
                            label: BETWEEN_BRACES.to_owned(),
                            text: line.to_string(),
                            names: Vec::new(),
                        });
                    }
                    items.push(Item {
                        key,
                        name: head.to_owned(),
                        spot: Spot { path: self.path.to_owned(), line },
                        arguments,
                    });
                }
                None => self.end(*carrier, items),
            }
        }
        if let Some(body) = around.and_then(|unit| self.bodies.get_mut(&unit)) {
            if is_call {
                body.calls += 1;
            } else {
                body.read(statement, ends);
            }
        }
        let owner = declared.filter(|&unit| {
            let kind = self.map.units.get(unit).map(|unit| &unit.kind);
            matches!(kind, Some(UnitKind::Component(Role::Generic { .. } | Role::Shared { .. })))
        });
        if let Some(unit) = owner {
            self.bodies.entry(unit).or_default().parameters = parameters_of(statement);
        }
        (owner.or(around), Vec::new())
    }

    fn close(&mut self, (carrier, mut items): OpenRun) {
        self.end(carrier, &mut items);
    }
}

/// The runs of calls of `source`, and what its generic and shared components write.
fn runs_of(
    source: &Source<'_>,
    map: &Construction,
    sites: &Sites<'_>,
    is_generated: bool,
    bodies: &mut BTreeMap<usize, Body>,
) -> Vec<Run> {
    let mut runs = Runs { path: source.path, map, is_generated, bodies, found: Vec::new() };
    walk(source, map, sites, (None, Vec::new()), &mut runs);
    runs.found
}

/// Where a sequence starts: the run and the position in it.
type Start = (usize, usize);

/// The starts that do not overlap, in order.
fn apart(starts: &[Start], length: usize) -> Vec<Start> {
    let mut found: Vec<Start> = Vec::new();
    for &(run, at) in starts {
        if found.last().is_none_or(|&(last, from)| last != run || from + length <= at) {
            found.push((run, at));
        }
    }
    found
}

/// Every sequence of two calls or more written three times or more, with where it starts.
fn frequent(runs: &[Run], here: &[usize]) -> Vec<(Vec<String>, Vec<Start>)> {
    let key_at = |run: usize, at: usize| runs.get(run).and_then(|run| run.items.get(at)).map(|item| item.key.clone());
    let mut level: BTreeMap<Vec<String>, Vec<Start>> = BTreeMap::new();
    for (number, run) in here.iter().filter_map(|&number| Some((number, runs.get(number)?))) {
        for at in 0..run.items.len() {
            if let (Some(first), Some(second)) = (key_at(number, at), key_at(number, at + 1)) {
                level.entry(vec![first, second]).or_default().push((number, at));
            }
        }
    }
    let mut found = Vec::new();
    while !level.is_empty() {
        let mut longer: BTreeMap<Vec<String>, Vec<Start>> = BTreeMap::new();
        for (keys, starts) in level {
            let kept = apart(&starts, keys.len());
            if kept.len() < COMMON {
                continue;
            }
            for &(run, at) in &starts {
                if let Some(next) = key_at(run, at + keys.len()) {
                    let mut grown = keys.clone();
                    grown.push(next);
                    longer.entry(grown).or_default().push((run, at));
                }
            }
            found.push((keys, kept));
        }
        level = longer;
    }
    found
}

/// Whether every place of `short` is inside one of `long`, as many times.
fn is_inside(short: &(Vec<String>, Vec<Start>), long: &(Vec<String>, Vec<Start>)) -> bool {
    let (keys, starts) = short;
    let (longer, at_longer) = long;
    longer.len() > keys.len()
        && at_longer.len() == starts.len()
        && starts.iter().all(|&(run, at)| {
            at_longer.iter().any(|&(other, from)| other == run && from <= at && at + keys.len() <= from + longer.len())
        })
}

/// An argument that is written differently from one place to another.
struct Varying {
    /// The call of the sequence, and the label of the argument.
    position: usize,
    label: String,
    /// As it is said.
    told: String,
}

/// What varies and what does not among the places of a sequence.
fn compared(places: &[Vec<&Item>]) -> (Vec<Varying>, Vec<String>) {
    let (mut varies, mut fixed) = (Vec::new(), Vec::new());
    for position in 0..places.first().map_or(0, Vec::len) {
        let calls: Vec<&Item> = places.iter().filter_map(|place| place.get(position).copied()).collect();
        let labels: BTreeSet<&str> =
            calls.iter().flat_map(|item| item.arguments.iter().map(|one| one.label.as_str())).collect();
        let name = calls.first().map_or("", |item| item.name.as_str());
        for label in labels {
            let each: BTreeSet<Option<&str>> = calls
                .iter()
                .map(|item| item.arguments.iter().find(|one| one.label == label).map(|one| one.text.as_str()))
                .collect();
            let is_twice =
                places.first().is_some_and(|place| place.iter().filter(|other| other.name == name).count() > 1);
            let told =
                if is_twice { format!("{name} (call {}) {label}", position + 1) } else { format!("{name} {label}") };
            match each.iter().next() {
                Some(Some(one)) if each.len() == 1 => fixed.push(format!("{told} = {one}")),
                _ => varies.push(Varying { position, label: label.to_owned(), told }),
            }
        }
    }
    (varies, fixed)
}

/// The items of each place.
fn places_of<'run>(runs: &'run [Run], starts: &[Start], length: usize) -> Vec<Vec<&'run Item>> {
    starts
        .iter()
        .filter_map(|&(run, at)| runs.get(run)?.items.get(at..at + length))
        .map(|items| items.iter().collect())
        .collect()
}

/// How the body of a component compares with the places that write its sequence.
#[derive(Debug, PartialEq, Eq)]
enum Fit {
    /// Each argument is taken from a parameter or written alike everywhere: it is called.
    Original,
    /// It takes something that varies from a parameter, and these arguments are its own.
    Near(Vec<String>),
}

/// How the component whose run is `own` fits the sequence of `length` calls written at `places`.
/// Nothing when it writes anything else than those calls, or when it is neither the original nor
/// near.
fn fit_of(own: &Run, body: &Body, length: usize, places: &[Vec<&Item>]) -> Option<Fit> {
    if body.has_more || body.calls != length || own.items.len() != length {
        return None;
    }
    let depends = |one: &Varying| {
        let argument = own.items.get(one.position).into_iter().flat_map(|item| &item.arguments);
        let mut argument = argument.filter(|argument| argument.label == one.label);
        argument.any(|argument| argument.names.iter().any(|name| body.parameters.contains(name)))
    };
    // With its own body among the places, what is not alike is what differs from one of them.
    let mut all = places.to_vec();
    all.push(own.items.iter().collect());
    let own_values: Vec<String> =
        compared(&all).0.into_iter().filter(|one| !depends(one)).map(|one| one.told).collect();
    if own_values.is_empty() {
        return Some(Fit::Original);
    }
    compared(places).0.iter().any(depends).then_some(Fit::Near(own_values))
}

/// A sequence written often enough: its calls, where it is written and where it counts, and the
/// component that fits it.
struct Candidate {
    keys: Vec<String>,
    /// Every start in a file that is edited, the body of the original included.
    written: Vec<Start>,
    /// The places: without the body of the original.
    counted: Vec<Start>,
    fit: Option<(usize, Fit)>,
    /// The scenes that write it.
    scenes: BTreeSet<usize>,
}

/// The sequence `keys` written at `written`, with its places and the component that fits it.
fn judged(runs: &[Run], bodies: &BTreeMap<usize, Body>, keys: Vec<String>, written: Vec<Start>) -> Candidate {
    let of = |start: &Start| runs.get(start.0);
    // One shared component that writes the sequence may be its original; several are copies.
    let carriers: BTreeSet<usize> = written.iter().filter_map(|one| of(one)?.carrier).collect();
    let carrier = carriers.first().copied().filter(|_| carriers.len() == 1);
    let fit = carrier.and_then(|unit| {
        let (inside, outside): (Vec<Start>, Vec<Start>) =
            written.iter().copied().partition(|one| of(one).is_some_and(|run| run.carrier == carrier));
        let places = places_of(runs, &outside, keys.len());
        let fit = fit_of(of(inside.first()?)?, bodies.get(&unit)?, keys.len(), &places)?;
        Some((unit, fit))
    });
    let is_original = matches!(fit, Some((_, Fit::Original)));
    let is_its_own = |one: &Start| is_original && of(one).is_some_and(|run| run.carrier == carrier);
    let counted: Vec<Start> = written.iter().copied().filter(|one| !is_its_own(one)).collect();
    Candidate { keys, written, counted, fit, scenes: BTreeSet::new() }
}

/// The sequences of the runs `here` of a scene, and whether generated files hide one.
fn candidates(runs: &[Run], here: &[usize], bodies: &BTreeMap<usize, Body>) -> (Vec<Candidate>, bool) {
    let mut is_hidden = false;
    let mut kept: Vec<Candidate> = Vec::new();
    let mut originals_with_too_few_places: Vec<(Vec<String>, Vec<Start>)> = Vec::new();
    for (keys, starts) in frequent(runs, here) {
        if keys.iter().collect::<BTreeSet<_>>().len() < 2 {
            continue;
        }
        let of = |start: &Start| runs.get(start.0);
        let edited: Vec<Start> =
            starts.iter().copied().filter(|one| of(one).is_some_and(|run| !run.is_generated)).collect();
        let one = judged(runs, bodies, keys, edited);
        if one.counted.len() < COMMON {
            is_hidden |= starts.len() >= COMMON && starts.iter().any(|one| of(one).is_some_and(|run| run.is_generated));
            if matches!(one.fit, Some((_, Fit::Original))) {
                originals_with_too_few_places.push((one.keys, one.written));
            }
            continue;
        }
        kept.push(one);
    }
    // Where each is written, so that the body of an original does not tell a part of it again.
    let plain: Vec<(Vec<String>, Vec<Start>)> =
        kept.iter().map(|one| (one.keys.clone(), one.written.clone())).collect();
    let is_part: Vec<bool> = plain
        .iter()
        .map(|short| plain.iter().chain(&originals_with_too_few_places).any(|long| is_inside(short, long)))
        .collect();
    let found = kept.into_iter().zip(is_part).filter(|(_, is_part)| !is_part).map(|(one, _)| one);
    (found.collect(), is_hidden)
}

/// The places of one candidate, written and counted, and the scenes that write them.
type Writers = (BTreeSet<Start>, BTreeSet<Start>, BTreeSet<usize>);

/// One candidate for what several scenes write: the same calls with a place in common.
fn pooled<'one>(
    runs: &[Run],
    bodies: &BTreeMap<usize, Body>,
    scenes: impl Iterator<Item = (usize, &'one [Candidate])>,
) -> Vec<Candidate> {
    let mut found: BTreeMap<&[String], Vec<Writers>> = BTreeMap::new();
    for (scene, candidates) in scenes {
        for one in candidates {
            let mut written: BTreeSet<Start> = one.written.iter().copied().collect();
            let mut counted: BTreeSet<Start> = one.counted.iter().copied().collect();
            let mut writers = BTreeSet::from([scene]);
            let same = found.entry(&one.keys).or_default();
            same.retain(|(other_written, other_counted, others)| {
                let is_apart = counted.is_disjoint(other_counted);
                if !is_apart {
                    written.extend(other_written);
                    counted.extend(other_counted);
                    writers.extend(others);
                }
                is_apart
            });
            same.push((written, counted, writers));
        }
    }
    let each = found.into_iter().flat_map(|(keys, same)| same.into_iter().map(move |one| (keys, one)));
    each.map(|(keys, (written, _, scenes))| Candidate {
        scenes,
        ..judged(runs, bodies, keys.to_vec(), written.into_iter().collect())
    })
    .filter(|one| one.counted.len() >= COMMON)
    .collect()
}

/// The sequence of a candidate, as it is told.
fn described(runs: &[Run], map: &Construction, strokes: &BTreeSet<usize>, one: Candidate) -> Found {
    let Candidate { keys, counted, fit, scenes, .. } = one;
    let places = places_of(runs, &counted, keys.len());
    let (varies, fixed) = compared(&places);
    let fitted = fit.as_ref().and_then(|(unit, fit)| Some((map.units.get(*unit)?, fit)));
    let original = fitted.filter(|(_, fit)| **fit == Fit::Original).map(|(unit, _)| unit);
    let near = fitted.and_then(|(unit, fit)| match fit {
        Fit::Near(own_values) => Some(Near { name: unit.name.clone(), own_values: own_values.clone() }),
        Fit::Original => None,
    });
    let from: BTreeSet<(String, Option<String>)> = keys
        .iter()
        .zip(places.first().into_iter().flatten())
        .filter_map(|(key, item)| {
            let unit = map.units.get(key.parse::<usize>().ok()?)?;
            let surname = item.name.rsplit_once('.').map(|(surname, _)| surname.to_owned());
            Some((unit.path.clone(), surname))
        })
        .collect();
    let is_strokes_only = keys.iter().all(|key| key.parse().is_ok_and(|unit| strokes.contains(&unit)))
        && places.iter().flatten().all(|item| item.arguments.iter().all(|one| one.label != BETWEEN_BRACES));
    let mut spots: Vec<Spot> = places.iter().filter_map(|place| place.first().map(|item| item.spot.clone())).collect();
    spots.sort();
    let sequence = Sequence {
        calls: places.first().into_iter().flatten().map(|item| item.name.clone()).collect(),
        places: spots,
        varies: varies.into_iter().map(|one| one.told).collect(),
        fixed,
        original: original.map(|unit| unit.name.clone()),
        original_in: original.map(|unit| unit.path.clone()),
        near,
        from: from.into_iter().collect(),
        folded: Vec::new(),
    };
    let positions =
        counted.iter().map(|&(run, at)| (at..at + keys.len()).map(|at| -> Position { (run, at) }).collect());
    Found { sequence, places: positions.collect(), is_strokes_only, scenes }
}

/// Whether the scene reaches a shared component that calls others.
fn has_composite(map: &Construction, scene: &SceneMap) -> bool {
    let callers = |unit: usize| match map.units.get(unit).map(|unit| &unit.kind) {
        Some(UnitKind::Component(Role::Generic { callers } | Role::Shared { callers, .. })) => callers.as_slice(),
        Some(UnitKind::Component(Role::Own { caller, .. })) => std::slice::from_ref(caller),
        _ => &[],
    };
    let is_shared = |unit: &usize| {
        map.units
            .get(*unit)
            .is_some_and(|unit| matches!(unit.kind, UnitKind::Component(Role::Generic { .. } | Role::Shared { .. })))
    };
    scene
        .reached
        .iter()
        .any(|&called| callers(called).iter().any(|caller| is_shared(caller) && scene.reached.contains(caller)))
}

/// The sequences of each scene, and those of the project.
pub(in crate::model) fn assemblies(sources: &[Source<'_>], files: &Files<'_>, map: &Construction) -> Assemblies {
    let sites: Sites<'_> = map
        .calls
        .iter()
        .filter(|call| !call.is_ambiguous)
        .map(|call| ((call.path.as_str(), call.line, call.name.as_str()), call.unit))
        .collect();
    let mut bodies = BTreeMap::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut in_file: BTreeMap<&str, std::ops::Range<usize>> = BTreeMap::new();
    for source in sources {
        let is_generated = files.by_path.get(source.path).is_some_and(|file| file.is_generated);
        let start = runs.len();
        runs.extend(runs_of(source, map, &sites, is_generated, &mut bodies));
        in_file.insert(source.path, start..runs.len());
    }
    let scenes: Vec<(&SceneMap, Vec<Candidate>, bool)> = map
        .scenes
        .iter()
        .map(|scene| {
            let here: Vec<usize> =
                scene.files.iter().filter_map(|path| in_file.get(path.as_str())).cloned().flatten().collect();
            let (found, is_hidden) = candidates(&runs, &here, &bodies);
            (scene, found, is_hidden)
        })
        .collect();

    let strokes = stroke_units(sources, map, &sites);
    let markers = markers_of(sources);
    let sort = |found: Vec<Candidate>| -> Sorted {
        sorted(found.into_iter().map(|one| described(&runs, map, &strokes, one)).collect(), &markers)
    };
    let numbered = || scenes.iter().enumerate();
    let main = numbered().filter(|(_, (scene, ..))| !scene.aside);
    let project = sort(pooled(&runs, &bodies, main.map(|(number, (_, found, _))| (number, found.as_slice()))));
    let mut used = project.used.clone();
    let mut found = Vec::new();
    for (number, (scene, candidates, is_hidden)) in numbered() {
        let Some(unit) = map.units.get(scene.scene) else { continue };
        let mut sequences: Vec<Sequence> = if scene.aside {
            // A test or an example is sorted by itself: it changes nothing for the others.
            let own = sort(pooled(&runs, &bodies, std::iter::once((number, candidates.as_slice()))));
            used.extend(own.used);
            own.told.into_iter().map(|(one, _)| one).collect()
        } else {
            project.told.iter().filter(|(_, scenes)| scenes.contains(&number)).map(|(one, _)| one.clone()).collect()
        };
        sequences.sort_by(order);
        let answer = Answer::of_scene(
            !sequences.is_empty(),
            has_composite(map, scene),
            Unread {
                has_missing: !scene.missing.is_empty(),
                is_hidden: *is_hidden,
                has_ignored: !scene.ignored.is_empty(),
            },
        );
        found.push(SceneAssemblies {
            name: unit.name.clone(),
            path: unit.path.clone(),
            aside: scene.aside,
            answer,
            sequences,
        });
    }
    Assemblies {
        scenes: found,
        told: project.told.into_iter().map(|(one, _)| one).collect(),
        strokes_only: project.strokes_only,
        left_on_purpose: project.left_on_purpose,
        unused_markers: unused(&markers, &used),
    }
}
