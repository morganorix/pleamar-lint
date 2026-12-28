//! How a project is built: its pieces (components, parts, scenes), who calls whom, and the role
//! each component has among them. Nothing is read here: the texts are given.
//!
//! A call is resolved as the engine would, never guessed: what no file declares, what two files
//! declare and what a missing file may hold are doubts.

use crate::core::parallel::map_all;
use crate::model::ReadFile;
use crate::model::facts::generated::says_generated;
use crate::model::facts::links::{Links, engine_library};
use crate::model::facts::scenes::{Body, Join, Scenes, Target, read_scenes};
use crate::model::installed::Installed;
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Why a component has no caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unused {
    /// Its file is used by a scene and nothing calls it.
    Dead,
    /// It is in an installed library (a folder with a `pleamar-lib` manifest), offered to others.
    Public,
    /// It is in a library file that no scene of the project reaches.
    UnreachedLibrary,
    /// No scene of the project reaches its file, which is not a library.
    Unreached,
}

/// The role of a component, deduced from the calls and the state of a scene it uses: reads,
/// writes, emits or listens to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    /// Two callers or more, and no state of a scene used.
    Generic {
        /// The units that call it.
        callers: Vec<usize>,
    },
    /// Two callers or more, and some state of a scene used.
    Shared {
        /// The units that call it.
        callers: Vec<usize>,
        /// The names of the state it uses.
        uses: Vec<String>,
    },
    /// One caller.
    Own {
        /// The unit that calls it.
        caller: usize,
        /// The names of the state it uses.
        uses: Vec<String>,
    },
    /// No caller.
    NeverCalled(Unused),
}

/// What a unit is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitKind {
    /// `component`.
    Component(Role),
    /// `part`, with the units that include it.
    Part {
        /// The units that include it.
        includers: Vec<usize>,
    },
    /// The root of a scene.
    Scene,
}

/// A piece of the project. Its identity is its file and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// Its name, as declared.
    pub name: String,
    /// Its file, from the root of the project.
    pub path: String,
    /// The line that declares it.
    pub line: usize,
    /// What it is.
    pub kind: UnitKind,
}

/// The words that set a file aside: a folder of that name, or `prototype` in the name of a file,
/// whatever the case. Scenes there are judged, and told after the others.
const ASIDE_FOLDERS: [&str; 6] = ["test", "tests", "example", "examples", "prototype", "prototypes"];
/// How the name of such a folder may end too.
const ASIDE_ENDINGS: [&str; 5] = ["-example", "-examples", "-test", "-tests", "-prototype"];
const ASIDE_FILE_WORD: &str = "prototype";

/// Whether `path` is a test, an example or a prototype.
#[must_use]
pub fn is_aside(path: &str) -> bool {
    let (folders, file) = path.rsplit_once('/').map_or(("", path), |(folders, file)| (folders, file));
    let folders = folders.split('/').map(str::to_lowercase);
    folders
        .into_iter()
        .any(|folder| ASIDE_FOLDERS.contains(&folder.as_str()) || ASIDE_ENDINGS.iter().any(|end| folder.ends_with(end)))
        || file.to_lowercase().contains(ASIDE_FILE_WORD)
}

/// A scene and the units of the files it reaches (their numbers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneMap {
    /// The unit of the scene itself.
    pub scene: usize,
    /// The other units it reaches.
    pub reached: Vec<usize>,
    /// The files it reaches, its own included, from the root of the project.
    pub files: Vec<String>,
    /// The paths it joins that are not among the files of the project, as `file:line: path`.
    pub missing: Vec<String>,
    /// The files it reaches that the configuration ignores.
    pub ignored: Vec<String>,
    /// A test, an example or a prototype, in a project that has other scenes.
    pub aside: bool,
    /// The names that hold something that changes in this scene.
    pub state: BTreeSet<String>,
}

/// What kind of thing is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DoubtKind {
    /// A call that is not resolved, or a file that is not there.
    Unresolved,
    /// A name that may be of a library built into the engine, whose names are not known here.
    OfTheEngine,
}

/// A call that is not resolved, or a file that is not there.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Doubt {
    /// The file that writes it.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// What is not known.
    pub message: String,
    /// What kind of thing it is.
    pub kind: DoubtKind,
}

