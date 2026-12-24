//! How a project is built: its pieces (components, parts, scenes), who calls whom, and the role
//! each component has among them. Nothing is read here: the texts are given.
//!
//! A call is resolved as the engine would, never guessed: what no file declares, what two files
//! declare and what a missing file may hold are doubts.

use crate::model::rule::Source;
use crate::model::rules::links::Links;
use crate::model::rules::scenes::{Body, Join, Scenes, Target, read_scenes};
use std::collections::{BTreeMap, BTreeSet};

/// Why a component has no caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unused {
    /// Its file is used by a scene and nothing calls it.
    Dead,
    /// It is in an installed library (a folder with a `pleamar-lib` manifest), offered to others.
    Public,
    /// No scene of the project reaches its file.
    Unreached,
}

/// The role of a component, deduced from the calls and the state it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Role {
    /// Two callers or more, and no state of a scene read.
    Generic {
        /// The units that call it.
        callers: Vec<usize>,
    },
    /// Two callers or more, and some state of a scene read.
    Shared {
        /// The units that call it.
        callers: Vec<usize>,
        /// The names of the state it reads.
        reads: Vec<String>,
    },
    /// One caller.
    Own {
        /// The unit that calls it.
        caller: usize,
        /// The names of the state it reads.
        reads: Vec<String>,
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

/// A scene and the units of the files it reaches (their numbers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneMap {
    /// The unit of the scene itself.
    pub scene: usize,
    /// The other units it reaches.
    pub reached: Vec<usize>,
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
}

/// The map of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Construction {
    /// Every unit, sorted by file then name.
    pub units: Vec<Unit>,
    /// The scenes, the one that reaches the most first.
    pub scenes: Vec<SceneMap>,
    /// The units that no scene reaches.
    pub unreached: Vec<usize>,
    /// What could not be resolved.
    pub doubts: Vec<Doubt>,
}

/// The files a file reaches.
struct Context {
    /// Every file, by any way of joining.
    files: BTreeSet<usize>,
    /// Those joined by `include` and by `import` without a surname.
    plain: BTreeSet<usize>,
}

/// Which ways of joining are followed.
#[derive(Clone, Copy)]
enum Follow {
    All,
    Plain,
    Imported,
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
    doubts: BTreeSet<Doubt>,
}

/// The library the engine carries.
fn is_of_the_engine(path: &str) -> bool {
    path == "ui" || path.starts_with("pleamar:")
}

