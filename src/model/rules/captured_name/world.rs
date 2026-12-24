//! What one scene is made of: its files, joined by `import` and `include`, and what its calls give.

use crate::model::rules::links::Links;
use crate::model::rules::scenes::{
    Binder, Body, Call, Declared, Global, Holds, Kinds, Parameter, Place, Read, Scenes, Target,
};
use std::collections::{BTreeMap, BTreeSet};

/// How many names are followed from one to the next before what they hold is taken as not known.
const LONGEST_CHAIN: usize = 16;

/// The names a body can get from those that call it, under their name.
type Inherited = BTreeMap<Body, BTreeMap<String, BTreeSet<Binder>>>;

/// The files of one scene, read together as the engine does.
pub(super) struct World<'scenes> {
    scenes: &'scenes Scenes,
    files: BTreeSet<usize>,
    /// The libraries imported under a surname.
    surnames: BTreeMap<&'scenes str, BTreeSet<usize>>,
    /// The files imported without a surname, or included.
    plain: BTreeSet<usize>,
    /// Where each call leads.
    calls: Vec<(&'scenes Call, Vec<Body>)>,
    /// What the calls give to the parameters without a type.
    given: BTreeMap<(Body, &'scenes str), Kinds>,
    /// What each library file declares and imports: the files it reaches, itself included.
    reached: BTreeMap<usize, BTreeSet<usize>>,
}

impl Links<'_> {
    /// The files that no other one imports nor includes: the scenes, and the libraries on their own.
    /// A circle, which the engine refuses, gives its first file.
    pub(super) fn worlds<'scenes>(&self, scenes: &'scenes Scenes) -> Vec<World<'scenes>> {
        let imported = scenes
            .imports
            .iter()
            .flat_map(|(from, imports)| imports.iter().map(|import| (*from, import.path.as_str())));
        let included = scenes.calls.iter().filter_map(|call| match &call.target {
            Target::Part(path) => Some((call.from.file, path.as_str())),
            Target::Component(_) => None,
        });
        let used: BTreeSet<usize> = imported
            .chain(included)
            .flat_map(|(from, path)| self.found(from, path).into_iter().filter(move |file| *file != from))
            .collect();
        let all = 0..self.files.len();
        let mut worlds: Vec<World<'scenes>> =
            all.clone().filter(|file| !used.contains(file)).map(|file| self.world(scenes, file)).collect();
        for file in all {
            if !worlds.iter().any(|world| world.files.contains(&file)) {
                worlds.push(self.world(scenes, file));
            }
        }
        worlds
    }

    /// The file `library` and those it imports, directly or not.
    fn reached(&self, scenes: &Scenes, library: usize) -> BTreeSet<usize> {
        let mut reached = BTreeSet::new();
        let mut waiting = vec![library];
        while let Some(file) = waiting.pop() {
            if reached.insert(file) {
                let imports = scenes.imports.get(&file).into_iter().flatten();
                waiting.extend(imports.flat_map(|import| self.found(file, &import.path)));
            }
        }
        reached
    }

    /// The scene that starts with the file `root`.
    fn world<'scenes>(&self, scenes: &'scenes Scenes, root: usize) -> World<'scenes> {
        let mut world = World {
            scenes,
            files: BTreeSet::new(),
            surnames: BTreeMap::new(),
            plain: BTreeSet::from([root]),
            calls: Vec::new(),
            given: BTreeMap::new(),
            reached: BTreeMap::new(),
        };
        let mut is_whole = true;
        let mut waiting = vec![root];
        loop {
            while let Some(file) = waiting.pop() {
                if !world.files.insert(file) {
                    continue;
                }
                for import in scenes.imports.get(&file).into_iter().flatten() {
                    let found = self.found(file, &import.path);
                    is_whole &= !found.is_empty();
                    match &import.surname {
                        Some(surname) => world.surnames.entry(surname).or_default().extend(&found),
                        None => world.plain.extend(&found),
                    }
                    waiting.extend(found);
                }
                for call in scenes.calls.iter().filter(|call| call.from.file == file) {
                    if let Target::Part(path) = &call.target {
                        let found = self.found(file, path);
                        is_whole &= !found.is_empty();
                        world.plain.extend(&found);
                        waiting.extend(found);
                    }
                }
            }
            if is_whole {
                // A component that nothing imports: the files that declare it are read too.
                waiting.extend(world.missing());
                world.plain.extend(&waiting);
            }
            if waiting.is_empty() {
                break;
            }
        }
        world.calls = scenes
            .calls
            .iter()
            .filter(|call| world.files.contains(&call.from.file))
            .map(|call| match &call.target {
                Target::Component(name) => (call, world.called(name, call.from.file)),
                Target::Part(path) => {
                    let parts = self.found(call.from.file, path).into_iter();
                    (call, parts.map(|file| Body { component: None, file }).collect())
                }
            })
            .collect();
        for file in world.files.iter().copied().filter(|file| scenes.libraries.contains(file)) {
            world.reached.insert(file, self.reached(scenes, file));
        }
        world.give();
        world
    }
}

