//! The lines of the map of `--structure`: by scene, the generic components first, then the shared
//! ones, the ones of a single caller, the parts and the root; by folder inside each group.

use crate::core::list::first_of;
use crate::model::instruction::Advice;
use crate::model::layers::{Breach, Folder};
use crate::model::practices::UNRESOLVED_ANSWER;
use crate::model::review::Review;
use crate::model::structure::{Construction, DoubtKind, Role, Unit, UnitKind, Unused};
use crate::view::advice::{ANSWER_WORDS, advice_lines, summary};
use crate::view::common::{ASIDE, counted};
use crate::view::drawings::drawing_summary;
use crate::view::folders::folder_lines;
use crate::view::foundation::foundation_lines;
use crate::view::later::later_lines;
use crate::view::order::proposed_lines;
use std::collections::{BTreeMap, BTreeSet};

/// How many names of a list are shown.
const SHOWN: usize = 5;

/// The groups, in the order they are shown.
const GROUPS: [&str; 4] = [
    "generic (two callers or more, no state of the scene used)",
    "shared (two callers or more)",
    "own (one caller, or none)",
    "parts and root",
];

/// The position in [`GROUPS`] of `unit`.
fn group_of(unit: &Unit) -> usize {
    match &unit.kind {
        UnitKind::Component(Role::Generic { .. }) => 0,
        UnitKind::Component(Role::Shared { .. }) => 1,
        UnitKind::Component(Role::Own { .. } | Role::NeverCalled(_)) => 2,
        UnitKind::Part { .. } | UnitKind::Scene => 3,
    }
}

/// The names of the units `numbers`, with their file when several units have the name.
fn named(map: &Construction, repeated: &BTreeSet<&str>, numbers: &[usize]) -> String {
    let names: Vec<String> = numbers
        .iter()
        .filter_map(|number| map.units.get(*number))
        .map(|unit| {
            if repeated.contains(unit.name.as_str()) {
                format!("{} ({})", unit.name, unit.path)
            } else {
                unit.name.clone()
            }
        })
        .collect();
    first_of(&names, SHOWN)
}

/// The state a component uses, after its callers.
fn using(uses: &[String]) -> String {
    if uses.is_empty() { String::new() } else { format!("; uses {}", first_of(uses, SHOWN)) }
}

/// What is said of `unit` after its name and place.
pub(in crate::view) fn said(map: &Construction, repeated: &BTreeSet<&str>, unit: &Unit) -> String {
    let callers = |numbers: &[usize]| format!("{} callers: {}", numbers.len(), named(map, repeated, numbers));
    match &unit.kind {
        UnitKind::Component(Role::Generic { callers: numbers }) => callers(numbers),
        UnitKind::Component(Role::Shared { callers: numbers, uses }) => {
            format!("{}{}", callers(numbers), using(uses))
        }
        UnitKind::Component(Role::Own { caller, uses }) => {
            format!("only called by {}{}", named(map, repeated, &[*caller]), using(uses))
        }
        UnitKind::Component(Role::NeverCalled(unused)) => match unused {
            Unused::Dead => "never called",
            Unused::Public => "never called, public library",
            Unused::UnreachedLibrary => "never called, in a library no scene reaches",
            Unused::Unreached => "never called, no scene reaches its file",
        }
        .to_owned(),
        UnitKind::Part { includers } if includers.is_empty() => "never included".to_owned(),
        UnitKind::Part { includers } => format!("included by {}", named(map, repeated, includers)),
        UnitKind::Scene => "root".to_owned(),
    }
}

/// The lines of the units `numbers`, by group then folder.
fn grouped(map: &Construction, repeated: &BTreeSet<&str>, numbers: &[usize], lines: &mut Vec<String>) {
    let mut groups: [BTreeMap<&str, Vec<&Unit>>; 4] = Default::default();
    for unit in numbers.iter().filter_map(|number| map.units.get(*number)) {
        let folder = unit.path.rfind('/').and_then(|end| unit.path.get(..=end)).unwrap_or("./");
        if let Some(group) = groups.get_mut(group_of(unit)) {
            group.entry(folder).or_default().push(unit);
        }
    }
    for (title, folders) in GROUPS.iter().zip(&groups).filter(|(_, folders)| !folders.is_empty()) {
        lines.push(format!("  {title}"));
        for (folder, units) in folders {
            lines.push(format!("    {folder}"));
            for unit in units {
                let said = said(map, repeated, unit);
                lines.push(format!("      {}  {}:{}  {said}", unit.name, unit.path, unit.line));
            }
        }
    }
}

/// How many scenes, components and parts there are, and the components by role.
fn totals(map: &Construction) -> String {
    let totals = map.totals();
    format!(
        "{} scenes, {} components, {} parts ({} generic, {} shared, {} of one caller, {} never called)",
        totals.scenes, totals.components, totals.parts, totals.generic, totals.shared, totals.own, totals.never_called,
    )
}

/// The kinds of rules that the configuration does not name: a new kind does nothing until it is named.
fn unnamed_line(review: &Review) -> Option<String> {
    let kinds: Vec<String> = review.unnamed_kinds.iter().map(|kind| format!("`{kind}`")).collect();
    (!kinds.is_empty()).then(|| {
        format!("kinds of rules that {} does not name, so that they check nothing: {}", review.path, kinds.join(", "))
    })
}