/// How many scenes, components and parts a map has, and the components by role.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    /// Scenes.
    pub scenes: usize,
    /// Components.
    pub components: usize,
    /// Parts.
    pub parts: usize,
    /// Components with two callers or more and no state.
    pub generic: usize,
    /// Components with two callers or more and some state.
    pub shared: usize,
    /// Components with one caller.
    pub own: usize,
    /// Components without a caller.
    pub never_called: usize,
}

impl Construction {
    /// Whether `path` counts in what is deduced of the folders: neither set aside nor written by a program.
    pub(in crate::model) fn is_judged(&self, path: &str) -> bool {
        !is_aside(path) && !self.generated.contains(path)
    }

    /// The file of the unit numbered `unit`.
    pub(in crate::model) fn path_of(&self, unit: usize) -> Option<&str> {
        self.units.get(unit).map(|unit| unit.path.as_str())
    }

    /// The scenes that reach `path`, the main ones first.
    pub(in crate::model) fn scenes_reading<'map>(&'map self, path: &'map str) -> impl Iterator<Item = &'map SceneMap> {
        self.scenes.iter().filter(move |scene| scene.files.iter().any(|file| file == path))
    }

    /// The counts of the map.
    #[must_use]
    pub fn totals(&self) -> Totals {
        let mut totals = Totals { scenes: self.scenes.len(), ..Totals::default() };
        for unit in &self.units {
            match &unit.kind {
                UnitKind::Component(role) => {
                    totals.components += 1;
                    match role {
                        Role::Generic { .. } => totals.generic += 1,
                        Role::Shared { .. } => totals.shared += 1,
                        Role::Own { .. } => totals.own += 1,
                        Role::NeverCalled(_) => totals.never_called += 1,
                    }
                }
                UnitKind::Part { .. } => totals.parts += 1,
                UnitKind::Scene => {}
            }
        }
        totals
    }

    /// How many doubts there are of this kind.
    #[must_use]
    pub fn doubts_of(&self, kind: DoubtKind) -> usize {
        self.doubts.iter().filter(|doubt| doubt.kind == kind).count()
    }

    /// The files of each group of main scenes: scenes that share a file, directly or not, are of
    /// one group. Two groups share no file.
    #[must_use]
    pub fn groups(&self) -> Vec<BTreeSet<&str>> {
        let mut found: Vec<BTreeSet<&str>> = Vec::new();
        for scene in self.scenes.iter().filter(|scene| !scene.aside) {
            let mut joined: BTreeSet<&str> = scene.files.iter().map(String::as_str).collect();
            let (meeting, mut apart): (Vec<_>, Vec<_>) =
                found.into_iter().partition(|group| !group.is_disjoint(&joined));
            joined.extend(meeting.into_iter().flatten());
            apart.push(joined);
            found = apart;
        }
        found.sort();
        found
    }

    /// The names that several units have.
    #[must_use]
    pub fn repeated_names(&self) -> BTreeSet<&str> {
        let mut seen = BTreeSet::new();
        self.units.iter().map(|unit| unit.name.as_str()).filter(|name| !seen.insert(*name)).collect()
    }
}

/// A call of a component, resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallSite {
    /// The file that writes it.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// The unit that writes it, when it is written in one.
    pub from: Option<usize>,
    /// The component as written.
    pub name: String,
    /// The unit it calls, when the files say which one.
    pub unit: Option<usize>,
    /// Whether several files may be meant.
    pub is_ambiguous: bool,
}

/// The map of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Construction {
    /// Whether a main scene, ignored or not, reaches a file that the configuration ignores.
    pub is_skewed: bool,
    /// Every unit, sorted by file then name.
    pub units: Vec<Unit>,
    /// The scenes, the one that reaches the most first.
    pub scenes: Vec<SceneMap>,
    /// The units that no scene reaches.
    pub unreached: Vec<usize>,
    /// What could not be resolved.
    pub doubts: Vec<Doubt>,
    /// The files that a `mount` brings: they see only their own names, imports and parameters.
    pub mounted: BTreeSet<String>,
    /// Every call of a component.
    pub calls: Vec<CallSite>,
    /// The files whose header says that a program writes them.
    pub generated: BTreeSet<String>,
    /// The folders that take another place once installed.
    pub installed: Installed,
}

