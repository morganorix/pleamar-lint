//! What to do for the common values: which files to create or complete, which values to name, and
//! where. Data only: the words are written by the view. Only the first step is told.

mod components;
mod destination;
mod foundation;
mod later;
mod measures;
mod order;
mod project;

use crate::model::ReadFile;
use crate::model::answer::Answer;
use crate::model::drawings::{Drawings, drawings};
use crate::model::files::Files;
use crate::model::folders::FolderReview;
use crate::model::layers::{Folder, layers};
use crate::model::orders::Order;
use crate::model::stages::{Stages, stages};
use crate::model::structure::Construction;
use crate::model::values::{Judgement, Local, Place, Sort, Value, judgement};
use foundation::Known;
use project::Placement;
use std::sync::Arc;

pub use components::{
    Called, ComponentStep, Home, Moved, NoLibrary, Parameter, Piece, Refused, Repeat, SceneStep, Skipped, Why,
};
pub use destination::{Entry, SameName, Target};
pub use foundation::{
    Aim, CallOrder, Cause, Displaced, FirstStep, Foundation, Goal, Reproach, SceneVerdict, Stage, StageRole, Verdict,
};
pub use later::{LaterStep, Task, TaskKind};
pub use measures::{Taken, Unseen};
pub use order::{Proposal, Question};
use std::collections::{BTreeMap, BTreeSet};

/// How many values an instruction cites.
pub const CITED: usize = 10;

/// How many names of the project are cited as examples of their form.
const KNOWN_NAMES: usize = 3;

/// The first step to take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    /// The sorts it is about.
    pub sorts: Vec<Sort>,
    /// The files to create or complete.
    pub targets: Vec<Target>,
    /// The values, the most repeated first.
    pub entries: Vec<Entry>,
    /// How many common values are left out.
    pub more: usize,
    /// The cited values repeated in several groups of scenes that share no file: each group has its
    /// own destination.
    pub apart: Vec<String>,
    /// The moved names that a scene set aside would get twice.
    pub same_names: Vec<SameName>,
    /// The scenes to check: those that read a value, and those that reach a file of the step.
    pub scenes: Vec<String>,
    /// The scenes to film: those that read a value.
    pub filmed: Vec<String>,
    /// Whether some file involved is a `strict` library.
    pub has_strict: bool,
    /// Whether some file involved is brought by `mount`.
    pub has_mounted: bool,
    /// The local declarations to delete.
    pub duplicates: Vec<Local>,
    /// Names the project already uses, as examples of their form.
    pub known_names: Vec<String>,
    /// The files of the step that a scene to check reads too, with those scenes.
    pub unchecked: Vec<(String, Vec<String>)>,
    /// The files set aside that write cited values too, with how many places: they are not changed.
    pub left_aside: Vec<(String, usize)>,
}

