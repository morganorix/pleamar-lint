//! What the foundation of a project is worth, and what to aim at when it has to be made again. No
//! question is asked twice: this gathers the answers about the values, the drawings, the calls
//! between folders and the names, already given.

use super::components::{ComponentStep, Home};
use super::destination::Target;
use super::project::{Placement, common_folder};
use crate::core::path::parent_folder;
use crate::model::answer::Answer;
use crate::model::drawings::Drawings;
use crate::model::folders::{self, calling_folders, default_name};
use crate::model::layers::{Folder, Loop, Pair, Site};
use crate::model::structure::{Role, SceneMap, UnitKind};
use crate::model::values::{SceneReport, Sort};
use std::collections::{BTreeMap, BTreeSet};

/// What a foundation is worth, for a scene or for the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Verdict {
    /// Something is missing or contradicts itself: what is built on it will have to be made again.
    ToRebuild,
    /// It is there, and the code goes round it.
    ToImprove,
    /// None of this.
    Sound,
    /// A file that is missing, generated or ignored may change the verdict.
    #[default]
    ToCheck,
}

impl Verdict {
    /// Every verdict, in the order they are told.
    pub const ALL: [Self; 4] = [Self::ToRebuild, Self::ToImprove, Self::Sound, Self::ToCheck];

    /// Its words in the output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ToRebuild => "to rebuild",
            Self::ToImprove => "to improve",
            Self::Sound => "sound",
            Self::ToCheck => "to check",
        }
    }

    /// That of a project, from those of its main scenes. Rebuilding is asked when more than half of
    /// the scenes that could be judged ask for it.
    fn of_project(scenes: &[Self], has_folder_faults: bool) -> Self {
        let count = |wanted: Self| scenes.iter().filter(|one| **one == wanted).count();
        let (rebuilt, open) = (count(Self::ToRebuild), count(Self::ToCheck));
        if rebuilt * 2 > scenes.len() - open {
            Self::ToRebuild
        } else if scenes.is_empty() || (open > 0 && (rebuilt + open) * 2 > scenes.len()) {
            Self::ToCheck
        } else if has_folder_faults || rebuilt > 0 || count(Self::ToImprove) > 0 {
            Self::ToImprove
        } else if open > 0 {
            Self::ToCheck
        } else {
            Self::Sound
        }
    }
}

/// What is blamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// Values of a sort are repeated and nothing names any.
    Unnamed(Sort),
    /// Drawings are repeated and no generic component exists.
    NoComponent,
    /// Folders call each other in a circle.
    Circle(Loop),
    /// Two folders call each other, neither way being that of most calls.
    NoDirection(Pair),
    /// Values of a sort have names, and the code repeats them.
    PassedOver(Sort),
    /// Generic components exist, and drawings are repeated beside them.
    Redrawn,
}

impl Cause {
    /// What a scene with this fault is worth.
    #[must_use]
    pub const fn verdict(&self) -> Verdict {
        match self {
            Self::Unnamed(_) | Self::NoComponent | Self::Circle(_) | Self::NoDirection(_) => Verdict::ToRebuild,
            Self::PassedOver(_) | Self::Redrawn => Verdict::ToImprove,
        }
    }
}

/// A fault, and the main scenes that have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reproach {
    /// What is blamed.
    pub cause: Cause,
    /// How many common values or drawings, over these scenes; none for folders.
    pub repeated: usize,
    /// How many lines write them.
    pub lines: usize,
    /// The names of the scenes.
    pub scenes: Vec<String>,
}

/// The verdict on one main scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneVerdict {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// What it is worth.
    pub verdict: Verdict,
}

/// What a stage of the target is for, from the bottom up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StageRole {
    /// The common values.
    Values,
    /// The generic components.
    Components,
    /// The components that read a state and that several places use.
    Widgets,
    /// The scenes and what each of them alone uses.
    Pages,
}

impl StageRole {
    /// Its words in the output.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Values => "values",
            Self::Components => "generic components",
            Self::Widgets => "shared pieces that use a state",
            Self::Pages => "scenes and their own pieces",
        }
    }
}

/// A file or a folder of the target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aim {
    /// Its path; a folder ends with `/`, the root being `./`.
    pub path: String,
    /// Whether it does not exist yet.
    pub is_new: bool,
}