/// The files a file reaches, by each way of joining.
#[derive(Default)]
struct Reach {
    /// Every file, by any way of joining.
    files: BTreeSet<usize>,
    /// Those joined by `include` and by `import` without a surname.
    plain: BTreeSet<usize>,
    /// Those joined by `import`.
    imported: BTreeSet<usize>,
}

/// What the calculations share.
struct Project<'files> {
    sources: &'files [Source<'files>],
    links: Links<'files>,
    scenes: Scenes,
    units: Vec<Unit>,
    /// The file of each unit.
    files: Vec<usize>,
    components: BTreeMap<(usize, String), usize>,
    /// The part or scene root of each file that has one.
    roots: BTreeMap<usize, usize>,
    /// What each file reaches, worked out once.
    reach: Vec<Reach>,
    doubts: BTreeSet<Doubt>,
    calls: Vec<CallSite>,
}

/// What every file reaches.
fn reach_of_files(links: &Links<'_>, scenes: &Scenes) -> Vec<Reach> {
    let mut joined: BTreeMap<usize, Vec<(&str, Option<&Join>)>> = BTreeMap::new();
    for link in &scenes.links {
        joined.entry(link.file).or_default().push((&link.path, Some(&link.join)));
    }
    for mount in &scenes.mounts {
        joined.entry(mount.from.file).or_default().push((&mount.path, None));
    }
    let follow = |start: usize, followed: fn(Option<&Join>) -> bool| {
        links.closure(start, |file| {
            let paths = joined.get(&file).into_iter().flatten();
            paths.filter(move |(_, join)| followed(*join)).map(|(path, _)| *path)
        })
    };
    let every: Vec<usize> = (0..links.files.len()).collect();
    map_all(&every, |&file| Reach {
        files: follow(file, |_| true),
        plain: follow(file, |join| matches!(join, Some(Join::Include | Join::Import(None)))),
        imported: follow(file, |join| matches!(join, Some(Join::Import(_)))),
    })
}

impl<'files> Project<'files> {
    /// Reads the files and numbers their units, sorted by file then name.
    fn new(sources: &'files [Source<'files>], reads: &[Arc<ReadFile<'_>>], installed: &Installed) -> Self {
        let scenes = read_scenes(reads);
        let path = |file: usize| sources.get(file).map_or("", |source| source.path).to_owned();
        let mut found: Vec<(usize, String, usize, UnitKind)> = Vec::new();
        for (name, declaring) in &scenes.components {
            for (file, declared) in declaring {
                let kind = UnitKind::Component(Role::NeverCalled(Unused::Dead));
                found.push((*file, name.clone(), declared.line, kind));
            }
        }
        for root in &scenes.roots {
            let kind = if root.is_part { UnitKind::Part { includers: Vec::new() } } else { UnitKind::Scene };
            found.push((root.file, root.name.clone(), root.line, kind));
        }
        found.sort_by(|first, second| (path(first.0), &first.1).cmp(&(path(second.0), &second.1)));
        let (mut units, mut files) = (Vec::new(), Vec::new());
        let (mut components, mut roots) = (BTreeMap::new(), BTreeMap::new());
        for (file, name, line, kind) in found {
            if matches!(kind, UnitKind::Component(_)) {
                components.insert((file, name.clone()), units.len());
            } else {
                roots.entry(file).or_insert(units.len());
            }
            files.push(file);
            units.push(Unit { name, path: path(file), line, kind });
        }
        let links = Links::new(sources, installed);
        let reach = reach_of_files(&links, &scenes);
        Self {
            sources,
            links,
            scenes,
            units,
            files,
            components,
            roots,
            reach,
            doubts: BTreeSet::new(),
            calls: Vec::new(),
        }
    }

    /// The unit that writes what `body` writes.
    fn unit_of(&self, body: &Body) -> Option<usize> {
        match &body.component {
            Some(name) => self.components.get(&(body.file, name.clone())).copied(),
            None => self.roots.get(&body.file).copied(),
        }
    }

    /// Notes what is not known at `line` of `file`.
    fn doubt(&mut self, file: usize, line: usize, kind: DoubtKind, message: String) {
        let path = self.sources.get(file).map_or("", |source| source.path).to_owned();
        self.doubts.insert(Doubt { path, line, message, kind });
    }