impl Placement<'_> {
    /// The scenes that some sort of values could not judge.
    fn to_check(&self) -> Vec<&str> {
        let scenes = self.judgement.scenes.iter().filter(|scene| scene.is_to_check());
        scenes.map(|scene| scene.path.as_str()).collect()
    }

    /// The names the project gives, those of libraries first.
    fn known_names(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for in_library in [true, false] {
            let files = self.files.by_path.values().filter(|file| file.is_library == in_library && !file.is_generated);
            for named in files.flat_map(|file| &file.named) {
                if found.len() < KNOWN_NAMES && !found.contains(&named.name) {
                    found.push(named.name.clone());
                }
            }
        }
        found
    }

    /// The files that only scenes set aside reach and that write a value of `entries`.
    fn left_aside(&self, entries: &[Entry]) -> Vec<(String, usize)> {
        let files = |aside: bool| {
            let scenes = self.map.scenes.iter().filter(move |scene| scene.aside == aside);
            scenes.flat_map(|scene| scene.files.iter()).collect::<BTreeSet<&String>>()
        };
        let main = files(false);
        let cited: BTreeSet<(Sort, &str)> =
            entries.iter().map(|entry| (entry.value.sort, entry.value.text.as_str())).collect();
        let found = files(true).into_iter().filter(|file| !main.contains(file)).map(|file| {
            let written = self.files.written_values(std::slice::from_ref(file));
            let count = written.iter().filter(|(sort, text)| cited.contains(&(*sort, text.as_str()))).count();
            (file.clone(), count)
        });
        found.filter(|&(_, count)| count > 0).collect()
    }

    /// The common values of the sorts that are to be named.
    fn wanted(&self) -> (Vec<Sort>, Vec<Value>) {
        let mut sorts = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        for report in &self.judgement.sorts {
            if matches!(report.answer, Answer::Bypassed | Answer::Absent) {
                sorts.push(report.sort);
                values.extend(report.common.iter().cloned());
            }
        }
        values.sort_by(|first, second| {
            let counts = second.places.len().cmp(&first.places.len());
            counts.then_with(|| (first.sort, &first.text).cmp(&(second.sort, &second.text)))
        });
        (sorts, values)
    }

    /// Each value, once for each group of scenes that writes it: nothing links two groups.
    fn by_group(&self, value: Value) -> Vec<Value> {
        if !self.is_split() {
            return vec![value];
        }
        let mut found: BTreeMap<Option<usize>, Vec<Place>> = BTreeMap::new();
        for place in &value.places {
            found.entry(self.group_of(&place.path)).or_default().push(place.clone());
        }
        found.into_values().map(|places| Value { places, ..value.clone() }).collect()
    }

    fn instruction(&self) -> Option<Instruction> {
        let (sorts, values) = self.wanted();
        let duplicates = self.judgement.shadows.duplicates.clone();
        if sorts.is_empty() && duplicates.is_empty() {
            return None;
        }
        let more = values.len().saturating_sub(CITED);
        let mut taken = destination::Taken::default();
        let parts = values.into_iter().flat_map(|value| self.by_group(value));
        let mut entries: Vec<Entry> = parts.map(|value| self.entry(value, &mut taken)).collect();
        // Every destination is decided before the list is cut: a sort is not scattered by a value
        // that is not cited.
        self.gather(&mut entries);
        // A value of several groups counts once: its entries follow one another.
        let mut told: BTreeSet<(Sort, String)> = BTreeSet::new();
        let mut apart: Vec<String> = Vec::new();
        entries.retain(|entry| {
            let key = (entry.value.sort, entry.value.text.clone());
            if told.contains(&key) {
                if !apart.contains(&key.1) {
                    apart.push(key.1);
                }
                return true;
            }
            told.len() < CITED && told.insert(key)
        });
        let paths: BTreeSet<&str> = entries.iter().map(|entry| entry.destination.as_str()).collect();
        let targets: Vec<Target> = paths
            .into_iter()
            .map(|path| {
                let file = self.files.by_path.get(path);
                let is_library = file.is_none_or(|file| file.is_library);
                let importers = if is_library { self.importers(path, &entries) } else { Vec::new() };
                Target { path: path.to_owned(), is_new: file.is_none(), is_library, importers }
            })
            .collect();
        let places = || entries.iter().flat_map(|entry| &entry.value.places);
        let mut scenes: BTreeSet<&str> = entries.iter().flat_map(|entry| self.readers(&entry.value)).collect();
        scenes.extend(duplicates.iter().flat_map(|local| self.scenes_reading(&local.path)));
        let mut touched: BTreeSet<&str> = places().map(|place| place.path.as_str()).collect();
        touched.extend(duplicates.iter().map(|local| local.path.as_str()));
        touched.extend(targets.iter().map(|target| target.path.as_str()));
        touched.extend(targets.iter().flat_map(|target| target.importers.iter().map(|(file, _)| file.as_str())));
        let mut checked = scenes.clone();
        checked.extend(touched.iter().flat_map(|path| self.scenes_reading(path)));
        let same_names = self.same_names(&entries, &targets, &mut taken);
        Some(Instruction {
            same_names,
            sorts,
            more,
            apart,
            scenes: checked.into_iter().map(str::to_owned).collect(),
            filmed: scenes.into_iter().map(str::to_owned).collect(),
            has_strict: places().any(|place| self.is_strict(&place.path)),
            has_mounted: places().any(|place| self.map.mounted.contains(&place.path)),
            known_names: self.known_names(),
            unchecked: self.unchecked(&touched, &self.to_check()),
            left_aside: self.left_aside(&entries),
            duplicates,
            targets,
            entries,
        })
    }
}

/// What `--structure` advises: the values judged, the drawings, and the first step to take.
#[derive(Debug)]
pub struct Advice {
    /// The answers about the values.
    pub judgement: Judgement,
    /// Whether the files the configuration ignores change an answer.
    pub is_skewed: bool,
    /// The first step, about the values.
    pub step: Option<Instruction>,
    /// The second step, about the components, once the values are settled.
    pub components: Option<ComponentStep>,
    /// What is drawn or animated several times.
    pub drawings: Drawings,
    /// Assembled pieces, pages and finishing.
    pub stages: Stages,
    /// The third, fourth or fifth step, when the earlier ones have nothing to do.
    pub later: Option<LaterStep>,
    /// The first stage that is `to check` and stops the next ones, when nothing else is proposed.
    pub to_check_first: Option<&'static str>,
    /// What the folders and their names tell.
    pub folders: FolderReview,
    /// The order of the folders, written or deduced from the calls.
    pub layers: Vec<Folder>,
    /// The orders to write in the configuration.
    pub proposed: Vec<Proposal>,
    /// What the foundation is worth, and what to aim at.
    pub foundation: Foundation,
}