/// What is said of the configuration.
fn review_lines(review: &Review) -> Vec<String> {
    let path = &review.path;
    if !review.is_found {
        return vec![format!("configuration: no {path}")];
    }
    if review.remarks.is_empty() && review.kept == 0 && review.notes.is_empty() {
        return vec![format!("configuration: nothing to say about {path}")];
    }
    let told = review.remarks.len() + review.more;
    let mut lines = vec![format!("configuration ({path}): {}", counted(told, "remark"))];
    for one in &review.remarks {
        let place = one.line.map_or_else(String::new, |line| format!("{path}:{line}: "));
        lines.push(format!("  {place}{}; why it counts: {}. Fix: {}", one.seen, one.why, one.fix));
    }
    if review.more > 0 {
        lines.push(format!("  and {} more", review.more));
    }
    if review.kept > 0 {
        lines.push(format!("  {} kept on purpose, with a comment", review.kept));
    }
    lines.extend(review.notes.iter().map(|note| format!("  note: {note}")));
    lines
}

/// The name of a stage under `folder`.
fn below<'stage>(folder: &str, stage: &'stage str) -> &'stage str {
    stage.strip_prefix(folder).map_or(stage, |rest| rest.trim_start_matches('/'))
}

/// The order of the folders, then what the calls do against it when it is written; else the pairs
/// whose direction is shared and the circles.
fn layer_lines(folders: &[Folder]) -> Vec<String> {
    if folders.is_empty() {
        return vec!["layers: none (no folder calls another)".to_owned()];
    }
    let mut lines = vec!["layers, from the bottom up".to_owned()];
    for one in folders {
        let short = |stage: &String| below(&one.folder, stage).to_owned();
        let ranks: Vec<String> =
            one.ranks.iter().map(|rank| rank.iter().map(short).collect::<Vec<_>>().join(", ")).collect();
        let folder = if one.folder.is_empty() { "." } else { &one.folder };
        let written = if one.written.is_some() { " (written)" } else { "" };
        lines.push(format!("  {folder}/: {}{written}", ranks.join(" < ")));
        if let Some(breaches) = &one.written {
            lines.extend(breaches.iter().map(|breach| match breach {
                Breach::Forbidden { caller, called, links, back, .. } => format!(
                    "    against the written order: `{}` calls `{}` (links: {links}, the other way: {back})",
                    short(caller),
                    short(called)
                ),
                Breach::Unplaced { stage, .. } => {
                    format!("    without a place in the written order: `{}`", short(stage))
                }
            }));
            continue;
        }
        for pair in one.pairs.iter().filter(|pair| !pair.is_clear()) {
            lines.push(format!(
                "    shared: `{}` and `{}` call each other (links: {} and {})",
                short(&pair.upper),
                short(&pair.lower),
                pair.forward,
                pair.backward
            ));
        }
        for found in &one.loops {
            lines.push(format!("    loop: {}", found.round(short)));
        }
    }
    lines
}

/// The lines of `--structure`: the summary, the values and their first step, then the map. A unit
/// that several scenes reach is told under the first one.
#[must_use]
pub fn structure_lines(map: &Construction, advice: &Advice, review: &Review) -> Vec<String> {
    let repeated = map.repeated_names();
    let (unresolved, of_the_engine) = (map.doubts_of(DoubtKind::Unresolved), map.doubts_of(DoubtKind::OfTheEngine));
    let mut lines = vec![
        format!("summary: {}", totals(map)),
        format!("summary: {unresolved} {UNRESOLVED_ANSWER}, {of_the_engine} names that may be of the engine's library"),
        summary(&advice.judgement),
        ANSWER_WORDS.to_owned(),
        drawing_summary(&advice.drawings),
    ];
    if review.ignored > 0 {
        lines.push(format!(
            "summary: {} files ignored by the configuration, {} of them reached by a scene",
            review.ignored,
            review.reached.len()
        ));
    }
    lines.extend(foundation_lines(&advice.foundation));
    // After the steps, before the last three stages.
    lines.extend(advice_lines(advice));
    lines.extend(review_lines(review));
    lines.extend(unnamed_line(review));
    lines.extend(later_lines(advice));
    let mut told = BTreeSet::new();
    for scene in &map.scenes {
        let Some(root) = map.units.get(scene.scene) else { continue };
        let aside = if scene.aside { format!(", {ASIDE}") } else { String::new() };
        lines.push(format!("scene {} ({}:{}){aside}", root.name, root.path, root.line));
        let mut numbers: Vec<usize> = scene.reached.clone();
        numbers.push(scene.scene);
        let before = numbers.len();
        numbers.retain(|number| told.insert(*number));
        grouped(map, &repeated, &numbers, &mut lines);
        if before > numbers.len() {
            lines.push(format!("  also reaches {} units told above", before - numbers.len()));
        }
    }
    if !map.unreached.is_empty() {
        lines.push("files no scene reaches".to_owned());
        grouped(map, &repeated, &map.unreached, &mut lines);
    }
    lines.extend(layer_lines(&advice.layers));
    lines.extend(folder_lines(&advice.folders));
    lines.extend(proposed_lines(&advice.proposed, &review.layering, &review.path));
    lines.push(format!("total: {}", totals(map)));
    let titles = [
        (DoubtKind::Unresolved, UNRESOLVED_ANSWER, unresolved),
        (DoubtKind::OfTheEngine, "names that may be of the engine's library", of_the_engine),
    ];
    for (kind, title, number) in titles {
        lines.push(format!("{title}: {number}"));
        let doubts = map.doubts.iter().filter(|doubt| doubt.kind == kind);
        lines.extend(doubts.map(|doubt| format!("  {}:{}: {}", doubt.path, doubt.line, doubt.message)));
    }
    lines
}
