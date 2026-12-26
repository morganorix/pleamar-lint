//! The layers of a project: its folders, ordered as the configuration writes it, or by the way most
//! calls go between them. No file is read again: the calls are those of the [`Construction`].
//!
//! A call between two files counts between the two direct subfolders, the stages, of their deepest
//! common folder. A link is one caller and one called component, however often it is written.

use crate::core::path::parent_folder;
use crate::model::orders::Order;
use crate::model::structure::Construction;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// A direction is clear when at most one link in this many goes the other way.
pub const BACKWARD_ONE_IN: usize = 5;

/// A line that writes a call.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    /// The file.
    pub path: String,
    /// The line.
    pub line: usize,
}

/// Two stages that call each other one way or both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    /// The stage that calls the other with the most links.
    pub upper: String,
    /// The other one.
    pub lower: String,
    /// The links from `upper` to `lower`.
    pub forward: usize,
    /// The links from `lower` to `upper`.
    pub backward: usize,
    /// The first call from `upper` to `lower`.
    pub first_forward: Site,
    /// Every call from `lower` to `upper`, in the order of the paths.
    pub backward_sites: Vec<Site>,
}

impl Pair {
    /// Whether one direction is clearly that of the pair.
    #[must_use]
    pub fn is_clear(&self) -> bool {
        self.backward.saturating_mul(BACKWARD_ONE_IN) <= self.forward.saturating_add(self.backward)
    }
}

/// Three stages or more that call each other in a circle, each pair having a clear direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loop {
    /// The stages in the order of the calls, from the caller of the weakest link.
    pub stages: Vec<String>,
    /// The links of the weakest step.
    pub links: usize,
    /// Its first call.
    pub site: Site,
}

impl Loop {
    /// The circle back to its first stage, each stage as `written` writes it.
    #[must_use]
    pub fn round(&self, written: impl Fn(&String) -> String) -> String {
        let each: Vec<String> = self.stages.iter().chain(self.stages.first()).map(written).collect();
        each.join(" → ")
    }
}

/// A stage that calls another over the one that is between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    /// The caller.
    pub upper: String,
    /// The stage between.
    pub over: String,
    /// What is called.
    pub lower: String,
    /// The first call.
    pub site: Site,
}

/// What the calls do against a written order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Breach {
    /// A stage calls one that is above it, or beside it.
    Forbidden {
        /// The caller.
        caller: String,
        /// What it calls.
        called: String,
        /// Whether both are of the same rank.
        is_same_rank: bool,
        /// The links this way.
        links: usize,
        /// The links the other way.
        back: usize,
        /// Every call.
        sites: Vec<Site>,
    },
    /// The order does not name a stage that calls or is called.
    Unplaced {
        /// The stage.
        stage: String,
        /// Its first call, or the first call to it.
        site: Site,
    },
}

/// The stages under one common folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// The common folder, from the root of the project, `""` being the root.
    pub folder: String,
    /// The stages from the bottom up, in the written order when there is one; those without an
    /// order between them share a rank.
    pub ranks: Vec<Vec<String>>,
    /// Every pair of stages that call each other.
    pub pairs: Vec<Pair>,
    /// The circles.
    pub loops: Vec<Loop>,
    /// The stages skipped.
    pub skips: Vec<Skip>,
    /// What the calls do against the written order; none when no order is written.
    pub written: Option<Vec<Breach>>,
}

/// The calls from one stage to another.
#[derive(Default)]
struct Direction {
    links: BTreeSet<(Option<usize>, String, usize)>,
    sites: BTreeSet<Site>,
}

/// The directions of the stages of one folder, by caller then called.
type Directions = BTreeMap<(String, String), Direction>;

/// The two stages of a call from `from` to `to`: none when one of the files is directly in their
/// common folder.
pub(in crate::model) fn stages<'path>(
    from: &'path str,
    to: &'path str,
) -> Option<(&'path str, &'path str, &'path str)> {
    let (first, second) = (parent_folder(from), parent_folder(to));
    let shared = first.split('/').zip(second.split('/')).take_while(|(one, other)| one == other);
    let length: usize = shared.map(|(one, _)| one.len() + 1).sum();
    let common = first.get(..length.saturating_sub(1)).unwrap_or_default();
    let stage = |path: &'path str| {
        let below = path.get(common.len()..)?.trim_start_matches('/');
        let (name, _) = below.split_once('/').filter(|(name, _)| !name.is_empty())?;
        path.get(..path.len() - below.len() + name.len())
    };
    Some((common, stage(from)?, stage(to)?))
}