impl<'files> Project<'files> {
    fn new(sources: &'files [Source<'files>]) -> Self {
        let scenes = read_scenes(sources);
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
        let links = Links::new(sources);
        Self { sources, links, scenes, units, files, components, roots, doubts: BTreeSet::new() }
    }

    fn unit_of(&self, body: &Body) -> Option<usize> {
        match &body.component {
            Some(name) => self.components.get(&(body.file, name.clone())).copied(),
            None => self.roots.get(&body.file).copied(),
        }
    }

    fn doubt(&mut self, file: usize, line: usize, message: String) {
        let path = self.sources.get(file).map_or("", |source| source.path).to_owned();
        self.doubts.insert(Doubt { path, line, message });
    }

    /// `start` and the files it reaches; a circle is walked once.
    fn closure(&self, start: usize, follow: Follow) -> BTreeSet<usize> {
        let mut reached = BTreeSet::new();
        let mut waiting = vec![start];
        while let Some(file) = waiting.pop() {
            if !reached.insert(file) {
                continue;
            }
            for link in self.scenes.links.iter().filter(|link| link.file == file) {
                let followed = match follow {
                    Follow::All => true,
                    Follow::Plain => matches!(link.join, Join::Include | Join::Import(None)),
                    Follow::Imported => matches!(link.join, Join::Import(_)),
                };
                if followed {
                    waiting.extend(self.links.found(file, &link.path));
                }
            }
            if matches!(follow, Follow::All) {
                for mount in self.scenes.mounts.iter().filter(|mount| mount.from.file == file) {
                    waiting.extend(self.links.found(file, &mount.path));
                }
            }
        }
        reached
    }

    fn context(&self, start: usize) -> Context {
        Context { files: self.closure(start, Follow::All), plain: self.closure(start, Follow::Plain) }
    }

    fn note_missing_files(&mut self) {
        let joined = self.scenes.links.iter().map(|link| (link.file, link.line, link.path.as_str()));
        let mounted = self.scenes.mounts.iter().map(|mount| (mount.from.file, mount.line, mount.path.as_str()));
        let missing: Vec<(usize, usize, String)> = joined
            .chain(mounted)
            .filter(|(file, _, path)| !is_of_the_engine(path) && self.links.found(*file, path).is_empty())
            .map(|(file, line, path)| (file, line, format!("`{path}` is not among the files of the project")))
            .collect();
        for (file, line, message) in missing {
            self.doubt(file, line, message);
        }
    }

    /// The files that declare the component `name` among those of `among`.
    fn declaring(&self, name: &str, among: &BTreeSet<usize>) -> Vec<usize> {
        let declaring = self.scenes.components.get(name);
        declaring.map_or_else(Vec::new, |files| files.keys().copied().filter(|file| among.contains(file)).collect())
    }

    /// The units that `name`, called in `file` inside `context`, may mean.
    fn meant(&self, name: &str, file: usize, context: &Context) -> Vec<usize> {
        let (component, files) = if let Some((surname, component)) = name.split_once('.') {
            let surnamed = self.scenes.links.iter().filter(|link| {
                context.files.contains(&link.file)
                    && matches!(&link.join, Join::Import(Some(given)) if given == surname)
            });
            let libraries = surnamed.flat_map(|link| self.links.found(link.file, &link.path)).collect();
            (component, self.declaring(component, &libraries))
        } else {
            let mut files = self.declaring(name, &BTreeSet::from([file]));
            if files.is_empty() {
                files = self.declaring(name, &self.closure(file, Follow::Plain));
            }
            if files.is_empty() {
                files = self.declaring(name, &context.plain);
            }
            (name, files)
        };
        files.into_iter().filter_map(|file| self.components.get(&(file, component.to_owned())).copied()).collect()
    }

    /// Why `name`, called in a file of `contexts`, is not found.
    fn why_not_found(&self, name: &str, contexts: &[&Context]) -> String {
        let has_missing = contexts.iter().any(|context| {
            self.scenes.links.iter().any(|link| {
                context.files.contains(&link.file)
                    && !is_of_the_engine(&link.path)
                    && self.links.found(link.file, &link.path).is_empty()
            })
        });
        let (surname, component) = name.split_once('.').map_or((None, name), |(surname, rest)| (Some(surname), rest));
        // The names of the library built into the engine are not known here.
        let may_be_of_the_engine = !self.scenes.components.contains_key(component)
            && self.scenes.links.iter().any(|link| {
                is_of_the_engine(&link.path)
                    && contexts.iter().any(|context| context.files.contains(&link.file))
                    && matches!(&link.join, Join::Import(given) if given.as_deref() == surname)
            });
        if may_be_of_the_engine {
            format!("`{name}` is not among the files of the project: it may be of a library built into the engine")
        } else if has_missing {
            format!("`{name}` is not found: a file it may be in is missing")
        } else if self.scenes.components.contains_key(component) {
            format!("`{name}` is not found: the files that declare it are not imported here")
        } else {
            format!("`{name}` is not found: no file declares it")
        }
    }

    /// The units that call each unit, from the calls of components, resolved in every scene that reaches them.
    fn component_calls(&mut self, scenes: &[Context], callers: &mut [BTreeSet<usize>]) {
        let called = self.scenes.calls.iter().filter_map(|call| match &call.target {
            Target::Component(name) => Some((call.from.clone(), name.clone(), call.line)),
            Target::Part(_) => None,
        });
        let unknown = self.scenes.unknown.iter().map(|one| (one.from.clone(), one.name.clone(), one.line));
        let sites: Vec<(Body, String, usize)> = called.chain(unknown).collect();
        let mut alone: BTreeMap<usize, Context> = BTreeMap::new();
        for (from, name, line) in sites {
            let file = from.file;
            let mut contexts: Vec<&Context> = scenes.iter().filter(|context| context.files.contains(&file)).collect();
            if contexts.is_empty() {
                contexts.push(alone.entry(file).or_insert_with(|| self.context(file)));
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
                Some(format!("`{name}` is ambiguous: declared in {}", paths.join(", ")))
            } else if targets.is_empty() {
                Some(self.why_not_found(&name, &contexts))
            } else {
                None
            };
            if let Some(from) = self.unit_of(&from) {
                for target in targets.into_iter().filter(|target| *target != from) {
                    if let Some(found) = callers.get_mut(target) {
                        found.insert(from);
                    }
                }
            }
            if let Some(message) = message {
                self.doubt(file, line, message);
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
            self.doubt(file, line, message);
        }
    }

    /// The names of the state of a scene: declared by its files that are not libraries, with the
    /// `let`s whose value reads one of them.
    fn state_of(&self, context: &Context) -> BTreeSet<&str> {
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

    /// The state of the scenes that the component `name` of `file` reads.
    fn reads_of(&self, name: &str, file: usize, state: &BTreeSet<&str>) -> Vec<String> {
        let Some(declared) = self.scenes.components.get(name).and_then(|files| files.get(&file)) else {
            return Vec::new();
        };
        // What its library and the libraries it imports declare comes before the names of the scene.
        let libraries: BTreeSet<usize> = self
            .closure(file, Follow::Imported)
            .into_iter()
            .filter(|file| self.scenes.libraries.contains(file))
            .collect();
        let facts = self.scenes.state.iter().filter(|(file, _)| libraries.contains(file)).map(|(_, name)| name);
        let lets = self.scenes.lets.iter().filter(|(file, ..)| libraries.contains(file)).map(|(_, name, _)| name);
        let shadowing: BTreeSet<&String> = facts.chain(lets).collect();
        let body = Body { component: Some(name.to_owned()), file };
        let is_own = |one: &str| {
            declared.parameter(one).is_some()
                || declared.lets.contains(one)
                || declared.properties.contains_key(one)
                || declared.own.contains(one)
                || shadowing.iter().any(|name| name.as_str() == one)
        };
        let reads: BTreeSet<&str> = self
            .scenes
            .mentions
            .iter()
            .filter(|(reader, read)| *reader == body && !prefixes(read).any(is_own))
            .filter_map(|(_, read)| prefixes(read).find(|one| state.contains(one)))
            .collect();
        reads.into_iter().map(str::to_owned).collect()
    }

    /// Whether `path` is inside one of the installed libraries.
    fn is_public(path: &str, libraries: &BTreeSet<String>) -> bool {
        libraries
            .iter()
            .any(|folder| folder.is_empty() || path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/')))
    }

    /// The kind of each unit, from its callers and what it reads.
    fn give_roles(&mut self, scenes: &[Context], callers: Vec<BTreeSet<usize>>, libraries: &BTreeSet<String>) {
        let states: Vec<BTreeSet<&str>> = scenes.iter().map(|context| self.state_of(context)).collect();
        let mut kinds = Vec::new();
        for ((unit, file), callers) in self.units.iter().zip(&self.files).zip(callers) {
            let callers: Vec<usize> = callers.into_iter().collect();
            let kind = match &unit.kind {
                UnitKind::Scene => UnitKind::Scene,
                UnitKind::Part { .. } => UnitKind::Part { includers: callers },
                UnitKind::Component(_) => {
                    let reaching = scenes.iter().zip(&states).filter(|(context, _)| context.files.contains(file));
                    let state = reaching.flat_map(|(_, state)| state.iter().copied()).collect();
                    let reads = self.reads_of(&unit.name, *file, &state);
                    let unused = if Self::is_public(&unit.path, libraries) {
                        Unused::Public
                    } else if scenes.iter().any(|context| context.files.contains(file)) {
                        Unused::Dead
                    } else {
                        Unused::Unreached
                    };
                    UnitKind::Component(match callers.as_slice() {
                        [] => Role::NeverCalled(unused),
                        [caller] => Role::Own { caller: *caller, reads },
                        _ if reads.is_empty() => Role::Generic { callers },
                        _ => Role::Shared { callers, reads },
                    })
                }
            };
            kinds.push(kind);
        }
        for (unit, kind) in self.units.iter_mut().zip(kinds) {
            unit.kind = kind;
        }
    }
}

/// The map of the project whose scene files are `sources`; `libraries` are the folders that hold a
/// `pleamar-lib` manifest, from the root of the project.
#[must_use]
pub fn construction(sources: &[Source<'_>], libraries: &BTreeSet<String>) -> Construction {
    let mut project = Project::new(sources);
    let roots: Vec<usize> = (0..project.units.len())
        .filter(|unit| project.units.get(*unit).is_some_and(|unit| unit.kind == UnitKind::Scene))
        .collect();
    let contexts: Vec<Context> =
        roots.iter().filter_map(|unit| project.files.get(*unit)).map(|file| project.context(*file)).collect();
    let mut callers = vec![BTreeSet::new(); project.units.len()];
    project.note_missing_files();
    project.note_unresolved_mounts();
    project.component_calls(&contexts, &mut callers);
    project.other_calls(&mut callers);
    project.give_roles(&contexts, callers, libraries);
    let mut scenes: Vec<SceneMap> = roots
        .iter()
        .zip(&contexts)
        .map(|(&scene, context)| {
            let reached = project.files.iter().enumerate();
            let reached = reached.filter(|(unit, file)| *unit != scene && context.files.contains(file));
            SceneMap { scene, reached: reached.map(|(unit, _)| unit).collect() }
        })
        .collect();
    // Units are sorted by file: a stable sort keeps that order between scenes of one size.
    scenes.sort_by_key(|scene| std::cmp::Reverse(scene.reached.len()));
    let unreached = (0..project.units.len())
        .filter(|unit| {
            project.files.get(*unit).is_some_and(|file| !contexts.iter().any(|context| context.files.contains(file)))
        })
        .collect();
    Construction { units: project.units, scenes, unreached, doubts: project.doubts.into_iter().collect() }
}

/// The dotted `name`, then what remains of it with one part less each time: `a.b.c`, `a.b`, `a`.
fn prefixes(name: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(name), |one| one.rsplit_once('.').map(|(start, _)| start))
}
