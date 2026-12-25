//! `redrawn-shape`: a shape with the kind, measures and corner of one that a generic or shared
//! component draws, written again in a scene that reaches that component: it would not follow a
//! change of the component. A fault when one component draws it with sure measures; a doubt when
//! several do, or when its measures are only known by the default value of a parameter. Never
//! judged: the shapes of the components that draw it, a generated file, a measure that is not
//! fixed, and a shape without a corner whose measures are bare numbers.

use crate::core::path::extension;
use crate::model::drawings::{Candidate, shapes_by_scene};
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::redrawn::{NoOptions, located, named};
use std::collections::BTreeMap;

/// Name of the kind of rule.
pub const NAME: &str = "redrawn-shape";

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct RedrawnShape;

impl Configurable for RedrawnShape {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for RedrawnShape {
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
        // For each place, the components that draw its shape, and whether one does with sure measures.
        let mut places: BTreeMap<_, BTreeMap<Candidate, bool>> = BTreeMap::new();
        for seen in shapes_by_scene(&scenes) {
            let mut originals: BTreeMap<&str, Vec<(&Candidate, bool)>> = BTreeMap::new();
            for one in &seen {
                if let Some(carrier) = &one.carrier {
                    originals.entry(&one.what).or_default().push((carrier, !one.by_default));
                }
            }
            for one in seen.iter().filter(|one| one.carrier.is_none()) {
                for &(carrier, is_sure) in originals.get(one.what.as_str()).into_iter().flatten() {
                    *places.entry(one.spot.clone()).or_default().entry(carrier.clone()).or_default() |= is_sure;
                }
            }
        }
        let findings = places.into_iter().map(|(spot, originals)| {
            let names = named(originals.keys());
            let finding = if originals.len() > 1 {
                let message = format!("same shape as {names}: which one should this call?");
                LineFinding::doubt(spot.line, message)
            } else if originals.values().all(|is_sure| *is_sure) {
                LineFinding::new(spot.line, format!("same shape as component {names}: call it"))
            } else {
                let message = format!("same shape as {names} with its default values: should this call it?");
                LineFinding::doubt(spot.line, message)
            };
            (spot.path, finding)
        });
        located(files, findings)
    }
}
