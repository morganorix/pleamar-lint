//! The third, fourth and fifth steps: what to do, in which file, data only.

use super::project::{Placement, common_folder, default_name, folder_of};
use crate::model::drawings::Spot;
use crate::model::stages::Stages;
use crate::model::structure::{Role, UnitKind};
use crate::model::values::Answer;
use std::collections::BTreeSet;

/// How many entries a scene tells.
const CITED_TASKS: usize = 5;

/// A scene, its file, its entries and how many more it has.
pub type SceneTasks = (String, String, Vec<Task>, usize);

/// A scene, its file, and each drawing or animation left: title, places and state read.
pub(super) type Drawn = (String, String, Vec<(String, Vec<Spot>, Vec<String>)>);

/// Which of the three stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    /// Stage 3: a sequence of calls to make a component of.
    Assembly,
    /// Stage 4: a page to move into a part.
    Page,
    /// Stage 5: an animation or a drawing to share.
    Finishing,
}

/// One thing to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    /// What it is about.
    pub title: String,
    /// Where it is written, the line of the first call or of the page.
    pub places: Vec<Spot>,
    /// What goes into the new piece.
    pub fixed: Vec<String>,
    /// What becomes its parameters or stays with the caller.
    pub varies: Vec<String>,
    /// The file to create or complete.
    pub destination: String,
    /// Whether it does not exist yet.
    pub is_new: bool,
    /// The files that have to import it, with the path to write.
    pub importers: Vec<(String, String)>,
    /// Said under it: the original, a doubt or what else is there.
    pub notes: Vec<String>,
}

/// The step of one of the last stages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaterStep {
    /// Which stage.
    pub kind: TaskKind,
    /// Each scene with its entries, and how many more it has.
    pub scenes: Vec<SceneTasks>,
    /// The scenes to check.
    pub check: Vec<String>,
}

