//! The order of the folders that `--structure` proposes to write in the configuration: that of the
//! target. The calls decide where they go one way; elsewhere the role of a folder in the target does.

use super::foundation::{Stage, StageRole};
use super::project::Placement;
use crate::core::path::parent_folder;
use crate::model::layers::Folder;
use crate::model::structure::{Role, UnitKind};
use std::collections::{BTreeMap, BTreeSet};

/// What the facts do not settle in a proposed order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// Two stages call each other, neither way being that of most calls.
    Shared {
        /// One stage.
        one: String,
        /// The other.
        other: String,
        /// The links from the first to the second.
        links: usize,
        /// The links the other way.
        back: usize,
    },
    /// Stages call each other in a circle.
    Circle(Vec<String>),
    /// One folder of a stage holds scenes and what the other folders share.
    Mixed {
        /// The stage.
        stage: String,
        /// What the target puts there beside the scenes.
        roles: Vec<StageRole>,
    },
    /// A stage calls one that the target puts above it.
    Reversed {
        /// The caller.
        caller: String,
        /// What it calls.
        called: String,
        /// Their places in the target.
        roles: (StageRole, StageRole),
        /// The links.
        links: usize,
    },
}

/// The order proposed for one folder. Its stages are named without the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// The common folder, from the root of the project, `""` being the root.
    pub folder: String,
    /// The stages from the bottom up.
    pub ranks: Vec<Vec<String>>,
    /// Those that are to be made.
    pub planned: Vec<String>,
    /// Whether some stage calls another: else the order is only that of the practice.
    pub is_called: bool,
    /// What the facts do not settle.
    pub questions: Vec<Question>,
}

/// What the target puts in one stage.
#[derive(Debug, Default)]
struct Held {
    /// The shared roles, by folder.
    shared: BTreeMap<String, BTreeSet<StageRole>>,
    /// The folders of its scenes.
    scenes: BTreeSet<String>,
    /// What its own pieces are, whatever the target says.
    found: BTreeSet<StageRole>,
}

impl Held {
    /// The most specific role found in it. A stage that nothing tells is taken for the most specific.
    fn role(&self) -> StageRole {
        let shared = self.shared.values().flatten().chain(&self.found).copied().max();
        if self.scenes.is_empty() { shared.unwrap_or(StageRole::Pages) } else { StageRole::Pages }
    }

    /// Its role in the target: what the target puts in the very folder `stage`, unless scenes are in
    /// it; else what is found in it.
    fn aimed(&self, stage: &str) -> StageRole {
        let direct = self.shared.get(stage).filter(|_| self.scenes.is_empty());
        direct.and_then(|roles| roles.last().copied()).unwrap_or_else(|| self.role())
    }

    /// The shared roles that one folder mixes with scenes.
    fn mixed(&self) -> BTreeSet<StageRole> {
        self.scenes.iter().filter_map(|folder| self.shared.get(folder)).flatten().copied().collect()
    }
}

/// Every folder that holds `folder`, with the subfolder on the way to it.
fn steps(folder: &str) -> impl Iterator<Item = (&str, &str)> {
    let ends = folder.match_indices('/').map(|(end, _)| end).chain((!folder.is_empty()).then_some(folder.len()));
    ends.filter_map(|end| folder.get(..end)).map(|stage| (parent_folder(stage), stage))
}

impl Placement<'_> {
    /// What each stage of each common folder holds.
    fn held(&self, goal: &[Stage], layers: &[Folder]) -> BTreeMap<String, BTreeMap<String, Held>> {
        let mut found: BTreeMap<String, BTreeMap<String, Held>> = BTreeMap::new();
        let mut add = |folder: &str, told: &dyn Fn(&mut Held)| {
            for (common, stage) in steps(folder) {
                told(found.entry(common.to_owned()).or_default().entry(stage.to_owned()).or_default());
            }
        };
        for stage in goal.iter().filter(|stage| stage.role != StageRole::Pages) {
            for aim in &stage.aims {
                let folder = parent_folder(&aim.path).trim_start_matches("./");
                let folder = if folder == "." { "" } else { folder };
                add(folder, &|held| {
                    held.shared.entry(folder.to_owned()).or_default().insert(stage.role);
                });
            }
        }
        for unit in self.map.units.iter().filter(|unit| self.is_editable(&unit.path)) {
            let folder = parent_folder(&unit.path);
            let role = match &unit.kind {
                UnitKind::Scene => {
                    add(folder, &|held| {
                        held.scenes.insert(folder.to_owned());
                    });
                    continue;
                }
                UnitKind::Component(Role::NeverCalled(_)) => continue,
                UnitKind::Component(Role::Generic { .. }) => StageRole::Components,
                UnitKind::Component(Role::Shared { .. }) => StageRole::Widgets,
                UnitKind::Component(Role::Own { .. }) | UnitKind::Part { .. } => StageRole::Pages,
            };
            add(folder, &|held| {
                held.found.insert(role);
            });
        }
        for layer in layers {
            let stages = found.entry(layer.folder.clone()).or_default();
            for stage in layer.ranks.iter().flatten() {
                stages.entry(stage.clone()).or_default();
            }
        }
        found
    }

    /// The orders to write: one for each folder with two stages or more, that has none.
    pub(super) fn proposed(&self, goal: &[Stage], layers: &[Folder], files: &[String]) -> Vec<Proposal> {
        let mut found = Vec::new();
        for (folder, stages) in self.held(goal, layers) {
            let layer = layers.iter().find(|layer| layer.folder == folder);
            if stages.len() < 2 || layer.is_some_and(|layer| layer.written.is_some()) {
                continue;
            }
            let is_there = |stage: &str| {
                files.iter().any(|path| path.strip_prefix(stage).is_some_and(|below| below.starts_with('/')))
            };
            let name = |stage: &str| stage.rsplit('/').next().unwrap_or(stage).to_owned();
            found.push(Proposal {
                ranks: ranks(&stages, layer)
                    .iter()
                    .map(|rank| rank.iter().map(|stage| name(stage)).collect())
                    .collect(),
                planned: stages.keys().filter(|stage| !is_there(stage)).map(|stage| name(stage)).collect(),
                is_called: layer.is_some_and(|layer| !layer.pairs.is_empty()),
                questions: questions(&stages, layer, &name),
                folder,
            });
        }
        found
    }
}