    /// The files joined or mounted that are not among those of the project.
    fn note_missing_files(&mut self) {
        let joined = self.scenes.links.iter().map(|link| (link.file, link.line, link.path.as_str()));
        let mounted = self.scenes.mounts.iter().map(|mount| (mount.from.file, mount.line, mount.path.as_str()));
        let missing: Vec<(usize, usize, String)> = joined
            .chain(mounted)
            .filter(|(file, _, path)| engine_library(path).is_none() && self.links.found(*file, path).is_empty())
            .map(|(file, line, path)| (file, line, format!("`{path}` is not among the files of the project")))
            .collect();
        for (file, line, message) in missing {
            self.doubt(file, line, DoubtKind::Unresolved, message);
        }
    }

    /// The units that `name`, called in `file` inside `context`, may mean.
    fn meant(&self, name: &str, file: usize, context: &Reach) -> Vec<usize> {
        let surnamed = |surname: &str| {
            let links = self.scenes.links.iter().filter(|link| {
                context.files.contains(&link.file)
                    && matches!(&link.join, Join::Import(Some(given)) if given == surname)
            });
            links.flat_map(|link| self.links.found(link.file, &link.path)).collect()
        };
        // Unlike `captured-name`, the map does not guess: a bare name is one of the file, of what it
        // joins plainly, or of what the scene does, never of a file imported under a surname.
        let plain = self.reach.get(file).map(|reach| &reach.plain);
        let others: Vec<&BTreeSet<usize>> = plain.into_iter().chain([&context.plain]).collect();
        let (component, files) = self.scenes.declaring_of(name, file, surnamed, &others);
        files.into_iter().filter_map(|file| self.components.get(&(file, component.to_owned())).copied()).collect()
    }

    /// Why `name`, called in a file of `contexts`, is not found.
    fn why_not_found(&self, name: &str, contexts: &[&Reach]) -> (DoubtKind, String) {
        let has_missing = contexts.iter().any(|context| {
            self.scenes.links.iter().any(|link| {
                context.files.contains(&link.file)
                    && engine_library(&link.path).is_none()
                    && self.links.found(link.file, &link.path).is_empty()
            })
        });
        let (surname, component) = name.split_once('.').map_or((None, name), |(surname, rest)| (Some(surname), rest));
        // The names of the library built into the engine are not known here.
        let may_be_of_the_engine = !self.scenes.components.contains_key(component)
            && self.scenes.links.iter().any(|link| {
                engine_library(&link.path).is_some()
                    && contexts.iter().any(|context| context.files.contains(&link.file))
                    && matches!(&link.join, Join::Import(given) if given.as_deref() == surname)
            });
        if may_be_of_the_engine {
            let message =
                format!("`{name}` is not among the files of the project: it may be of a library built into the engine");
            return (DoubtKind::OfTheEngine, message);
        }
        let message = if has_missing {
            format!("`{name}` is not found: a file it may be in is missing")
        } else if self.scenes.components.contains_key(component) {
            format!("`{name}` is not found: the files that declare it are not imported here")
        } else {
            format!("`{name}` is not found: no file declares it")
        };
        (DoubtKind::Unresolved, message)
    }

    /// The units that call each unit, from the calls of components, resolved in every scene that reaches them.
    fn component_calls(&mut self, scenes: &[usize], callers: &mut [BTreeSet<usize>]) {
        let called = self.scenes.calls.iter().filter_map(|call| match &call.target {
            Target::Component(name) => Some((call.from.clone(), name.clone(), call.line)),
            Target::Part(_) => None,
        });
        let unknown = self.scenes.unknown.iter().map(|one| (one.from.clone(), one.name.clone(), one.line));
        let sites: Vec<(Body, String, usize)> = called.chain(unknown).collect();
        for (from, name, line) in sites {
            let file = from.file;
            let mut contexts: Vec<&Reach> = scenes
                .iter()
                .filter_map(|scene| self.reach.get(*scene))
                .filter(|context| context.files.contains(&file))
                .collect();
            if contexts.is_empty() {
                contexts.extend(self.reach.get(file));
            }
            let (mut targets, mut ambiguous) = (BTreeSet::new(), BTreeSet::new());
            for context in &contexts {
                match self.meant(&name, file, context).as_slice() {
                    [] => {}
                    [one] => {
                        targets.insert(*one);
                    }
                    several => ambiguous.extend(several.iter().copied()),
                }
            }
            let message = if !ambiguous.is_empty() {
                let paths: Vec<&str> =
                    ambiguous.iter().filter_map(|unit| self.units.get(*unit)).map(|unit| unit.path.as_str()).collect();
                Some((DoubtKind::Unresolved, format!("`{name}` is ambiguous: declared in {}", paths.join(", "))))
            } else if targets.is_empty() {
                Some(self.why_not_found(&name, &contexts))
            } else {
                None
            };
            let single = targets.len() == 1 && ambiguous.is_empty();
            let writer = self.unit_of(&from);
            self.calls.push(CallSite {
                path: self.path_of(file).to_owned(),
                line,
                from: writer,
                name: name.clone(),
                unit: targets.first().copied().filter(|_| single),
                is_ambiguous: !single && (!targets.is_empty() || !ambiguous.is_empty()),
            });
            if let Some(from) = writer {
                for target in targets.into_iter().filter(|target| *target != from) {
                    if let Some(found) = callers.get_mut(target) {
                        found.insert(from);
                    }
                }
            }
            if let Some((kind, message)) = message {
                self.doubt(file, line, kind, message);
            }
        }
    }

