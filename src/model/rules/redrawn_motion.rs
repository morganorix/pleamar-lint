//! `redrawn-motion`: one animation (a property, its `follow` and its reset at once, parameters and
//! state apart) written twice or more in the files of a scene. With one generic or shared component
//! that carries it, the other places are faults; with none, every place is; with several, every
//! place is a doubt. Generated files are not read.

use crate::core::path::extension;
use crate::model::drawings::{Candidate, Seen, Spot, motions_by_scene};
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::redrawn::{NoOptions, located, named};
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
fn gather(seen: &[Seen], places: &mut BTreeMap<Spot, Place>) {
    let mut same: BTreeMap<&str, Vec<&Seen>> = BTreeMap::new();
    for one in seen {
        same.entry(&one.what).or_default().push(one);
    }
    for all in same.values().filter(|all| all.len() > 1) {
        let originals: BTreeSet<&Candidate> = all.iter().filter_map(|one| one.carrier.as_ref()).collect();
        for one in all {
            let place = places.entry(one.spot.clone()).or_default();
            place.originals.extend(originals.iter().copied().cloned());
            place.others.extend(all.iter().map(|other| other.spot.clone()).filter(|spot| *spot != one.spot));
            place.is_carrier |= one.carrier.is_some();
        }
    }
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
            Some(LineFinding::new(line, format!("same animation as {cited}{more}: make it a shared effect")))
        }
        1 => {
            (!place.is_carrier).then(|| LineFinding::new(line, format!("same animation as component {names}: use it")))
        }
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
        let scenes: Vec<Source<'_>> =
            files.iter().copied().filter(|source| extension(source.path) == Some("plm")).collect();
        let mut places = BTreeMap::new();
        for seen in motions_by_scene(&scenes) {
            gather(&seen, &mut places);
        }
        let findings = places.into_iter().filter_map(|(spot, place)| {
            let finding = judged(spot.line, &place)?;
            Some((spot.path, finding))
        });
        located(files, findings)
    }
}
