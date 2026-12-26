//! `redrawn-motion`: one animation (a property, its `follow` and its reset at once, parameters and
//! state apart; the members of one group of one block are one, in any order) written twice or more
//! in the files of a scene, each scene judged by itself and two animations of one line apart. With
//! one generic or shared component that carries it, the other places are faults, those of that
//! component after its first one too; with none, every place is; with several, every place is a
//! doubt. Generated files are not read.

use crate::core::path::extension;
use crate::model::configuration::NoOptions;
use crate::model::drawings::{Candidate, Seen, Spot, motions_by_scene};
use crate::model::finding::LineFinding;
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::with_file_index;
use crate::model::rules::redrawn::{Layers, named, one_by_place};
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};

/// Name of the kind of rule.
pub const NAME: &str = "redrawn-motion";

/// How many other places a message cites.
const CITED: usize = 3;

/// What is known of one place.
#[derive(Default)]
struct Place {
    originals: BTreeSet<Candidate>,
    others: BTreeSet<Spot>,
    is_carrier: bool,
    /// The first place of the component that carries it.
    is_first: bool,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct RedrawnMotion;

impl Configurable for RedrawnMotion {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// The places of one scene that write an animation twice or more.
fn gather(seen: &[Seen]) -> BTreeMap<(Spot, String), Place> {
    let mut places: BTreeMap<(Spot, String), Place> = BTreeMap::new();
    let mut same: BTreeMap<&str, Vec<&Seen>> = BTreeMap::new();
    for one in seen {
        same.entry(&one.what).or_default().push(one);
    }
    for all in same.values().filter(|all| all.len() > 1) {
        let originals: BTreeSet<&Candidate> = all.iter().filter_map(|one| one.carrier.as_ref()).collect();
        let first = all.iter().filter(|one| one.carrier.is_some()).map(|one| &one.spot).min();
        for one in all {
            let place = places.entry((one.spot.clone(), one.what.clone())).or_default();
            place.originals.extend(originals.iter().copied().cloned());
            place.others.extend(all.iter().map(|other| other.spot.clone()).filter(|spot| *spot != one.spot));
            place.is_carrier |= one.carrier.is_some();
            place.is_first |= first == Some(&one.spot);
        }
    }
    places
}

/// The finding of a place, none for the one original.
fn judged(line: usize, place: &Place) -> Option<LineFinding> {
    let names = named(place.originals.iter());
    match place.originals.len() {
        0 => {
            let cited: Vec<String> =
                place.others.iter().take(CITED).map(|spot| format!("{}:{}", spot.path, spot.line)).collect();
            let more = if place.others.len() > CITED { "…" } else { "" };
            let cited = cited.join(", ");
            let seen =
                if cited.is_empty() { "written twice on this line".to_owned() } else { format!("as {cited}{more}") };
            Some(LineFinding::new(line, format!("same animation {seen}: make it a shared effect")))
        }
        1 if !place.is_carrier => Some(LineFinding::new(line, format!("same animation as component {names}: use it"))),
        1 => (!place.is_first)
            .then(|| LineFinding::new(line, format!("same animation twice in component {names}: write it once"))),
        _ => Some(LineFinding::doubt(line, format!("same animation in {names}: which one is the original?"))),
    }
}

impl Rule for RedrawnMotion {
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
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for RedrawnMotion {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let scenes: Vec<Source<'files>> =
            files.iter().copied().filter(|source| extension(source.path) == Some("plm")).collect();
        let layers = Layers::new(maps, &scenes);
        let judged_by_scene = motions_by_scene(maps, &scenes).into_iter().flat_map(|seen| {
            let places = gather(&seen).into_iter();
            places.filter_map(|(at, place)| {
                let finding = judged(at.0.line, &place)?;
                Some((layers.with_ways_out(finding, &at.0.path, place.originals.iter()), at))
            })
        });
        with_file_index(files, one_by_place(judged_by_scene))
    }
}