    /// Adds the units that include a part or mount a component.
    fn other_calls(&self, callers: &mut [BTreeSet<usize>]) {
        let mut add = |from: &Body, target: Option<&usize>| {
            if let (Some(from), Some(target)) = (self.unit_of(from), target)
                && let Some(found) = callers.get_mut(*target)
            {
                found.insert(from);
            }
        };
        for call in &self.scenes.calls {
            if let Target::Part(path) = &call.target {
                for file in self.links.found(call.from.file, path) {
                    add(&call.from, self.roots.get(&file));
                }
            }
        }
        for mount in &self.scenes.mounts {
            if let [file] = self.links.found(mount.from.file, &mount.path).as_slice() {
                add(&mount.from, self.components.get(&(*file, mount.component.clone())));
            }
        }
    }

    /// Mounts whose file is there and does not declare the component, or that two files may be.
    fn note_unresolved_mounts(&mut self) {
        let mut found = Vec::new();
        for mount in &self.scenes.mounts {
            let files = self.links.found(mount.from.file, &mount.path);
            let message = match files.as_slice() {
                [] => continue,
                [file] if self.components.contains_key(&(*file, mount.component.clone())) => continue,
                [_] => format!("`{}` is not declared in `{}`", mount.component, mount.path),
                _ => format!("`{}` is ambiguous: several files are `{}`", mount.component, mount.path),
            };
            found.push((mount.from.file, mount.line, message));
        }
        for (file, line, message) in found {
            self.doubt(file, line, DoubtKind::Unresolved, message);
        }
    }

    /// The names of the state of a scene: declared by its files that are not libraries, with the
    /// `let`s whose value reads one of them.
    fn state_of(&self, context: &Reach) -> BTreeSet<&str> {
        let is_scene_file = |file: &usize| context.files.contains(file) && !self.scenes.libraries.contains(file);
        let declared = self.scenes.state.iter().filter(|(file, _)| is_scene_file(file));
        let mut state: BTreeSet<&str> = declared.map(|(_, name)| name.as_str()).collect();
        loop {
            let before = state.len();
            for (file, name, reads) in &self.scenes.lets {
                if is_scene_file(file) && reads.iter().any(|read| prefixes(read).any(|one| state.contains(one))) {
                    state.insert(name);
                }
            }
            if state.len() == before {
                return state;
            }
        }
    }

    /// The state of the other libraries that `context` joins, under the name of each library
    /// (`Clock.seconds`): for a component of `file`, that of its own library and of those it
    /// imports, directly or not, does not count.
    fn library_state(&self, context: &Reach, file: usize) -> impl Iterator<Item = String> {
        let own = self.reach.get(file).map(|reach| &reach.imported);
        let others = self.scenes.state.iter().filter(move |(of, _)| {
            *of != file && !own.is_some_and(|own| own.contains(of)) && context.files.contains(of)
        });
        others.filter_map(|(of, name)| self.scenes.library_names.get(of).map(|library| format!("{library}.{name}")))
    }