/// A piece to put elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Displaced {
    /// Its name.
    pub name: String,
    /// Its file.
    pub path: String,
    /// The line that declares it.
    pub line: usize,
    /// The folder it goes to.
    pub to: String,
}

/// One stage of the target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    /// What it is for.
    pub role: StageRole,
    /// Its files and folders.
    pub aims: Vec<Aim>,
    /// The pieces to put there.
    pub pieces: Vec<Displaced>,
}

/// What the calls between folders tell of an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallOrder {
    /// No folder calls another.
    Nothing,
    /// They contradict each other.
    Contradicted,
    /// They all go one way.
    OneWay,
}

/// What to do first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstStep {
    /// The instruction about the values.
    Values,
    /// The instruction about the components.
    Components,
    /// The calls that close a circle or go both ways.
    Calls(Vec<Site>),
}

/// What to aim at. It is a proposal: nothing is written nor moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    /// What the calls tell; they are not the reason of the order proposed.
    pub calls: CallOrder,
    /// The stages, from the bottom up; those with nothing to hold are left out.
    pub stages: Vec<Stage>,
    /// The first step; the next ones are told once it is done.
    pub step: Option<FirstStep>,
}

/// The foundation of the project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Foundation {
    /// What it is worth.
    pub verdict: Verdict,
    /// The main scenes.
    pub scenes: Vec<SceneVerdict>,
    /// What is blamed, the gravest first.
    pub reproaches: Vec<Reproach>,
    /// Whether the names of the folders and files count against it.
    pub has_folder_faults: bool,
    /// What the scenes to check could not read.
    pub unread: BTreeSet<String>,
    /// What to aim at, when it is to rebuild.
    pub goal: Option<Goal>,
}

impl Foundation {
    /// How many main scenes have this verdict.
    #[must_use]
    pub fn count(&self, verdict: Verdict) -> usize {
        self.scenes.iter().filter(|scene| scene.verdict == verdict).count()
    }

    /// Whether the first step is about the calls: no other one is told then.
    #[must_use]
    pub fn starts_with_calls(&self) -> bool {
        matches!(self.goal, Some(Goal { step: Some(FirstStep::Calls(_)), .. }))
    }
}

/// Whether a file of `scene` is in the folder `stage`.
fn uses(scene: &SceneMap, stage: &str) -> bool {
    scene.files.iter().any(|file| file.strip_prefix(stage).is_some_and(|rest| rest.starts_with('/')))
}

/// A fault while its scenes are gathered: what is repeated and the lines that write it.
struct Gathered {
    cause: Cause,
    repeated: BTreeSet<String>,
    lines: BTreeSet<(String, usize)>,
    scenes: Vec<String>,
}

/// The faults of the main scenes, each told once.
#[derive(Default)]
struct Faults(Vec<Gathered>);

impl Faults {
    fn add(
        &mut self,
        cause: Cause,
        scene: &str,
        repeated: impl IntoIterator<Item = String>,
        lines: impl IntoIterator<Item = (String, usize)>,
    ) {
        let rank = self.0.iter().position(|one| one.cause == cause).unwrap_or_else(|| {
            self.0.push(Gathered { cause, repeated: BTreeSet::new(), lines: BTreeSet::new(), scenes: Vec::new() });
            self.0.len() - 1
        });
        let Some(found) = self.0.get_mut(rank) else { return };
        found.scenes.push(scene.to_owned());
        found.repeated.extend(repeated);
        found.lines.extend(lines);
    }

    /// The gravest first, then in the order they were met.
    fn told(self) -> Vec<Reproach> {
        let (graver, others): (Vec<_>, Vec<_>) =
            self.0.into_iter().partition(|one| one.cause.verdict() == Verdict::ToRebuild);
        let told = graver.into_iter().chain(others);
        told.map(|Gathered { cause, repeated, lines, scenes }| Reproach {
            cause,
            repeated: repeated.len(),
            lines: lines.len(),
            scenes,
        })
        .collect()
    }
}