impl<'scenes> World<'scenes> {
    /// The files that declare the components called here and declared nowhere in the scene.
    fn missing(&self) -> Vec<usize> {
        let mut found = Vec::new();
        for call in self.scenes.calls.iter().filter(|call| self.files.contains(&call.from.file)) {
            if let Target::Component(name) = &call.target
                && let Some(declaring) = self.scenes.components.get(name)
                && !declaring.keys().any(|file| self.files.contains(file))
            {
                found.extend(declaring.keys());
            }
        }
        found
    }

    /// The components that `name`, called in `file`, means: the one of the file itself, or else those
    /// of the scene, the ones imported under a surname last.
    fn called(&self, name: &str, file: usize) -> Vec<Body> {
        let body = |name: &str, file: usize| Body { component: Some(name.to_owned()), file };
        if let Some((surname, name)) = name.split_once('.') {
            let libraries = self.surnames.get(surname).into_iter().flatten().copied();
            let declaring = self.scenes.components.get(name);
            let is_declared = |file: &usize| declaring.is_some_and(|files| files.contains_key(file));
            return libraries.filter(is_declared).map(|file| body(name, file)).collect();
        }
        let Some(declaring) = self.scenes.components.get(name) else { return Vec::new() };
        if declaring.contains_key(&file) {
            return vec![body(name, file)];
        }
        let here: Vec<usize> = declaring.keys().copied().filter(|file| self.files.contains(file)).collect();
        let plain: Vec<usize> = here.iter().copied().filter(|file| self.plain.contains(file)).collect();
        let meant = if plain.is_empty() { here } else { plain };
        meant.into_iter().map(|file| body(name, file)).collect()
    }