    /// The names it `mentions` that the component `name` of `file` takes from the state of a scene (`is_state`).
    fn uses_of(&self, name: &str, file: usize, mentions: &[&str], is_state: impl Fn(&str) -> bool) -> Vec<String> {
        let Some(declared) = self.scenes.components.get(name).and_then(|files| files.get(&file)) else {
            return Vec::new();
        };
        // What its library and the libraries it imports declare comes before the names of the scene.
        let imported = self.reach.get(file).into_iter().flat_map(|reach| &reach.imported);
        let libraries: BTreeSet<usize> =
            imported.copied().filter(|file| self.scenes.libraries.contains(file)).collect();
        let facts = self.scenes.state.iter().filter(|(file, _)| libraries.contains(file)).map(|(_, name)| name);
        let lets = self.scenes.lets.iter().filter(|(file, ..)| libraries.contains(file)).map(|(_, name, _)| name);
        let shadowing: BTreeSet<&str> = facts.chain(lets).map(String::as_str).collect();
        let is_own = |one: &str| {
            declared.parameter(one).is_some()
                || declared.lets.contains(one)
                || declared.properties.contains_key(one)
                || declared.own.contains(one)
                || shadowing.contains(one)
        };
        let uses: BTreeSet<&str> = mentions
            .iter()
            .filter(|used| !prefixes(used).any(is_own))
            .filter_map(|used| prefixes(used).find(|one| is_state(one)))
            .collect();
        uses.into_iter().map(str::to_owned).collect()
    }

