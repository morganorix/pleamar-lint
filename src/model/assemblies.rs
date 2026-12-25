//! Stage 3: the same sequence of calls to two different components or more, next to each other in
//! one block, written three times or more (`docs/structure.md`). Data only.

use crate::core::plm::{Kind, Token, name_of, tokens};
use crate::model::drawings::{Spot, written_of};
use crate::model::rule::Source;
use crate::model::rules::scenes::{between_commas, bracketed, statements};
use crate::model::structure::{Construction, Role, SceneMap, UnitKind};
use crate::model::values::{Answer, COMMON, Files, Unread};
use std::collections::{BTreeMap, BTreeSet};

/// One argument of one call: its position or name, and what is written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Argument {
    label: String,
    text: String,
}

/// A call in a block.
#[derive(Debug, Clone)]
struct Item {
    /// The component: the unit it calls, else the name as written.
    key: String,
    name: String,
    spot: Spot,
    arguments: Vec<Argument>,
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
    /// The files of the components called, for those that are of the project, each with the
    /// surname that the calls give it (`menu.Row`).
    pub from: Vec<(String, Option<String>)>,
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

/// The calls of each line of each file.
type Sites<'map> = BTreeMap<(&'map str, usize, &'map str), Option<usize>>;

fn arguments_of(statement: &[Token]) -> Vec<Argument> {
    let inside = bracketed(statement.get(1..).unwrap_or_default());
    let mut found = Vec::new();
    for (at, argument) in between_commas(inside).into_iter().filter(|one| !one.is_empty()).enumerate() {
        let is_named = argument.get(1).is_some_and(|token| token.kind == Kind::Mark(":"));
        let (label, value) = match (is_named, name_of(argument.first())) {
            (true, Some(name)) => (format!("`{name}:`"), argument.get(2..).unwrap_or_default()),
            _ => (format!("argument {}", at + 1), argument),
        };
        found.push(Argument { label, text: written_of(value) });
    }
    let after = if statement.get(1).is_some_and(|token| token.kind == Kind::Mark("(")) {
        statement.get(inside.len() + 3..).unwrap_or_default()
    } else {
        statement.get(1..).unwrap_or_default()
    };
    if !after.is_empty() {
        found.push(Argument { label: "what follows".to_owned(), text: written_of(after) });
    }
    found
}

/// The runs of calls of `source`.
fn runs_of(source: &Source<'_>, map: &Construction, sites: &Sites<'_>, is_generated: bool) -> Vec<Run> {
    let owner = |component: &str| {
        map.units.iter().position(|unit| {
            unit.path == source.path
                && unit.name == component
                && matches!(unit.kind, UnitKind::Component(Role::Generic { .. } | Role::Shared { .. }))
        })
    };
    let mut found = Vec::new();
    // For each open block: the component around it and the calls that follow one another in it.
    let mut blocks: Vec<(Option<usize>, Vec<Item>)> = vec![(None, Vec::new())];
    let mut end = |carrier: Option<usize>, items: &mut Vec<Item>| {
        if items.len() > 1 {
            found.push(Run { carrier, is_generated, items: std::mem::take(items) });
        }
        items.clear();
    };
    for (statement, ends) in statements(&tokens(source.text)) {
        if let Some(head) = name_of(statement.first()) {
            let line = statement.first().map_or(0, |token| token.line);
            let site = sites.get(&(source.path, line, head));
            if let Some((carrier, items)) = blocks.last_mut() {
                match site {
                    Some(unit) => {
                        let key = unit.map_or_else(|| head.to_owned(), |unit| format!("{unit}"));
                        let mut arguments = arguments_of(&statement);
                        if ends == Some("{") {
                            // What a call holds between braces is not compared: it is told as varying.
                            arguments
                                .push(Argument { label: "block between braces".to_owned(), text: line.to_string() });
                        }
                        items.push(Item {
                            key,
                            name: head.to_owned(),
                            spot: Spot { path: source.path.to_owned(), line },
                            arguments,
                        });
                    }
                    _ => end(*carrier, items),
                }
            }
        }
        match ends {
            Some("{") => {
                let around = blocks.last().and_then(|block| block.0);
                let declared = (name_of(statement.first()) == Some("component"))
                    .then(|| name_of(statement.get(1)).and_then(owner))
                    .flatten();
                blocks.push((declared.or(around), Vec::new()));
            }
            Some("}") => {
                if let Some((carrier, mut items)) = blocks.pop() {
                    end(carrier, &mut items);
                }
            }
            _ => {}
        }
    }
    for (carrier, mut items) in blocks {
        end(carrier, &mut items);
    }
    found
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
fn frequent(runs: &[Run]) -> Vec<(Vec<String>, Vec<Start>)> {
    let key_at = |run: usize, at: usize| runs.get(run).and_then(|run| run.items.get(at)).map(|item| item.key.clone());
    let mut level: BTreeMap<Vec<String>, Vec<Start>> = BTreeMap::new();
    for (number, run) in runs.iter().enumerate() {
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

/// What varies and what does not among the places of a sequence.
fn compared(places: &[Vec<&Item>]) -> (Vec<String>, Vec<String>) {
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
                _ => varies.push(told),
            }
        }
    }
    (varies, fixed)
}

/// The sequences of the runs of a scene, and whether generated files hide one.
fn sequences(runs: &[Run], map: &Construction) -> (Vec<Sequence>, bool) {
    let mut is_hidden = false;
    let mut kept: Vec<(Vec<String>, Vec<Start>, Option<usize>)> = Vec::new();
    for (keys, starts) in frequent(runs) {
        if keys.iter().collect::<BTreeSet<_>>().len() < 2 {
            continue;
        }
        let of = |start: &Start| runs.get(start.0);
        let edited: Vec<Start> =
            starts.iter().copied().filter(|one| of(one).is_some_and(|run| !run.is_generated)).collect();
        // One shared component that writes the sequence is its original; several are copies.
        let carriers: BTreeSet<usize> = edited.iter().filter_map(|one| of(one)?.carrier).collect();
        let original = carriers.first().copied().filter(|_| carriers.len() == 1);
        let counted: Vec<Start> = edited
            .into_iter()
            .filter(|one| original.is_none() || of(one).is_some_and(|run| run.carrier != original))
            .collect();
        if counted.len() < COMMON {
            is_hidden |= starts.len() >= COMMON && starts.iter().any(|one| of(one).is_some_and(|run| run.is_generated));
            continue;
        }
        kept.push((keys, counted, original));
    }
    let plain: Vec<(Vec<String>, Vec<Start>)> = kept.iter().map(|one| (one.0.clone(), one.1.clone())).collect();
    let mut found: Vec<Sequence> = kept
        .iter()
        .zip(&plain)
        .filter(|(_, short)| !plain.iter().any(|long| is_inside(short, long)))
        .map(|((keys, starts, original), _)| {
            let places: Vec<Vec<&Item>> = starts
                .iter()
                .filter_map(|&(run, at)| runs.get(run)?.items.get(at..at + keys.len()))
                .map(|items| items.iter().collect())
                .collect();
            let (varies, fixed) = compared(&places);
            let from: BTreeSet<(String, Option<String>)> = keys
                .iter()
                .zip(places.first().into_iter().flatten())
                .filter_map(|(key, item)| {
                    let unit = map.units.get(key.parse::<usize>().ok()?)?;
                    let surname = item.name.rsplit_once('.').map(|(surname, _)| surname.to_owned());
                    Some((unit.path.clone(), surname))
                })
                .collect();
            let mut spots: Vec<Spot> =
                places.iter().filter_map(|place| place.first().map(|item| item.spot.clone())).collect();
            spots.sort();
            Sequence {
                calls: places.first().into_iter().flatten().map(|item| item.name.clone()).collect(),
                places: spots,
                varies,
                fixed,
                original: original.and_then(|unit| map.units.get(unit)).map(|unit| unit.name.clone()),
                original_in: original.and_then(|unit| map.units.get(unit)).map(|unit| unit.path.clone()),
                from: from.into_iter().collect(),
            }
        })
        .collect();
    found.sort_by(|first, second| {
        let counts = second.places.len().cmp(&first.places.len()).then(second.calls.len().cmp(&first.calls.len()));
        counts.then_with(|| first.places.cmp(&second.places)).then_with(|| first.calls.cmp(&second.calls))
    });
    (found, is_hidden)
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

/// The sequences of each scene, in the order of the map.
pub(in crate::model) fn assemblies(
    sources: &[Source<'_>],
    files: &Files<'_>,
    map: &Construction,
) -> Vec<SceneAssemblies> {
    let sites: Sites<'_> = map
        .calls
        .iter()
        .filter(|call| !call.is_ambiguous)
        .map(|call| ((call.path.as_str(), call.line, call.name.as_str()), call.unit))
        .collect();
    let runs: BTreeMap<&str, Vec<Run>> = sources
        .iter()
        .map(|source| {
            let is_generated = files.by_path.get(source.path).is_some_and(|file| file.is_generated);
            (source.path, runs_of(source, map, &sites, is_generated))
        })
        .collect();
    let scenes = map.scenes.iter().filter_map(|scene| {
        let unit = map.units.get(scene.scene)?;
        let here: Vec<Run> = scene.files.iter().filter_map(|path| runs.get(path.as_str())).flatten().cloned().collect();
        let (sequences, is_hidden) = sequences(&here, map);
        let answer = Answer::of_scene(
            !sequences.is_empty(),
            has_composite(map, scene),
            Unread { has_missing: !scene.missing.is_empty(), is_hidden, has_ignored: !scene.ignored.is_empty() },
        );
        Some(SceneAssemblies {
            name: unit.name.clone(),
            path: unit.path.clone(),
            aside: scene.aside,
            answer,
            sequences,
        })
    });
    scenes.collect()
}