/// A line of the file `from` that needs the file `to`.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct FileLink<'files> {
    pub from: &'files str,
    pub line: usize,
    pub to: &'files str,
    /// The component that calls, when there is one.
    pub caller: Option<usize>,
    /// What is called: a component, or the file itself.
    pub called: usize,
}

/// The calls of `map` that count.
fn calls(map: &Construction) -> impl Iterator<Item = FileLink<'_>> {
    let resolved = map.calls.iter().filter(|call| !call.is_ambiguous && map.is_judged(&call.path));
    resolved.filter_map(|call| {
        let called = call.unit?;
        let to = map.units.get(called).filter(|unit| map.is_judged(&unit.path))?.path.as_str();
        Some(FileLink { from: &call.path, line: call.line, to, caller: call.from, called })
    })
}

/// The directions of `links`, by common folder.
fn counted<'files>(links: impl Iterator<Item = FileLink<'files>>) -> BTreeMap<String, Directions> {
    let mut found: BTreeMap<String, Directions> = BTreeMap::new();
    for link in links {
        let Some((common, from, to)) = stages(link.from, link.to) else { continue };
        let directions = found.entry(common.to_owned()).or_default();
        let direction = directions.entry((from.to_owned(), to.to_owned())).or_default();
        direction.links.insert((link.caller, link.from.to_owned(), link.called));
        direction.sites.insert(Site { path: link.from.to_owned(), line: link.line });
    }
    found
}

/// The pairs of `directions`, the upper stage being the one with the most links; at equal counts,
/// the one whose first call comes later, so that the first call of all goes backwards.
fn pairs(directions: &Directions) -> Vec<Pair> {
    let mut found = Vec::new();
    for ((from, to), direction) in directions {
        let other = directions.get(&(to.clone(), from.clone()));
        let weight = |one: &Direction| (one.links.len(), one.sites.first().cloned());
        if other.is_some_and(|other| weight(other) > weight(direction)) {
            continue;
        }
        let Some(first_forward) = direction.sites.first().cloned() else { continue };
        found.push(Pair {
            upper: from.clone(),
            lower: to.clone(),
            forward: direction.links.len(),
            backward: other.map_or(0, |other| other.links.len()),
            first_forward,
            backward_sites: other.map_or_else(Vec::new, |other| other.sites.iter().cloned().collect()),
        });
    }
    found
}

/// What each stage, or each file, calls: for the stages, the calls of the clear pairs.
pub(in crate::model) type Below<'pairs> = BTreeMap<&'pairs str, BTreeSet<&'pairs str>>;

/// A shortest way from `start` to `end`, both included, that calls no stage of `blocked` after
/// `start`; at equal lengths, the first by name. Being shortest, it has no shortcut.
pub(in crate::model) fn shortest<'pairs>(
    below: &Below<'pairs>,
    start: &'pairs str,
    end: &str,
    blocked: &BTreeSet<&str>,
) -> Option<Vec<&'pairs str>> {
    let mut callers: BTreeMap<&'pairs str, &'pairs str> = BTreeMap::new();
    let mut reached = vec![start];
    let mut next = 0;
    while let Some(&one) = reached.get(next) {
        next += 1;
        if one == end {
            let mut way: Vec<&'pairs str> =
                std::iter::successors(Some(one), |&stage| callers.get(stage).copied()).collect();
            way.reverse();
            return Some(way);
        }
        for &called in below.get(one).into_iter().flatten() {
            if called != start && !blocked.contains(called) && !callers.contains_key(called) {
                callers.insert(called, one);
                reached.push(called);
            }
        }
    }
    None
}

