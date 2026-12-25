//! Stages 3 to 5: assembled pieces, pages and finishing, and their answers for the project.

use crate::model::assemblies::{SceneAssemblies, assemblies};
use crate::model::drawings::{Drawings, SceneDrawings};
use crate::model::pages::{ScenePages, pages};
use crate::model::rule::Source;
use crate::model::structure::Construction;
use crate::model::values::{Answer, Files};
use std::collections::BTreeSet;

/// What the three last stages say.
#[derive(Debug, Clone, Default)]
pub struct Stages {
    /// The sequences of each scene.
    pub assemblies: Vec<SceneAssemblies>,
    /// The long files of each scene.
    pub pages: Vec<ScenePages>,
    /// The gravest answer of the main scenes about assembled pieces.
    pub assembled: Answer,
    /// The same about pages.
    pub paged: Answer,
    /// Different sequences of the main scenes.
    pub sequences: usize,
    /// Their places.
    pub places: usize,
    /// Long files with several pages in the main scenes.
    pub long_files: usize,
    /// Animations copied in the main scenes, as the drawings told them.
    pub animations: usize,
    /// Drawings still repeated in the main scenes.
    pub drawings_left: usize,
    /// Whether finishing cannot be judged: a missing or generated file may change it.
    pub is_finishing_open: bool,
}

impl Stages {
    /// The stage that is `to check` before any stage that has something to do, by its name.
    #[must_use]
    pub fn to_check_first(&self) -> Option<&'static str> {
        let is_to_do = |answer: Answer| matches!(answer, Answer::Absent | Answer::Bypassed);
        if is_to_do(self.assembled) {
            None
        } else if self.assembled == Answer::ToCheck {
            Some("assembled pieces")
        } else if is_to_do(self.paged) {
            None
        } else if self.paged == Answer::ToCheck {
            Some("pages and scenes")
        } else {
            (self.finishing() == "to check").then_some("finishing")
        }
    }

    /// Whether finishing has something to do.
    #[must_use]
    pub fn finishing(&self) -> &'static str {
        if self.animations + self.drawings_left > 0 {
            "to do"
        } else if self.is_finishing_open {
            "to check"
        } else {
            "not needed"
        }
    }
}

fn project_answer(map: &Construction, answers: &[Answer]) -> Answer {
    let found = Answer::of_project(answers);
    if map.is_skewed && found != Answer::Bypassed { Answer::ToCheck } else { found }
}

/// The three stages of the project.
pub(in crate::model) fn stages(
    sources: &[Source<'_>],
    files: &Files<'_>,
    map: &Construction,
    drawn: &Drawings,
) -> Stages {
    let assemblies = assemblies(sources, files, map);
    let pages = pages(sources, files, map);
    let of_assemblies: Vec<Answer> = assemblies.iter().filter(|one| !one.aside).map(|one| one.answer).collect();
    let of_pages: Vec<Answer> = pages.iter().filter(|one| !one.aside).map(|one| one.answer).collect();
    // What two scenes reach counts once.
    let mut sequences = BTreeSet::new();
    let mut places = BTreeSet::new();
    for sequence in assemblies.iter().filter(|one| !one.aside).flat_map(|one| &one.sequences) {
        if sequences.insert((sequence.calls.clone(), sequence.places.clone())) {
            places.extend(sequence.places.iter().cloned());
        }
    }
    let long: BTreeSet<&str> =
        pages.iter().filter(|one| !one.aside).flat_map(|one| &one.files).map(|file| file.path.as_str()).collect();
    let main = || drawn.scenes.iter().filter(|scene: &&SceneDrawings| !scene.aside);
    let animations: BTreeSet<_> = main().flat_map(|scene| &scene.animations).map(|one| &one.places).collect();
    let drawings: BTreeSet<_> = main().flat_map(|scene| &scene.drawings).map(|one| &one.places).collect();
    Stages {
        assembled: project_answer(map, &of_assemblies),
        paged: project_answer(map, &of_pages),
        sequences: sequences.len(),
        places: places.len(),
        long_files: long.len(),
        animations: animations.len(),
        drawings_left: drawings.len(),
        is_finishing_open: map.is_skewed || drawn.answer == Answer::ToCheck,
        assemblies,
        pages,
    }
}