/// What finishing is made of, for each main scene: what it is, its places and the state it reads.
fn left_of(drawn: &Drawings) -> Vec<later::Drawn> {
    let scenes = drawn.scenes.iter().filter(|scene| !scene.aside);
    scenes
        .map(|scene| {
            let animations = scene.animations.iter().map(|one| later::Left {
                title: format!("animation ~{}", one.spring),
                places: one.places.clone(),
                varies: Vec::new(),
                state: one.reads.clone(),
                is_compared: false,
            });
            let drawings = scene.drawings.iter().map(|one| later::Left {
                title: one.shape.clone(),
                places: one.places.clone(),
                varies: one.varies.iter().map(|&what| what.to_owned()).collect(),
                state: one.reads.clone(),
                is_compared: true,
            });
            (scene.name.clone(), scene.path.clone(), animations.chain(drawings).collect())
        })
        .collect()
}

/// What the advice takes from outside the scenes.
#[derive(Debug)]
pub struct Given<'files> {
    /// What the folders and their names tell.
    pub folders: FolderReview,
    /// The orders written in the configuration.
    pub orders: &'files [Order],
    /// Every file of the project.
    pub files: &'files [String],
}

/// The judgement of the project and, when something is to be done, the first step: one at a time.
#[must_use]
pub fn advice(reads: &[Arc<ReadFile<'_>>], map: &Construction, given: Given<'_>) -> Advice {
    let Given { folders, orders, files: listed } = given;
    let files = Files::new(reads, map);
    let judgement = judgement(&files, map);
    let drawn = drawings(&files, map);
    let project = Placement { files, map, judgement: &judgement, groups: map.groups() };
    let step = project.instruction();
    let is_settled = matches!(judgement.answer, Answer::Present | Answer::NotNeeded);
    let is_wanted = matches!(drawn.answer, Answer::Absent | Answer::Bypassed);
    let components = (step.is_none() && is_settled && is_wanted).then(|| project.components(&drawn));
    let found = stages(reads, &project.files, map, &drawn);
    let is_open = step.is_none() && is_settled && matches!(drawn.answer, Answer::Present | Answer::NotNeeded);
    let to_check_first = if step.is_none() && judgement.answer == Answer::ToCheck {
        Some("values")
    } else if step.is_none() && drawn.answer == Answer::ToCheck {
        Some("generic components")
    } else {
        None
    };
    let layers = layers(map, orders);
    let known = Known {
        drawn: &drawn,
        layers: &layers,
        targets: step.as_ref().map(|step| step.targets.as_slice()),
        components: components.as_ref(),
        has_folder_faults: !folders.faults.is_empty(),
        to_check_first,
    };
    let goal = project.goal(&known);
    let proposed = project.proposed(&goal.stages, &layers, listed);
    let foundation = project.foundation(&known, goal);
    // One step at a time: the calls between folders come before the last three stages.
    let is_open = is_open && !foundation.starts_with_calls();
    let later = is_open.then(|| project.later(&found, &left_of(&drawn))).flatten();
    let to_check_first = if to_check_first.is_some() {
        to_check_first
    } else {
        let is_stuck = is_open && later.as_ref().is_none_or(|one| one.scenes.is_empty());
        is_stuck.then(|| found.to_check_first()).flatten()
    };
    let is_skewed = map.is_skewed && {
        let mut naive = map.clone();
        naive.is_skewed = false;
        for scene in &mut naive.scenes {
            scene.ignored.clear();
        }
        let answers = |judgement: &Judgement| {
            let scenes = judgement.scenes.iter().flat_map(|scene| scene.sorts.iter().map(|report| report.answer));
            judgement.sorts.iter().map(|report| report.answer).chain(scenes).collect::<Vec<_>>()
        };
        let drawn_answers = |found: &Drawings| {
            let scenes = found.scenes.iter().map(|scene| scene.answer);
            std::iter::once(found.answer).chain(scenes).collect::<Vec<_>>()
        };
        let plain = Files::new(reads, &naive);
        answers(&self::judgement(&plain, &naive)) != answers(project.judgement)
            || drawn_answers(&self::drawings(&plain, &naive)) != drawn_answers(&drawn)
    };
    Advice {
        judgement,
        is_skewed,
        step,
        components,
        drawings: drawn,
        stages: found,
        later,
        to_check_first,
        folders,
        layers,
        proposed,
        foundation,
    }
}