/// The ways from `start` to `end` without shortcut, both included, the shortest first, each once.
/// Only one way to a stage is tried: a stage that only another way goes through may be missed.
fn ways<'pairs>(below: &Below<'pairs>, start: &'pairs str, end: &'pairs str) -> Vec<Vec<&'pairs str>> {
    if shortest(below, start, end, &BTreeSet::new()).is_none() {
        return Vec::new();
    }
    let stages: BTreeSet<&'pairs str> =
        below.iter().flat_map(|(&upper, lower)| std::iter::once(upper).chain(lower.iter().copied())).collect();
    let mut found: BTreeSet<(usize, Vec<&'pairs str>)> = BTreeSet::new();
    for stage in stages {
        let not_end = BTreeSet::from_iter((stage != end).then_some(end));
        let Some(mut way) = shortest(below, start, stage, &not_end) else { continue };
        let Some((_, before)) = way.split_last() else { continue };
        let called = before.iter().filter_map(|&early| below.get(early)).flatten();
        let blocked: BTreeSet<&str> = before.iter().chain(called).copied().collect();
        let Some(rest) = shortest(below, stage, end, &blocked) else { continue };
        way.extend(rest.into_iter().skip(1));
        found.insert((way.len(), way));
    }
    found.into_iter().map(|(_, way)| way).collect()
}

/// The circles of the clear pairs. Those that `ways` finds through one link are told on it, the
/// weakest link first, and it is then left out of `below`: what remains has no circle.
fn loops<'pairs>(pairs: &'pairs [Pair], below: &mut Below<'pairs>) -> Vec<Loop> {
    let mut clear: Vec<&Pair> = pairs.iter().filter(|pair| pair.is_clear()).collect();
    for pair in &clear {
        below.entry(&pair.upper).or_default().insert(&pair.lower);
    }
    clear.sort_by_key(|pair| (pair.forward, &pair.first_forward));
    let mut found = Vec::new();
    for pair in clear {
        let back = ways(below, &pair.lower, &pair.upper);
        if back.is_empty() {
            continue;
        }
        for mut way in back {
            way.pop();
            let stages = std::iter::once(pair.upper.as_str()).chain(way);
            let stages = stages.map(str::to_owned).collect();
            found.push(Loop { stages, links: pair.forward, site: pair.first_forward.clone() });
        }
        if let Some(lower) = below.get_mut(pair.upper.as_str()) {
            lower.remove(pair.lower.as_str());
        }
    }
    found
}

/// The stages that call over another one, when what they call is not a tool: called, the caller
/// apart, by fewer than two stages.
fn skips(pairs: &[Pair]) -> Vec<Skip> {
    let clear: BTreeMap<(&str, &str), &Pair> = pairs
        .iter()
        .filter(|pair| pair.is_clear())
        .map(|pair| ((pair.upper.as_str(), pair.lower.as_str()), pair))
        .collect();
    let calls = |from: &str, to: &str| {
        pairs.iter().any(|pair| {
            (pair.upper == from && pair.lower == to) || (pair.lower == from && pair.upper == to && pair.backward > 0)
        })
    };
    let names: BTreeSet<&str> = pairs.iter().flat_map(|pair| [pair.upper.as_str(), pair.lower.as_str()]).collect();
    let mut found = Vec::new();
    for (&(upper, lower), pair) in &clear {
        let callers = names.iter().filter(|&&one| one != upper && calls(one, lower)).count();
        if callers >= 2 {
            continue;
        }
        let over = names.iter().find(|&&one| clear.contains_key(&(upper, one)) && clear.contains_key(&(one, lower)));
        if let Some(&over) = over {
            found.push(Skip {
                upper: upper.to_owned(),
                over: over.to_owned(),
                lower: lower.to_owned(),
                site: pair.first_forward.clone(),
            });
        }
    }
    found
}

/// The stages of `pairs` from the bottom up, `below` having no circle.
fn ranks(pairs: &[Pair], below: &Below<'_>) -> Vec<Vec<String>> {
    let names: BTreeSet<&str> = pairs.iter().flat_map(|pair| [pair.upper.as_str(), pair.lower.as_str()]).collect();
    let mut rank: BTreeMap<&str, usize> = names.iter().map(|&name| (name, 0)).collect();
    loop {
        let mut has_moved = false;
        for (&upper, lower) in below {
            let over: BTreeSet<usize> = lower.iter().filter_map(|one| rank.get(one)).map(|found| found + 1).collect();
            let needed = over.last().copied().unwrap_or(0);
            if rank.get(upper).is_some_and(|&found| found < needed) {
                rank.insert(upper, needed);
                has_moved = true;
            }
        }
        if !has_moved {
            break;
        }
    }
    let mut found: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (name, rank) in rank {
        found.entry(rank).or_default().push(name.to_owned());
    }
    found.into_values().collect()
}