    /// Whether `path` is inside one of the installed libraries.
    fn is_public(path: &str, libraries: &BTreeSet<String>) -> bool {
        libraries
            .iter()
            .any(|folder| folder.is_empty() || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/')))
    }

    /// The kind of each unit, from its callers and what it uses.
    fn give_roles(&mut self, scenes: &[usize], callers: Vec<BTreeSet<usize>>, libraries: &BTreeSet<String>) {
        let scenes: Vec<&Reach> = scenes.iter().filter_map(|scene| self.reach.get(*scene)).collect();
        let states: Vec<BTreeSet<&str>> = scenes.iter().map(|context| self.state_of(context)).collect();
        let mut mentions: BTreeMap<&Body, Vec<&str>> = BTreeMap::new();
        for (body, name) in &self.scenes.mentions {
            mentions.entry(body).or_default().push(name);
        }
        let placed: Vec<(&Unit, usize, Vec<usize>)> = self
            .units
            .iter()
            .zip(&self.files)
            .zip(callers)
            .map(|((unit, &file), callers)| (unit, file, callers.into_iter().collect()))
            .collect();
        let kinds = map_all(&placed, |(unit, file, callers)| match &unit.kind {
            UnitKind::Scene => UnitKind::Scene,
            UnitKind::Part { .. } => UnitKind::Part { includers: callers.clone() },
            UnitKind::Component(_) => {
                let (reaching, states): (Vec<&Reach>, Vec<&BTreeSet<&str>>) =
                    scenes.iter().zip(&states).filter(|(context, _)| context.files.contains(file)).unzip();
                let joined: BTreeSet<String> =
                    reaching.iter().flat_map(|context| self.library_state(context, *file)).collect();
                let is_state = |one: &str| joined.contains(one) || states.iter().any(|state| state.contains(one));
                let body = Body { component: Some(unit.name.clone()), file: *file };
                let mentioned = mentions.get(&body).map_or(&[][..], Vec::as_slice);
                let uses = self.uses_of(&unit.name, *file, mentioned, is_state);
                let unused = if Self::is_public(&unit.path, libraries) {
                    Unused::Public
                } else if !reaching.is_empty() {
                    Unused::Dead
                } else if self.scenes.libraries.contains(file) {
                    Unused::UnreachedLibrary
                } else {
                    Unused::Unreached
                };
                UnitKind::Component(match callers.as_slice() {
                    [] => Role::NeverCalled(unused),
                    [caller] => Role::Own { caller: *caller, uses },
                    _ if uses.is_empty() => Role::Generic { callers: callers.clone() },
                    _ => Role::Shared { callers: callers.clone(), uses },
                })
            }
        });
        for (unit, kind) in self.units.iter_mut().zip(kinds) {
            unit.kind = kind;
        }
    }

    /// The files that some `mount` brings.
    fn mounted_files(&self) -> BTreeSet<String> {
        let mounts = self.scenes.mounts.iter();
        let found = mounts.flat_map(|mount| self.links.found(mount.from.file, &mount.path));
        found.map(|file| self.path_of(file).to_owned()).collect()
    }

    /// The paths a scene joins that are not among the files of the project.
    fn missing_from(&self, context: &Reach) -> Vec<String> {
        let joined = self.scenes.links.iter().map(|link| (link.file, link.line, link.path.as_str()));
        let mounted = self.scenes.mounts.iter().map(|mount| (mount.from.file, mount.line, mount.path.as_str()));
        let missing: BTreeSet<String> = joined
            .chain(mounted)
            .filter(|(file, _, path)| {
                context.files.contains(file)
                    && engine_library(path).is_none()
                    && self.links.found(*file, path).is_empty()
            })
            .map(|(file, line, path)| format!("{}:{line}: {path}", self.path_of(file)))
            .collect();
        missing.into_iter().collect()
    }

    /// The path of a file.
    fn path_of(&self, file: usize) -> &str {
        self.sources.get(file).map_or("", |source| source.path)
    }

    /// The map of each scene: the main ones first, the one that reaches the most first.
    fn scene_maps(&self, roots: &[usize], contexts: &[&Reach]) -> Vec<SceneMap> {
        let aside = |unit: usize| self.units.get(unit).is_some_and(|unit| is_aside(&unit.path));
        let has_main = roots.iter().any(|&root| !aside(root));
        let numbered: Vec<(usize, &Reach)> = roots.iter().copied().zip(contexts.iter().copied()).collect();
        let mut scenes = map_all(&numbered, |&(scene, context)| {
            let reached = self.files.iter().enumerate();
            let reached = reached.filter(|(unit, file)| *unit != scene && context.files.contains(file));
            SceneMap {
                scene,
                reached: reached.map(|(unit, _)| unit).collect(),
                files: context.files.iter().map(|&file| self.path_of(file).to_owned()).collect(),
                missing: self.missing_from(context),
                ignored: Vec::new(),
                aside: has_main && aside(scene),
                state: self
                    .state_of(context)
                    .into_iter()
                    .map(str::to_owned)
                    .chain(self.library_state(context, self.sources.len()))
                    .collect(),
            }
        });
        // Units are sorted by file: a stable sort keeps that order between scenes of one size.
        scenes.sort_by_key(|scene| (scene.aside, std::cmp::Reverse(scene.reached.len())));
        scenes
    }
}

/// The map of the project whose scene files are `reads`; `libraries` are the folders that hold a
/// `pleamar-lib` manifest, from the root of the project; some folders take another place once `installed`.
#[must_use]
pub fn construction(reads: &[Arc<ReadFile<'_>>], libraries: &BTreeSet<String>, installed: &Installed) -> Construction {
    let sources: Vec<Source<'_>> = reads.iter().map(|read| read.source()).collect();
    let mut project = Project::new(&sources, reads, installed);
    let roots: Vec<usize> = (0..project.units.len())
        .filter(|unit| project.units.get(*unit).is_some_and(|unit| unit.kind == UnitKind::Scene))
        .collect();
    let starts: Vec<usize> = roots.iter().filter_map(|unit| project.files.get(*unit)).copied().collect();
    let mut callers = vec![BTreeSet::new(); project.units.len()];
    project.note_missing_files();
    project.note_unresolved_mounts();
    project.component_calls(&starts, &mut callers);
    project.other_calls(&mut callers);
    project.give_roles(&starts, callers, libraries);
    let contexts: Vec<&Reach> = starts.iter().filter_map(|file| project.reach.get(*file)).collect();
    let scenes = project.scene_maps(&roots, &contexts);
    let unreached = (0..project.units.len())
        .filter(|unit| {
            project.files.get(*unit).is_some_and(|file| !contexts.iter().any(|context| context.files.contains(file)))
        })
        .collect();
    let mounted = project.mounted_files();
    let doubts = project.doubts.into_iter().collect();
    let calls = project.calls;
    let generated = sources.iter().filter(|source| says_generated(source.text));
    let generated = generated.map(|source| source.path.to_owned()).collect();
    Construction {
        is_skewed: false,
        units: project.units,
        scenes,
        unreached,
        doubts,
        mounted,
        calls,
        generated,
        installed: installed.clone(),
    }
}

/// The dotted `name`, then what remains of it with one part less each time: `a.b.c`, `a.b`, `a`.
fn prefixes(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |one| one.rsplit_once('.').map(|(start, _)| start))
}