    fn parameters(&self, body: &Body) -> &'scenes [Parameter] {
        let declared = body.component.as_ref().and_then(|name| self.scenes.components.get(name)?.get(&body.file));
        declared.map_or(&[], |declared| &declared.parameters)
    }

    /// Works out what the calls give to each parameter without a type.
    fn give(&mut self) {
        loop {
            let mut changed = false;
            for (call, targets) in &self.calls {
                for target in targets {
                    for (position, parameter) in self.parameters(target).iter().enumerate() {
                        if !matches!(parameter.holds, Holds::Parameter(..)) {
                            continue;
                        }
                        let named = call.arguments.iter().find(|given| given.name.as_ref() == Some(&parameter.name));
                        let placed = call.arguments.get(position).filter(|given| given.name.is_none());
                        let holds = named.or(placed).map(|given| &given.holds).or(parameter.default.as_ref());
                        let file = if named.or(placed).is_some() { call.from.file } else { target.file };
                        let kinds = holds.map_or(Kinds::ANY, |holds| self.kinds(holds, file, LONGEST_CHAIN));
                        let known = self.given.entry((target.clone(), &parameter.name)).or_default();
                        let more = known.or(kinds);
                        changed |= more != *known;
                        *known = more;
                    }
                }
            }
            if !changed {
                return;
            }
        }
    }

    /// The kinds of values `holds`, written in `file`, can have.
    fn kinds(&self, holds: &Holds, file: usize, left: usize) -> Kinds {
        match holds {
            Holds::Known(kinds) => *kinds,
            Holds::Parameter(body, name) => {
                let is_called = self.calls.iter().any(|(_, targets)| targets.contains(body));
                let given = self.given.get(&(body.clone(), name.as_str())).copied();
                given.unwrap_or(if is_called { Kinds::default() } else { Kinds::ANY })
            }
            Holds::Global(_) if left == 0 => Kinds::ANY,
            Holds::Global(name) => self.global(name, file, left - 1).unwrap_or(Kinds::ANY),
        }
    }

    /// The kinds of the name written outside every component that `file` calls `name`.
    fn global(&self, name: &str, file: usize, left: usize) -> Option<Kinds> {
        let globals = self.scenes.globals.get(name)?.iter();
        globals
            .filter(|global| global.file == file || (!global.is_private && self.files.contains(&global.file)))
            .map(|global| self.kinds(&global.holds, global.file, left))
            .reduce(Kinds::or)
    }

    /// The names that the library of `body` gives it: what it declares and imports.
    fn of_library(&self, body: &Body) -> impl Iterator<Item = (&'scenes String, &'scenes Global)> {
        let reached = body.component.as_ref().and_then(|_| self.reached.get(&body.file));
        let file = body.file;
        self.scenes.globals.iter().flat_map(move |(name, globals)| {
            globals
                .iter()
                .filter(move |global| reached.is_some_and(|reached| reached.contains(&global.file)))
                .filter(move |global| global.file == file || !global.is_private)
                .map(move |global| (name, global))
        })
    }

    /// Whether a name of the caller itself answers before `global`, called `name` in its library:
    /// a number hides a fact, a colour does not.
    fn is_hidden_at(&self, call: &Call, name: &str, global: &Global) -> bool {
        let holds = self.kinds(&global.holds, global.file, LONGEST_CHAIN);
        call.visible.iter().filter(|binder| binder.name == name).any(|binder| {
            let nearer = self.given_by(binder);
            (nearer.value && holds.value) || (nearer.text && holds.text)
        })
    }

    /// The names each body can get from those that call it, directly or not. Unless `caller_first`,
    /// a caller that has a name, itself or in its library, hides what those above have.
    fn inherited(&self, caller_first: bool) -> Inherited {
        let mut found = Inherited::new();
        loop {
            let mut changed = false;
            for (call, targets) in &self.calls {
                let mut given = call.visible.clone();
                let mut near = BTreeSet::new();
                if !caller_first {
                    near.extend(call.visible.iter().map(|binder| binder.name.as_str()));
                    for (name, global) in self.of_library(&call.from) {
                        near.insert(name);
                        // A `let` of the library is one of the whole scene: it is not the caller's.
                        if global.is_private && !self.is_hidden_at(call, name, global) {
                            given.push(Binder {
                                name: name.clone(),
                                is_property: false,
                                body: Body { component: call.from.component.clone(), file: global.file },
                                line: global.line,
                                holds: global.holds.clone(),
                            });
                        }
                    }
                }
                let above = found.get(&call.from).into_iter().flat_map(|names| names.values().flatten());
                let above: Vec<Binder> = above.filter(|binder| !near.contains(binder.name.as_str())).cloned().collect();
                given.extend(above);
                for target in targets {
                    let names = found.entry(target.clone()).or_default();
                    for binder in &given {
                        changed |= names.entry(binder.name.clone()).or_default().insert(binder.clone());
                    }
                }
            }
            if !changed {
                return found;
            }
        }
    }

    /// Each name read here that gets the value of a caller, with what the caller declares.
    /// `caller_first` is the order of the engines before 0.9.0-exp.13.
    pub(super) fn captures(&self, caller_first: bool) -> Vec<(&'scenes Read, Binder)> {
        let inherited = self.inherited(caller_first);
        let captured = |read: &'scenes Read| {
            let names = inherited.get(&read.body)?.get(read.name.as_str())?;
            let declared = self.scenes.components.get(read.body.component.as_ref()?)?.get(&read.body.file)?;
            let binder = if caller_first {
                self.captor_of_the_old_order(read, declared, names)
            } else {
                self.captor(read, declared, names)
            };
            Some((read, binder?.clone()))
        };
        self.scenes.reads.iter().filter(|read| self.files.contains(&read.body.file)).filter_map(captured).collect()
    }

    /// The kinds of what `binder` holds.
    fn given_by(&self, binder: &Binder) -> Kinds {
        self.kinds(&binder.holds, binder.body.file, LONGEST_CHAIN)
    }

    /// The caller's name that `read` gets instead of the one of the scene: the component, then its
    /// library, then the caller unless the library is `strict`, then the scene.
    fn captor<'names>(
        &self,
        read: &Read,
        declared: &Declared,
        names: &'names BTreeSet<Binder>,
    ) -> Option<&'names Binder> {
        let own = read.own;
        let is_parameter = declared.parameter(&read.name).is_some();
        let is_hidden = own.local
            || own.property
            || own.nearer
            || (is_parameter && !read.place.in_default)
            || (read.place.in_size
                && (declared.lets.contains(&read.name) || declared.properties.contains_key(&read.name)));
        if declared.is_strict || is_hidden || self.of_library(&read.body).any(|(name, _)| *name == read.name) {
            return None;
        }
        let meant = self.global(&read.name, read.body.file, LONGEST_CHAIN)?;
        names.iter().find(|binder| takes(self.given_by(binder), meant, read.place))
    }

    /// The same for the engines before 0.9.0-exp.13, which read the caller first.
    fn captor_of_the_old_order<'names>(
        &self,
        read: &Read,
        declared: &Declared,
        names: &'names BTreeSet<Binder>,
    ) -> Option<&'names Binder> {
        let parameter = declared.parameter(&read.name);
        let hidden =
            parameter.is_some() || read.own.local || (read.place.in_size && declared.lets.contains(&read.name));
        if hidden && !read.place.in_default {
            return None;
        }
        let kinds = |holds: &Holds| self.kinds(holds, read.body.file, LONGEST_CHAIN);
        let meant = declared
            .properties
            .get(&read.name)
            .or(parameter.map(|parameter| &parameter.holds))
            .map(kinds)
            .or_else(|| self.global(&read.name, read.body.file, LONGEST_CHAIN))?;
        names
            .iter()
            .filter(|binder| !(binder.is_property && read.own.property && !read.place.in_default))
            .find(|binder| takes(self.given_by(binder), meant, read.place))
    }
}

/// Whether a name that holds `given` answers a read of one that holds `meant`.
fn takes(given: Kinds, meant: Kinds, place: Place) -> bool {
    (given.value && meant.value)
        || (given.colour && meant.colour)
        || (given.text && (meant.text || (place.in_text && meant.value)))
}
