//! The third, fourth and fifth steps: what to do, in which file, data only.

use super::project::{Placement, common_folder, default_name, first_free, folder_of, is_folder_named, relative};
use crate::model::assemblies::{Near, Sequence};
use crate::model::drawings::Spot;
use crate::model::pages::Block;
use crate::model::stages::Stages;
use crate::model::structure::{Role, UnitKind, is_aside};
use crate::model::values::Answer;
use std::collections::BTreeSet;

/// How many entries a scene tells.
const CITED_TASKS: usize = 5;

/// The file of a component, whether it is new, and who has to import it.
type ComponentHome = (String, bool, Vec<(String, String)>);

/// A scene, its file, its entries and how many more it has.
pub type SceneTasks = (String, String, Vec<Task>, usize);

/// A drawing or animation left.
pub(super) struct Left {
    pub title: String,
    pub places: Vec<Spot>,
    /// What differs between the copies, as the drawings told it.
    pub varies: Vec<String>,
    /// The state of the scene they read.
    pub state: Vec<String>,
    /// Whether the copies were compared beyond the state they read.
    pub is_compared: bool,
}

/// Said of what varies in an animation that reads no state: the copies are not compared further.
const NOT_COMPARED: &str = "not compared: read the places";

/// Said of an animation that reads a state: nothing but that state is compared.
const NOT_COMPARED_FURTHER: &str = "not compared further: read the places";

/// Why a sequence or a drawing with no possible destination is not proposed.
const NO_HOME: &str = "no file that a step may change can hold the component (not a test, an example, a prototype or a generated file): not proposed";

/// A scene, its file, and what is left in it.
pub(super) type Drawn = (String, String, Vec<Left>);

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
    /// The `import` lines to write in the destination.
    pub writes: Vec<String>,
    /// The component that writes it already: it is called, none is written.
    pub original: Option<String>,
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
    /// What is told and not proposed, and why.
    pub left: Vec<String>,
}

/// How many arguments of a near component are cited.
const CITED_VALUES: usize = 5;

/// The other cuts of the lines of a sequence, which are told nowhere else.
fn folded_note(one: &Sequence) -> Option<String> {
    let cuts: Vec<String> = one.folded.iter().map(|calls| calls.join(" + ")).collect();
    let what = if cuts.len() == 1 { "cut" } else { "cuts" };
    (!cuts.is_empty()).then(|| format!("{} other {what} of these lines folded here: {}", cuts.len(), cuts.join("; ")))
}

/// What is said of a component that may play the role of a sequence.
fn doubt(near: &Near) -> String {
    let mut values: Vec<String> = near.own_values.iter().take(CITED_VALUES).cloned().collect();
    let more = near.own_values.len().saturating_sub(CITED_VALUES);
    if more > 0 {
        values.push(format!("and {more} more"));
    }
    format!(
        "`{}` writes only this sequence, with its own values for: {}; if it plays the same role, give it these parameters (present value as default) and call it instead of writing another",
        near.name,
        values.join("; ")
    )
}