impl Placement<'_> {
    /// Where a component that the places `spots` call, built from the files `from`, can live.
    fn shared_home(&self, spots: &[Spot], from: &[String]) -> (String, bool, Vec<(String, String)>) {
        let places: BTreeSet<&str> = spots.iter().map(|spot| spot.path.as_str()).collect();
        if let (1, Some(only)) = (places.len(), places.first()) {
            return ((*only).to_owned(), false, Vec::new());
        }
        // No circle: neither a place nor a file it calls has to import what imports it back.
        let is_usable = |path: &str| {
            self.is_editable_library(path)
                && !self.circle(path, places.iter().copied())
                && from.iter().all(|file| file == path || !self.sees(file, path))
        };
        let in_widgets = |path: &str| {
            let folder = folder_of(path).trim_end_matches('/');
            folder.rsplit('/').next().is_some_and(|last| last.eq_ignore_ascii_case(default_name::WIDGETS))
        };
        let reached: BTreeSet<&str> = places
            .iter()
            .flat_map(|place| self.scenes_reading(place))
            .flat_map(|scene| self.files_of(scene).iter().map(String::as_str))
            .collect();
        // A library of a `widgets` folder first, else the one with the most components that call others.
        let callers: BTreeSet<usize> = self
            .map
            .units
            .iter()
            .filter_map(|unit| match &unit.kind {
                UnitKind::Component(Role::Generic { callers } | Role::Shared { callers, .. }) => Some(callers),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        let composites = |path: &str| {
            let units = self.map.units.iter().enumerate();
            units.filter(|(number, unit)| unit.path == path && callers.contains(number)).count()
        };
        let mut libraries: Vec<(bool, std::cmp::Reverse<usize>, &str)> = reached
            .iter()
            .filter(|path| self.is_library(path) && is_usable(path))
            .map(|path| (!in_widgets(path), std::cmp::Reverse(composites(path)), *path))
            .filter(|(is_elsewhere, std::cmp::Reverse(count), _)| !is_elsewhere || *count > 0)
            .collect();
        libraries.sort();
        let path = libraries.first().map_or_else(
            || {
                let widgets = self.files.by_path.keys().copied().find(|path| in_widgets(path)).map(folder_of);
                let folder = widgets.or_else(|| common_folder(places.iter().copied())).unwrap_or_default();
                let mut path = format!("{folder}{}.plm", self.cased(default_name::WIDGETS));
                let mut number = 1;
                while !self.is_new(&path) {
                    number += 1;
                    path = format!("{folder}{}_{number}.plm", self.cased(default_name::WIDGETS));
                }
                path
            },
            |found| found.2.to_owned(),
        );
        let importers = self.importing(&path, places.clone());
        let is_new = self.is_new(&path);
        (path, is_new, importers)
    }

    /// The folder for the parts that hold pages: the one the project has, else `pages/` beside
    /// the file.
    fn page_folder(&self, file: &str) -> String {
        let is_pages = |folder: &str| {
            let last = folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            last.eq_ignore_ascii_case(default_name::PAGES) || last.eq_ignore_ascii_case("page")
        };
        let group = self.group_of(file);
        let mut found = self.files.by_path.keys().copied().filter(|path| self.is_of_group(path, group)).map(folder_of);
        found
            .find(|folder| is_pages(folder))
            .map_or_else(|| format!("{}{}/", folder_of(file), self.cased(default_name::PAGES)), str::to_owned)
    }

    fn assembly_tasks(&self, stages: &Stages, told: &mut BTreeSet<Vec<Spot>>) -> Vec<SceneTasks> {
        let mut found = Vec::new();
        for scene in stages.assemblies.iter().filter(|scene| !scene.aside) {
            if !matches!(scene.answer, Answer::Absent | Answer::Bypassed) {
                continue;
            }
            let new: Vec<_> = scene.sequences.iter().filter(|one| !told.contains(&one.places)).collect();
            let tasks: Vec<Task> = new
                .iter()
                .take(CITED_TASKS)
                .map(|one| {
                    let (destination, is_new, importers) = self.shared_home(&one.places, &one.from);
                    let mut notes = Vec::new();
                    if let Some(original) = &one.original {
                        notes.push(format!("`{original}` already writes it: call it"));
                    }
                    Task {
                        title: one.calls.join(" + "),
                        places: one.places.clone(),
                        fixed: one.fixed.clone(),
                        varies: one.varies.clone(),
                        destination,
                        is_new,
                        importers,
                        notes,
                    }
                })
                .collect();
            told.extend(new.iter().map(|one| one.places.clone()));
            if !tasks.is_empty() {
                found.push((scene.name.clone(), scene.path.clone(), tasks, new.len().saturating_sub(CITED_TASKS)));
            }
        }
        found
    }

    /// One cut at a time: the biggest page of the longest file of the first scene.
    fn page_tasks(&self, stages: &Stages) -> Vec<SceneTasks> {
        let scenes = stages.pages.iter().filter(|scene| !scene.aside);
        let mut found = scenes.filter(|scene| matches!(scene.answer, Answer::Absent | Answer::Bypassed));
        let Some((scene, file)) = found.find_map(|scene| scene.files.first().map(|file| (scene, file))) else {
            return Vec::new();
        };
        let mut blocks: Vec<_> = file.pages.iter().collect();
        blocks.sort_by_key(|block| (std::cmp::Reverse(block.end.saturating_sub(block.line)), block.line));
        let Some(block) = blocks.first() else { return Vec::new() };
        let name = block.what.split_whitespace().nth(1).unwrap_or(&block.what);
        let folder = self.page_folder(&file.path);
        let mut destination = format!("{folder}{name}.plm");
        let mut number = 1;
        while !self.is_new(&destination) {
            number += 1;
            destination = format!("{folder}{name}_{number}.plm");
        }
        let mut notes = vec![format!("lines {} to {} of the file", block.line, block.end)];
        let others: Vec<String> =
            blocks.iter().skip(1).map(|one| format!("{} (line {})", one.what, one.line)).collect();
        if !others.is_empty() {
            let shown: Vec<&str> = others.iter().take(CITED_TASKS - 1).map(String::as_str).collect();
            let more = others.len().saturating_sub(CITED_TASKS - 1);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            notes.push(format!("later, one at a time: {}{more}", shown.join(", ")));
        }
        let task = Task {
            title: format!("{} of {}: {} lines of code", block.what, file.path, file.code_lines),
            places: vec![Spot { path: file.path.clone(), line: block.line }],
            fixed: Vec::new(),
            varies: Vec::new(),
            destination,
            is_new: true,
            importers: Vec::new(),
            notes,
        };
        vec![(scene.name.clone(), scene.path.clone(), vec![task], 0)]
    }

    fn finishing_tasks(&self, drawn: &[Drawn]) -> Vec<SceneTasks> {
        let mut told: BTreeSet<Vec<Spot>> = BTreeSet::new();
        let mut found = Vec::new();
        for (name, path, entries) in drawn {
            let new: Vec<_> = entries.iter().filter(|one| !told.contains(&one.1)).collect();
            let tasks: Vec<Task> = new
                .iter()
                .take(CITED_TASKS)
                .map(|(title, places, state)| {
                    let (destination, is_new, importers) = self.shared_home(places, &[]);
                    Task {
                        title: title.clone(),
                        places: places.clone(),
                        fixed: vec!["the movement or the shape itself, with its spring".to_owned()],
                        varies: state.iter().map(|one| format!("the state `{one}`, passed by the caller")).collect(),
                        destination,
                        is_new,
                        importers,
                        notes: Vec::new(),
                    }
                })
                .collect();
            told.extend(new.iter().map(|one| one.1.clone()));
            if !tasks.is_empty() {
                found.push((name.clone(), path.clone(), tasks, new.len().saturating_sub(CITED_TASKS)));
            }
        }
        found
    }

    /// The step of the first of the last three stages that has something to do.
    pub(super) fn later(&self, stages: &Stages, drawn: &[Drawn]) -> Option<LaterStep> {
        let is_to_do = |answer: Answer| matches!(answer, Answer::Absent | Answer::Bypassed);
        let (kind, scenes) = if is_to_do(stages.assembled) {
            (TaskKind::Assembly, self.assembly_tasks(stages, &mut BTreeSet::new()))
        } else if stages.assembled == Answer::ToCheck {
            return None;
        } else if is_to_do(stages.paged) {
            (TaskKind::Page, self.page_tasks(stages))
        } else if stages.paged == Answer::ToCheck || stages.finishing() != "to do" {
            return None;
        } else {
            (TaskKind::Finishing, self.finishing_tasks(drawn))
        };
        if scenes.is_empty() {
            return None;
        }
        let files = scenes.iter().flat_map(|(_, scene, tasks, _)| {
            let places = tasks.iter().flat_map(|task| task.places.iter().map(|spot| spot.path.as_str()));
            places.flat_map(|path| self.scenes_reading(path)).chain(std::iter::once(scene.as_str()))
        });
        let check: BTreeSet<String> = files.map(str::to_owned).collect();
        Some(LaterStep { kind, check: check.into_iter().collect(), scenes })
    }
}