/// What the calls of `directions` do against the written `order`.
fn breaches(order: &Order, directions: &Directions) -> Vec<Breach> {
    let ranks = order.ranks.iter().enumerate();
    let rank: BTreeMap<String, usize> =
        ranks.flat_map(|(rank, names)| names.iter().map(move |name| (order.path_of(name), rank))).collect();
    let mut found = Vec::new();
    let mut unplaced: BTreeMap<&str, &Site> = BTreeMap::new();
    for ((from, to), direction) in directions {
        let Some(first) = direction.sites.first() else { continue };
        let (low, high) = (rank.get(from), rank.get(to));
        let Some(way) = low.zip(high).map(|(low, high)| high.cmp(low)) else {
            for (stage, _) in [(from, low), (to, high)].into_iter().filter(|(_, place)| place.is_none()) {
                let kept = unplaced.entry(stage).or_insert(first);
                *kept = first.min(*kept);
            }
            continue;
        };
        if way != Ordering::Less {
            found.push(Breach::Forbidden {
                caller: from.clone(),
                called: to.clone(),
                is_same_rank: way == Ordering::Equal,
                links: direction.links.len(),
                back: directions.get(&(to.clone(), from.clone())).map_or(0, |other| other.links.len()),
                sites: direction.sites.iter().cloned().collect(),
            });
        }
    }
    let unplaced = unplaced.into_iter();
    found.extend(unplaced.map(|(stage, site)| Breach::Unplaced { stage: stage.to_owned(), site: site.clone() }));
    found
}

/// The layers of the project, by common folder: those with an order in `orders`, and those where a
/// stage calls another.
#[must_use]
pub fn layers(map: &Construction, orders: &[Order]) -> Vec<Folder> {
    folders(calls(map), orders)
}

/// What the layers are made of: the calls of `map`, and those of `requires`, between Luau files, that
/// are in the folders of `orders`: elsewhere they would change the order that the calls give.
pub(in crate::model) fn links_with<'files>(
    map: &'files Construction,
    requires: impl Iterator<Item = FileLink<'files>>,
    orders: &[Order],
) -> Vec<FileLink<'files>> {
    let is_ordered = |link: &FileLink<'_>| {
        let common = stages(link.from, link.to).map(|(common, ..)| common);
        common.is_some_and(|common| orders.iter().any(|order| order.folder == common))
    };
    let judged = requires.filter(|link| map.is_judged(link.from) && map.is_judged(link.to));
    calls(map).chain(judged.filter(is_ordered)).collect()
}

/// Where the stage of the file `path` is against that of `other`, in the layers `folders`: below is
/// `Less`. None when they have no two stages, or no order.
pub(in crate::model) fn rank_against(folders: &[Folder], path: &str, other: &str) -> Option<Ordering> {
    let (common, own, others) = stages(path, other)?;
    let ranks = &folders.iter().find(|folder| folder.folder == common)?.ranks;
    let rank = |stage: &str| ranks.iter().position(|rank| rank.iter().any(|one| one == stage));
    Some(rank(own)?.cmp(&rank(others)?))
}

/// The stages that `links` join, by common folder, and those of `orders`.
pub(in crate::model) fn folders<'files>(
    links: impl Iterator<Item = FileLink<'files>>,
    orders: &[Order],
) -> Vec<Folder> {
    let mut found = counted(links);
    for order in orders {
        found.entry(order.folder.clone()).or_default();
    }
    found
        .into_iter()
        .map(|(folder, directions)| {
            let pairs = pairs(&directions);
            let mut below = Below::new();
            let loops = loops(&pairs, &mut below);
            let skips = skips(&pairs);
            let order = orders.iter().find(|order| order.folder == folder);
            let ranks = order.map_or_else(
                || ranks(&pairs, &below),
                |order| {
                    let written = order.ranks.iter();
                    written.map(|rank| rank.iter().map(|name| order.path_of(name)).collect()).collect()
                },
            );
            let written = order.map(|order| breaches(order, &directions));
            Folder { folder, ranks, pairs, loops, skips, written }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_are_the_subfolders_of_the_deepest_common_folder() {
        let found = stages("src/View/Page/x.plm", "src/View/Widget/Links/y.plm");
        assert_eq!(found, Some(("src/View", "src/View/Page", "src/View/Widget")));
        assert_eq!(stages("a/x.plm", "b/y.plm"), Some(("", "a", "b")));
        assert_eq!(stages("v/x.plm", "v/b/y.plm"), None);
        assert_eq!(stages("v/a/x.plm", "v/a/y.plm"), None);
    }
}