/// The ranks of `stages`, from the bottom up. From the top down, each rank takes the stages of the
/// highest role that no stage left calls; those that call each other both ways stay together.
fn ranks<'held>(stages: &'held BTreeMap<String, Held>, layer: Option<&Folder>) -> Vec<Vec<&'held str>> {
    let pairs = || layer.into_iter().flat_map(|layer| &layer.pairs);
    // The number of the group of each stage: that of its first one.
    let mut group: BTreeMap<&str, usize> =
        stages.keys().enumerate().map(|(number, stage)| (stage.as_str(), number)).collect();
    for pair in pairs().filter(|pair| !pair.is_clear()) {
        if let (Some(&one), Some(&other)) = (group.get(pair.upper.as_str()), group.get(pair.lower.as_str())) {
            for number in group.values_mut().filter(|number| **number == other) {
                *number = one;
            }
        }
    }
    let mut left: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for (stage, number) in &group {
        left.entry(*number).or_default().push(stage);
    }
    let role = |group: &Vec<&str>| group.iter().filter_map(|stage| Some(stages.get(*stage)?.aimed(stage))).max();
    let mut found = Vec::new();
    while !left.is_empty() {
        let called: BTreeSet<usize> = pairs()
            .filter(|pair| pair.is_clear())
            .filter_map(|pair| group.get(pair.upper.as_str()).zip(group.get(pair.lower.as_str())))
            .filter(|(caller, called)| caller != called && left.contains_key(caller))
            .map(|(_, called)| *called)
            .collect();
        let is_circle = left.keys().all(|number| called.contains(number));
        let free = |number: &usize| is_circle || !called.contains(number);
        let highest = left.iter().filter(|(number, _)| free(number)).filter_map(|(_, group)| role(group)).max();
        let taken: Vec<usize> =
            left.iter().filter(|(number, group)| free(number) && role(group) == highest).map(|(one, _)| *one).collect();
        let mut rank: Vec<&str> = taken.iter().filter_map(|number| left.remove(number)).flatten().collect();
        rank.sort_unstable();
        found.push(rank);
    }
    found.reverse();
    // The names of the map outlive those of `group`.
    found
        .into_iter()
        .map(|rank| {
            rank.into_iter().filter_map(|stage| stages.get_key_value(stage)).map(|(name, _)| name.as_str()).collect()
        })
        .collect()
}

fn questions(stages: &BTreeMap<String, Held>, layer: Option<&Folder>, name: &impl Fn(&str) -> String) -> Vec<Question> {
    let mut found = Vec::new();
    for (stage, held) in stages {
        let roles = held.mixed();
        if !roles.is_empty() {
            found.push(Question::Mixed { stage: name(stage), roles: roles.into_iter().collect() });
        }
    }
    let Some(layer) = layer else { return found };
    let role = |stage: &String| stages.get(stage).map(Held::role);
    for pair in &layer.pairs {
        if !pair.is_clear() {
            found.push(Question::Shared {
                one: name(&pair.upper),
                other: name(&pair.lower),
                links: pair.forward,
                back: pair.backward,
            });
        } else if let Some(roles) = role(&pair.upper).zip(role(&pair.lower)).filter(|(upper, lower)| upper < lower) {
            found.push(Question::Reversed {
                caller: name(&pair.upper),
                called: name(&pair.lower),
                roles,
                links: pair.forward,
            });
        }
    }
    found.extend(layer.loops.iter().map(|one| Question::Circle(one.stages.iter().map(|stage| name(stage)).collect())));
    found
}