impl Placement<'_> {
    /// Where a component that the places `spots` call can live: nothing when no file suits.
    fn shared_home(&self, spots: &[Spot]) -> Option<ComponentHome> {
        let places: BTreeSet<&str> = spots.iter().map(|spot| spot.path.as_str()).collect();
        if let (1, Some(only)) = (places.len(), places.first())
            && self.is_editable(only)
        {
            return Some(((*only).to_owned(), false, Vec::new()));
        }
        let group = places.first().and_then(|place| self.group_of(place));
        // Neither a test, an example or a generated file, nor another group's.
        let is_here = |path: &str| self.is_editable(path) && self.is_of_group(path, group);
        // No circle: a place does not have to import what imports it back.
        let is_usable = |path: &str| {
            self.is_editable_library(path)
                && self.is_of_group(path, group)
                && !self.circle(path, places.iter().copied())
        };
        let in_widgets = |path: &str| is_folder_named(folder_of(path), default_name::WIDGETS);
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
            .filter(|path| is_usable(path))
            .map(|path| (!in_widgets(path), std::cmp::Reverse(composites(path)), *path))
            .filter(|(is_elsewhere, std::cmp::Reverse(count), _)| !is_elsewhere || *count > 0)
            .collect();
        libraries.sort();
        let path = if let Some(found) = libraries.first() {
            found.2.to_owned()
        } else {
            let paths = self.files.by_path.keys().copied();
            let widgets = paths.filter(|path| is_here(path)).find(|path| in_widgets(path)).map(folder_of);
            let folder = widgets.or_else(|| common_folder(places.iter().copied())).unwrap_or_default();
            let stem = format!("{folder}{}", self.cased(default_name::WIDGETS));
            let path = first_free(&stem, ".plm", |path| self.is_new(path));
            if is_aside(&path) {
                return None;
            }
            path
        };
        let importers = self.importing(&path, places.clone());
        let is_new = self.is_new(&path);
        Some((path, is_new, importers))
    }

    /// The `import` lines that `destination` needs for the components it calls, those of the files
    /// `from`, and what a circle or a scene file makes impossible.
    fn written_imports(&self, destination: &str, from: &[(String, Option<String>)]) -> (Vec<String>, Vec<String>) {
        let (mut writes, mut notes) = (Vec::new(), Vec::new());
        for (file, surname) in from {
            for (_, path) in self.importing(file, BTreeSet::from([destination])) {
                let surname = surname.as_ref().map_or_else(String::new, |name| format!(" as {name}"));
                if !self.is_library(file) {
                    notes.push(format!("{file} is not a library: move the components called into one first"));
                } else if self.files.reached_by(file).contains(&destination) {
                    notes.push(format!("{file} imports {destination}: importing it back would be a circle"));
                } else {
                    writes.push(format!("import \"{path}\"{surname}"));
                }
            }
        }
        (writes, notes)
    }

    /// Where the original `component` of the file `path` is called from by the places `spots`:
    /// nothing when some place cannot import it.
    fn original_home(&self, path: &str, spots: &[Spot]) -> Option<Vec<(String, String)>> {
        let places: BTreeSet<&str> = spots.iter().map(|spot| spot.path.as_str()).collect();
        let is_seen = places.iter().all(|place| *place == path || self.sees(place, path));
        let is_importable = self.is_library(path) && !self.circle(path, places.iter().copied());
        (self.is_editable(path) && (is_seen || is_importable)).then(|| self.importing(path, places))
    }

    /// The folder for the parts that hold pages: the one the project has, else `pages/` beside
    /// the file.
    fn page_folder(&self, file: &str) -> String {
        let is_pages =
            |folder: &str| is_folder_named(folder, default_name::PAGES) || is_folder_named(folder, default_name::PAGE);
        let group = self.group_of(file);
        let paths = self.files.by_path.keys().copied();
        let mut found = paths.filter(|path| self.is_editable(path) && self.is_of_group(path, group)).map(folder_of);
        found
            .find(|folder| is_pages(folder))
            .map_or_else(|| format!("{}{}/", folder_of(file), self.cased(default_name::PAGES)), str::to_owned)
    }

    fn assembly_task(&self, one: &Sequence) -> Result<Task, String> {
        let title = one.calls.join(" + ");
        let mut task = Task {
            title,
            places: one.places.clone(),
            fixed: one.fixed.clone(),
            varies: one.varies.clone(),
            destination: String::new(),
            is_new: false,
            importers: Vec::new(),
            writes: Vec::new(),
            original: one.original.clone(),
            notes: Vec::new(),
        };
        if let (Some(name), Some(path)) = (&one.original, &one.original_in) {
            let Some(importers) = self.original_home(path, &one.places) else {
                return Err(format!(
                    "`{name}` ({path}) already writes {}, but the places cannot import it (a circle, or a file that no step changes): not proposed",
                    task.title
                ));
            };
            path.clone_into(&mut task.destination);
            task.importers = importers;
            task.notes.push(format!("`{name}` already writes it: call it"));
        } else {
            let Some((destination, is_new, importers)) = self.shared_home(&one.places) else {
                return Err(format!("{}: {NO_HOME}", task.title));
            };
            let (writes, notes) = self.written_imports(&destination, &one.from);
            (task.destination, task.is_new, task.importers, task.writes, task.notes) =
                (destination, is_new, importers, writes, notes);
            task.notes.extend(one.near.as_ref().map(doubt));
        }
        task.notes.extend(folded_note(one));
        Ok(task)
    }

    fn assembly_tasks(&self, stages: &Stages) -> (Vec<SceneTasks>, Vec<String>) {
        let (mut found, mut left) = (Vec::new(), Vec::new());
        let mut told: BTreeSet<Vec<Spot>> = BTreeSet::new();
        for scene in stages.assemblies.iter().filter(|scene| !scene.aside) {
            if !matches!(scene.answer, Answer::Absent | Answer::Bypassed) {
                continue;
            }
            let new: Vec<_> = scene.sequences.iter().filter(|one| !told.contains(&one.places)).collect();
            let mut tasks = Vec::new();
            for one in &new {
                match self.assembly_task(one) {
                    Ok(task) => tasks.push(task),
                    Err(why) => left.push(why),
                }
            }
            told.extend(new.iter().map(|one| one.places.clone()));
            let more = tasks.len().saturating_sub(CITED_TASKS);
            tasks.truncate(CITED_TASKS);
            if !tasks.is_empty() {
                found.push((scene.name.clone(), scene.path.clone(), tasks, more));
            }
        }
        (found, left)
    }

    /// One cut at a time: the biggest page, among those that hold no other page, of the first
    /// long file that has one. The scenes, and the long files of each, are looked at in order.
    fn page_tasks(&self, stages: &Stages) -> Vec<SceneTasks> {
        let scenes = stages.pages.iter().filter(|scene| !scene.aside);
        let wanted = scenes.filter(|scene| matches!(scene.answer, Answer::Absent | Answer::Bypassed));
        let found =
            wanted.flat_map(|scene| scene.files.iter().map(move |file| (scene, file))).find_map(|(scene, file)| {
                let holds_another = |block: &Block| {
                    file.pages.iter().any(|other| other != block && block.line <= other.line && other.end <= block.end)
                };
                let mut blocks: Vec<_> = file.pages.iter().filter(|block| !holds_another(block)).collect();
                blocks.sort_by_key(|block| (std::cmp::Reverse(block.end.saturating_sub(block.line)), block.line));
                (!blocks.is_empty()).then_some((scene, file, blocks))
            });
        let Some((scene, file, blocks)) = found else { return Vec::new() };
        let Some(block) = blocks.first() else { return Vec::new() };
        let name = block.what.split_whitespace().nth(1).unwrap_or(&block.what);
        let folder = self.page_folder(&file.path);
        let destination = first_free(&format!("{folder}{name}"), ".plm", |path| self.is_new(path));
        let mut notes = vec![
            format!("lines {} to {} of the file", block.line, block.end),
            format!("in {}, where the block was, write: include \"{}\"", file.path, relative(&file.path, &destination)),
            "the new file needs no `import`: a part reads what the scene and its other parts import".to_owned(),
        ];
        // The scene and its parts read what any of them imports, the surname too; a library and a
        // mounted file read their own imports only (`Files::is_part_of_a_scene`).
        let is_part = |path: &str| self.files.is_part_of_a_scene(path);
        let shared = self.files_of(&scene.path).iter().map(String::as_str);
        let shared = shared.filter(|path| is_part(&file.path) && is_part(path));
        let has_surname = std::iter::once(file.path.as_str())
            .chain(shared)
            .any(|path| self.files.by_path.get(path).is_some_and(|written| written.joins != written.imports));
        if has_surname {
            notes.push("a component imported `as name` is called `name.Component` there too; a value of that library is read without the name".to_owned());
        }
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
            writes: Vec::new(),
            original: None,
            notes,
        };
        vec![(scene.name.clone(), scene.path.clone(), vec![task], 0)]
    }

    /// What a shared movement or drawing is, once its destination is known.
    fn finishing_task(&self, one: &Left) -> Result<Task, String> {
        let Some((destination, is_new, importers)) = self.shared_home(&one.places) else {
            return Err(format!("{}: {NO_HOME}", one.title));
        };
        let state = one.state.iter().map(|read| format!("the state `{read}`, passed by the caller"));
        let mut varies: Vec<String> = one.varies.iter().cloned().chain(state).collect();
        if !one.is_compared {
            let said = if varies.is_empty() { NOT_COMPARED } else { NOT_COMPARED_FURTHER };
            varies.push(said.to_owned());
        }
        Ok(Task {
            title: one.title.clone(),
            places: one.places.clone(),
            fixed: vec!["the movement or the shape itself, with its spring".to_owned()],
            varies,
            destination,
            is_new,
            importers,
            writes: Vec::new(),
            original: None,
            notes: Vec::new(),
        })
    }

    fn finishing_tasks(&self, drawn: &[Drawn]) -> (Vec<SceneTasks>, Vec<String>) {
        let mut told: BTreeSet<Vec<Spot>> = BTreeSet::new();
        let (mut found, mut left) = (Vec::new(), Vec::new());
        for (name, path, entries) in drawn {
            let new: Vec<_> = entries.iter().filter(|one| !told.contains(&one.places)).collect();
            let mut tasks = Vec::new();
            for one in &new {
                match self.finishing_task(one) {
                    Ok(task) => tasks.push(task),
                    Err(why) => left.push(why),
                }
            }
            told.extend(new.iter().map(|one| one.places.clone()));
            let more = tasks.len().saturating_sub(CITED_TASKS);
            tasks.truncate(CITED_TASKS);
            if !tasks.is_empty() {
                found.push((name.clone(), path.clone(), tasks, more));
            }
        }
        (found, left)
    }

    /// The step of the first of the last three stages that has something to propose, with what the
    /// stages before it leave as it is.
    pub(super) fn later(&self, stages: &Stages, drawn: &[Drawn]) -> Option<LaterStep> {
        let is_to_do = |answer: Answer| matches!(answer, Answer::Absent | Answer::Bypassed);
        let (mut kind, mut scenes, mut left) = (None, Vec::new(), Vec::new());
        if is_to_do(stages.assembled) {
            (scenes, left) = self.assembly_tasks(stages);
            kind = Some(TaskKind::Assembly);
        }
        if scenes.is_empty() && stages.to_check_first().is_none() {
            if is_to_do(stages.paged) {
                let found = self.page_tasks(stages);
                if !found.is_empty() {
                    (kind, scenes) = (Some(TaskKind::Page), found);
                }
            }
            if scenes.is_empty() && stages.finishing() == "to do" {
                let (found, why) = self.finishing_tasks(drawn);
                if !found.is_empty() || !why.is_empty() {
                    (kind, scenes) = (Some(TaskKind::Finishing), found);
                    left.extend(why);
                }
            }
        }
        let kind = kind?;
        if scenes.is_empty() && left.is_empty() {
            return None;
        }
        let files = scenes.iter().flat_map(|(_, scene, tasks, _)| {
            // A component that gets parameters is checked where it is read too.
            let places = tasks.iter().flat_map(|task| {
                let original = task.original.is_some().then_some(task.destination.as_str());
                task.places.iter().map(|spot| spot.path.as_str()).chain(original)
            });
            places.flat_map(|path| self.scenes_reading(path)).chain(std::iter::once(scene.as_str()))
        });
        let check: BTreeSet<String> = files.map(str::to_owned).collect();
        Some(LaterStep { kind, check: check.into_iter().collect(), scenes, left })
    }
}