/// The values of `scene` that are blamed.
fn blame_values(scene: &SceneReport, faults: &mut Faults) {
    for report in &scene.sorts {
        let cause = match report.answer {
            Answer::Absent => Cause::Unnamed(report.sort),
            Answer::Bypassed => Cause::PassedOver(report.sort),
            Answer::NotNeeded | Answer::Present | Answer::ToCheck => continue,
        };
        let places = report.common.iter().flat_map(|value| &value.places);
        faults.add(
            cause,
            &scene.name,
            report.common.iter().map(|value| value.text.clone()),
            places.map(|place| (place.path.clone(), place.line)),
        );
    }
}

/// What is known when the foundation is judged.
pub(super) struct Known<'files> {
    pub drawn: &'files Drawings,
    pub layers: &'files [Folder],
    /// The files of the first step, when there is one to take.
    pub targets: Option<&'files [Target]>,
    /// The second step, when it is the one to take.
    pub components: Option<&'files ComponentStep>,
    pub has_folder_faults: bool,
    /// The first stage that is `to check` and stops the next ones.
    pub to_check_first: Option<&'static str>,
}

impl Placement<'_> {
    /// The verdict on the foundation, and what to aim at when it is to rebuild.
    pub(super) fn foundation(&self, known: &Known<'_>, goal: Goal) -> Foundation {
        let mut faults = Faults::default();
        let mut unread = BTreeSet::new();
        let mut scenes = Vec::new();
        for scene in self.judgement.scenes.iter().filter(|scene| !scene.aside) {
            let before: Vec<usize> = faults.0.iter().map(|one| one.scenes.len()).collect();
            blame_values(scene, &mut faults);
            let drawn = known.drawn.scenes.iter().find(|one| one.path == scene.path);
            let answer = drawn.map(|one| one.answer).unwrap_or_default();
            if let (Some(drawn), Answer::Absent | Answer::Bypassed) = (drawn, answer) {
                let cause = if answer == Answer::Absent { Cause::NoComponent } else { Cause::Redrawn };
                let spots = drawn.drawings.iter().flat_map(|one| &one.places);
                let shapes = drawn.drawings.iter().map(|one| one.shape.clone());
                faults.add(cause, &scene.name, shapes, spots.map(|spot| (spot.path.clone(), spot.line)));
            }
            self.blame_calls(scene, known.layers, &mut faults);

            // The faults that this scene has just been added to.
            let own = faults.0.iter().enumerate().filter(|(rank, one)| before.get(*rank) != Some(&one.scenes.len()));
            let own: Vec<Verdict> = own.map(|(_, one)| one.cause.verdict()).collect();
            let is_open = scene.is_to_check() || answer == Answer::ToCheck;
            let verdict = if own.contains(&Verdict::ToRebuild) {
                Verdict::ToRebuild
            } else if is_open {
                unread.extend([&scene.missing, &scene.ignored, &scene.generated].into_iter().flatten().cloned());
                Verdict::ToCheck
            } else if own.is_empty() {
                Verdict::Sound
            } else {
                Verdict::ToImprove
            };
            scenes.push(SceneVerdict { name: scene.name.clone(), path: scene.path.clone(), verdict });
        }
        let each: Vec<Verdict> = scenes.iter().map(|scene| scene.verdict).collect();
        let verdict = Verdict::of_project(&each, known.has_folder_faults);
        let goal = (verdict == Verdict::ToRebuild).then_some(goal);
        Foundation {
            verdict,
            scenes,
            reproaches: faults.told(),
            has_folder_faults: known.has_folder_faults,
            unread,
            goal,
        }
    }

    /// The circles and the pairs without a direction that hold a folder `scene` uses.
    fn blame_calls(&self, scene: &SceneReport, layers: &[Folder], faults: &mut Faults) {
        let Some(map) = self.map.scenes.iter().find(|map| self.path_of(map.scene) == Some(scene.path.as_str())) else {
            return;
        };
        for folder in layers {
            for found in folder.loops.iter().filter(|found| found.stages.iter().any(|stage| uses(map, stage))) {
                faults.add(Cause::Circle(found.clone()), &scene.name, [], []);
            }
            let unclear = folder.pairs.iter().filter(|pair| !pair.is_clear());
            for pair in unclear.filter(|pair| uses(map, &pair.upper) || uses(map, &pair.lower)) {
                faults.add(Cause::NoDirection(pair.clone()), &scene.name, [], []);
            }
        }
    }

    /// What to aim at. Its order is that of the practice, whatever the calls tell.
    pub(super) fn goal(&self, known: &Known<'_>) -> Goal {
        let mut values = Stage { role: StageRole::Values, aims: Vec::new(), pieces: Vec::new() };
        if let Some(targets) = known.targets {
            let aim = |target: &Target| Aim { path: target.path.clone(), is_new: target.is_new };
            values.aims.extend(targets.iter().map(aim));
        } else {
            let named = self.files.by_path.iter().filter(|(path, file)| {
                self.is_editable_library(path) && !file.named.is_empty() && self.map.is_judged(path)
            });
            values.aims.extend(named.map(|(path, _)| Aim { path: (*path).to_owned(), is_new: false }));
        }
        let (components, widgets) = self.common_stages(known);
        let pages = self.pages(&[&components, &widgets]);

        let mut goes_back: Vec<Site> = Vec::new();
        for folder in known.layers {
            goes_back.extend(folder.loops.iter().map(|found| found.site.clone()));
            let unclear = folder.pairs.iter().filter(|pair| !pair.is_clear());
            goes_back.extend(unclear.filter_map(|pair| pair.backward_sites.first().cloned()));
        }
        goes_back.sort();
        goes_back.dedup();
        let calls = if known.layers.iter().all(|folder| folder.pairs.is_empty()) {
            CallOrder::Nothing
        } else if goes_back.is_empty() {
            CallOrder::OneWay
        } else {
            CallOrder::Contradicted
        };
        let step = if known.targets.is_some() {
            Some(FirstStep::Values)
        } else if known.components.is_some() {
            Some(FirstStep::Components)
        } else {
            (known.to_check_first.is_none() && !goes_back.is_empty()).then_some(FirstStep::Calls(goes_back))
        };
        let stages = [values, components, widgets, pages];
        Goal { calls, stages: stages.into_iter().filter(|stage| !stage.aims.is_empty()).collect(), step }
    }

    /// The stages of the pieces that several folders use: generic, then with a state.
    fn common_stages(&self, known: &Known<'_>) -> (Stage, Stage) {
        let callers = calling_folders(self.map);
        let is_common = |number: usize, folder: &str| {
            callers.get(&number).is_some_and(|callers| callers.iter().filter(|caller| **caller != folder).count() > 1)
        };
        // For each group of scenes, the pieces of each role with their folder and who calls them.
        let mut wanted: BTreeMap<(Option<usize>, StageRole), Vec<usize>> = BTreeMap::new();
        let mut held: BTreeMap<&str, usize> = BTreeMap::new();
        for (number, unit) in self.map.units.iter().enumerate() {
            let folder = parent_folder(&unit.path);
            *held.entry(folder).or_default() += 1;
            let role = match &unit.kind {
                UnitKind::Component(Role::Generic { .. }) => StageRole::Components,
                UnitKind::Component(Role::Shared { .. }) => StageRole::Widgets,
                _ => continue,
            };
            if self.is_editable(&unit.path) && is_common(number, folder) {
                let group = self.group_of(&unit.path).filter(|_| self.is_split());
                wanted.entry((group, role)).or_default().push(number);
            }
        }
        let mut components = Stage { role: StageRole::Components, aims: Vec::new(), pieces: Vec::new() };
        let mut widgets = Stage { role: StageRole::Widgets, aims: Vec::new(), pieces: Vec::new() };
        let is_wanted = matches!(known.drawn.answer, Answer::Absent | Answer::Bypassed);
        components.aims = match known.components {
            Some(step) => self.new_homes(step),
            // The step about the values comes first: this one is not told yet, its places are.
            None if is_wanted => self.new_homes(&self.components(known.drawn)),
            None => Vec::new(),
        };
        for ((group, role), numbers) in wanted {
            let units: Vec<_> = numbers.iter().filter_map(|&number| self.map.units.get(number)).collect();
            let (stage, name) = match role {
                StageRole::Components => (&mut components, default_name::COMPONENTS),
                _ => (&mut widgets, default_name::WIDGETS),
            };
            let around = numbers.iter().filter_map(|number| callers.get(number)).flatten().copied();
            let around = around.chain(units.iter().map(|unit| parent_folder(&unit.path)));
            // The folder that the project already gives to this role, else the one of that name.
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for unit in &units {
                *counts.entry(parent_folder(&unit.path)).or_default() += 1;
            }
            let kept = counts.iter().filter(|(folder, count)| **count * 2 > held.get(*folder).copied().unwrap_or(0));
            let kept = kept.reduce(|best, next| if next.1 > best.1 { next } else { best }).map(|(folder, _)| *folder);
            let named = || {
                let mut files = self
                    .files
                    .by_path
                    .keys()
                    .copied()
                    .filter(|path| self.is_editable(path) && self.is_of_group(path, group));
                files.find_map(|path| {
                    let folder = parent_folder(path);
                    folders::is_folder_named(folder, name).then_some(folder)
                })
            };
            let home = kept.or_else(named).map_or_else(
                || {
                    // Each folder stands for a file in it: `common_folder` takes files.
                    let files: Vec<String> = around.map(|folder| format!("{folder}/")).collect();
                    let above = common_folder(files.iter().map(|file| file.trim_start_matches('/')));
                    Aim { path: format!("{}{}/", above.unwrap_or_default(), self.cased_folder(name)), is_new: true }
                },
                |folder| Aim { path: written(folder), is_new: false },
            );
            let to = home.path.clone();
            let outside = units.into_iter().filter(|unit| !is_inside(&unit.path, &to));
            stage.pieces.extend(outside.map(|unit| Displaced {
                name: unit.name.clone(),
                path: unit.path.clone(),
                line: unit.line,
                to: to.clone(),
            }));
            if !stage.aims.contains(&home) {
                stage.aims.push(home);
            }
        }
        (components, widgets)
    }

    /// Where the second step puts the drawings that have no component yet. What one file alone repeats
    /// stays in that file: it is only told when there is nothing else.
    fn new_homes(&self, step: &ComponentStep) -> Vec<Aim> {
        let (mut common, mut own) = (BTreeSet::new(), BTreeSet::new());
        for piece in step.scenes.iter().flat_map(|scene| &scene.pieces) {
            match &piece.home {
                Some(Home::Folder { path, .. } | Home::Library { path, is_new: false }) => {
                    common.insert((path.as_str(), false));
                }
                Some(Home::Library { path, is_new: true }) => {
                    let folder = path.rfind('/').and_then(|end| path.get(..=end));
                    // A folder that does not exist yet says enough: the files to put in it come later.
                    let folder =
                        folder.filter(|folder| !self.files.by_path.keys().any(|file| file.starts_with(folder)));
                    common.insert((folder.unwrap_or(path), true));
                }
                Some(Home::SameFile(path)) => {
                    own.insert((path.as_str(), false));
                }
                Some(Home::Call(_)) | None => {}
            }
        }
        let told = if common.is_empty() { own } else { common };
        told.into_iter().map(|(path, is_new)| Aim { path: path.to_owned(), is_new }).collect()
    }

    /// The folders of the scenes and of what each place alone uses: they stay.
    fn pages(&self, lower: &[&Stage]) -> Stage {
        let is_lower = |path: &str| {
            let mut aims = lower.iter().flat_map(|stage| &stage.aims).filter(|aim| aim.path.ends_with('/'));
            aims.any(|aim| path.starts_with(&aim.path))
        };
        let own = self.map.units.iter().filter(|unit| {
            let is_own = !matches!(
                unit.kind,
                UnitKind::Component(Role::Generic { .. } | Role::Shared { .. } | Role::NeverCalled(_))
            );
            is_own && self.is_editable(&unit.path) && !is_lower(&unit.path)
        });
        let kept: BTreeSet<&str> = own.map(|unit| parent_folder(&unit.path)).collect();
        let aims = kept.into_iter().map(|folder| Aim { path: written(folder), is_new: false }).collect();
        Stage { role: StageRole::Pages, aims, pieces: Vec::new() }
    }
}

/// Whether the file `path` is somewhere under `folder`, written as [`written`] does.
fn is_inside(path: &str, folder: &str) -> bool {
    folder == "./" || path.starts_with(folder)
}

/// `folder` with its last `/`, the root being `./`.
fn written(folder: &str) -> String {
    if folder.is_empty() { "./".to_owned() } else { format!("{folder}/") }
}
