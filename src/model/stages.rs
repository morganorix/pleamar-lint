//! Stages 3 to 5: assembled pieces, pages and finishing, and their answers for the project.

use crate::model::ReadFile;
use crate::model::answer::Answer;
use crate::model::assemblies::{SceneAssemblies, assemblies};
use crate::model::drawings::{Drawings, SceneDrawings, Spot};
use crate::model::files::Files;
use crate::model::pages::{ScenePages, pages};
use crate::model::sequence::Sequence;
use crate::model::source::Source;
use crate::model::structure::Construction;
use crate::model::triage::LeftOnPurpose;
use std::collections::BTreeSet;
use std::sync::Arc;

/// What the three last stages say.
#[derive(Debug, Clone, Default)]
pub struct Stages {
    /// The sequences of each scene.
    pub assemblies: Vec<SceneAssemblies>,
    /// The sequences of the main scenes, each once.
    pub told: Vec<Sequence>,
    /// How many sequences of the main scenes only assemble strokes.
    pub strokes_only: usize,
    /// The sequences of the main scenes that a comment leaves.
    pub left_on_purpose: Vec<LeftOnPurpose>,
    /// The `repeated-sequence` comments that leave no told sequence.
    pub unused_markers: Vec<Spot>,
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
    /// The stage among assembled pieces and pages that is `to check` and stops the next ones, by
    /// its name. Finishing is `to check` only with generic components, which come before.
    #[must_use]
    pub fn to_check_first(&self) -> Option<&'static str> {
        if self.assembled == Answer::ToCheck {
            Some("assembled pieces")
        } else {
            (self.paged == Answer::ToCheck).then_some("pages and scenes")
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
    reads: &[Arc<ReadFile<'_>>],
    files: &Files<'_>,
    map: &Construction,
    drawn: &Drawings,
) -> Stages {
    let assembled = assemblies(sources, reads, files, map);
    let pages = pages(reads, files, map);
    let of_assemblies: Vec<Answer> = assembled.scenes.iter().filter(|one| !one.aside).map(|one| one.answer).collect();
    let of_pages: Vec<Answer> = pages.iter().filter(|one| !one.aside).map(|one| one.answer).collect();
    let places: BTreeSet<&Spot> = assembled.told.iter().flat_map(|one| &one.places).collect();
    let places = places.len();
    let long: BTreeSet<&str> =
        pages.iter().filter(|one| !one.aside).flat_map(|one| &one.files).map(|file| file.path.as_str()).collect();
    let main = || drawn.scenes.iter().filter(|scene: &&SceneDrawings| !scene.aside);
    let animations: BTreeSet<_> = main().flat_map(|scene| &scene.animations).map(|one| &one.places).collect();
    let drawings: BTreeSet<_> = main().flat_map(|scene| &scene.drawings).map(|one| &one.places).collect();
    Stages {
        assembled: project_answer(map, &of_assemblies),
        paged: project_answer(map, &of_pages),
        sequences: assembled.told.len(),
        places,
        long_files: long.len(),
        animations: animations.len(),
        drawings_left: drawings.len(),
        is_finishing_open: map.is_skewed || drawn.answer == Answer::ToCheck,
        assemblies: assembled.scenes,
        told: assembled.told,
        strokes_only: assembled.strokes_only,
        left_on_purpose: assembled.left_on_purpose,
        unused_markers: assembled.unused_markers,
        pages,
    }
}
