//! The ways out of a call that goes against the order: move what is called, or call it from what
//! calls the caller. One is told only when the files say that it holds: everything the moved
//! component names must mean the same from its new file, and the calls, counted again with the
//! change, must say nothing new. In doubt a way is not told.

use crate::core::plm::{Kind, Token, is_mark, name_of};
use crate::model::ReadFile;
use crate::model::facts::language::SCENE_WORDS;
use crate::model::facts::outline::{Sentence, Step};
use crate::model::facts::said::{Declaring, declaring};
use crate::model::facts::scenes::{SHAPES, WRITING_BLOCKS, root_of};
use crate::model::files::Files;
use crate::model::layers::{FileLink, Folder, rank_against, stages};
use crate::model::orders::Order;
use crate::model::structure::{CallSite, Construction, Role, Unit, UnitKind};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The words whose second word is no declaration.
const SPEAKING: &[&str] = &["emit", "impulse", "include", "on"];

/// The words whose name may be followed by what it carries: elsewhere `text if(…)` calls a function.
const CARRYING: &[&str] = &["component", "event", "gesture"];

/// The words followed by a path, which is read from the file that writes it.
const LOCATING: &[&str] = &["file", "include", "mount", "share"];

/// How many calls to change are cited.
const CITED: usize = 3;

/// A call that a rule finds wrong, with its two stages.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Fault {
    pub path: String,
    pub line: usize,
    pub caller: String,
    pub called: String,
    pub is_doubt: bool,
}

/// The faults of a set of links.
pub(super) type Judge = fn(&[FileLink<'_>], &[Order]) -> BTreeSet<Fault>;

/// What a component writes.
#[derive(Default)]
struct Body {
    /// Every name in it that may come from outside: not those it has already declared itself, which
    /// the engine finds first.
    names: BTreeSet<String>,
    /// Those it declares.
    own: BTreeSet<String>,
    has_path: bool,
}

/// The names of one file.
#[derive(Default)]
struct Names {
    /// Those declared outside its components, and the components.
    outside: BTreeSet<String>,
    components: BTreeMap<String, Body>,
}

/// The place in `sentence` of the name that it declares.
fn naming_place(sentence: &Sentence) -> Option<usize> {
    let words = sentence.words.as_slice();
    let head = name_of(words.first()).filter(|head| !SPEAKING.contains(head) && !sentence.is_property)?;
    let place = match head {
        // `import "path" as surname`.
        "import" | "uses" => words.len().checked_sub(1).filter(|last| *last > 0)?,
        // `zone box name`: the name follows the shape.
        "zone" | "clip" => {
            words.iter().position(|word| name_of(Some(word)).is_some_and(|word| SHAPES.contains(&word)))? + 1
        }
        // `text name { … }` shows the text called `name`.
        "text" if words.len() == 2 => return None,
        _ => 1,
    };
    name_of(words.get(place))?;
    // `line x, y`, `text if(…)`: what follows makes it a value.
    let after = words.get(place + 1);
    let is_value = [",", "+", "-", "*", "/"].iter().any(|mark| is_mark(after, mark))
        || (is_mark(after, "(") && !CARRYING.contains(&head));
    (!is_value).then_some(place)
}

/// The name that `sentence` declares, without the parts after its first dot.
fn declared_by(sentence: &Sentence) -> Option<&str> {
    name_of(sentence.words.get(naming_place(sentence)?)).map(root_of)
}

/// The place of the name that `sentence`, inside a component, declares for all that follows it there:
/// from then on the engine finds it before any name from outside.
fn binding_place(sentence: &Sentence) -> Option<usize> {
    let head = name_of(sentence.words.first())?;
    let place = naming_place(sentence)?;
    let is_binding = match declaring(head) {
        Some(Declaring::Written | Declaring::List | Declaring::Scene) => true,
        Some(Declaring::Assigned) => is_mark(sentence.words.get(place + 1), "="),
        Some(Declaring::Owner) => false,
        None => matches!(head, "for" | "let" | "repeat" | "zone"),
    };
    // `pose look.y = 0` moves a part of `look`, which may come from outside.
    let is_whole = name_of(sentence.words.get(place)).is_some_and(|name| !name.contains('.'));
    (is_binding && is_whole).then_some(place)
}

/// Whether the first of `words` is a word of the language that starts a statement, as in `on press`: `on = 3`
/// writes a name.
fn is_statement_word(words: &[Token]) -> bool {
    let is_written = ["=", "+", "-", "*", "/", "[", ":"].iter().any(|mark| is_mark(words.get(1), mark));
    !is_written && name_of(words.first()).is_some_and(|name| SCENE_WORDS.contains(&name))
}

/// The parameters written in the header `words`, and their default values, each after its `=`.
fn parameters(words: &[Token]) -> (BTreeSet<String>, Vec<Token>) {
    let mut depth = 0_usize;
    let mut found = BTreeSet::new();
    let mut defaults = Vec::new();
    let mut is_default = false;
    for pair in words.windows(2) {
        let [mark, after] = pair else { continue };
        if is_mark(Some(mark), "(") {
            depth += 1;
        } else if is_mark(Some(mark), ")") {
            depth = depth.saturating_sub(1);
        }
        if depth == 1 && (is_mark(Some(mark), "(") || is_mark(Some(mark), ",")) {
            // The `(` of a default value closes at the depth where it opened, so this one starts a parameter.
            is_default = false;
            found.extend(name_of(Some(after)).map(str::to_owned));
        } else if depth == 1 && is_mark(Some(mark), "=") {
            is_default = true;
        }
        if is_default {
            defaults.push(mark.clone());
        }
    }
    (found, defaults)
}

impl Body {
    /// Adds the names that `words` read, but those of `bound`; `is_writing` when their block writes states.
    fn add(&mut self, words: &[Token], bound: &[String], is_writing: bool) {
        for word in words {
            if let Kind::Text { holes, .. } = &word.kind {
                self.add_names(holes, bound, |_| false);
            }
        }
        // `size: 3` gives a value to a property, not to a name of the scene.
        let is_key = |place: usize| is_mark(words.get(place + 1), ":") && (place > 0 || !is_writing);
        self.add_names(words, bound, |place| is_key(place) || (place == 0 && is_statement_word(words)));
    }

    /// Adds the names of `words`, but those of `bound` and those at a place that `is_skipped`.
    fn add_names(&mut self, words: &[Token], bound: &[String], is_skipped: impl Fn(usize) -> bool) {
        for (place, word) in words.iter().enumerate() {
            let Some(name) = name_of(Some(word)) else { continue };
            self.has_path |= LOCATING.contains(&name);
            // `max(a, b)` calls a function of the language, whatever the scene calls `max`.
            let is_function = is_mark(words.get(place + 1), "(") && SCENE_WORDS.contains(&name);
            let name = root_of(name);
            if !is_function && !is_skipped(place) && !bound.iter().any(|one| one == name) {
                self.names.insert(name.to_owned());
            }
        }
    }
}

impl Names {
    fn read(file: &ReadFile<'_>) -> Self {
        let mut found = Self::default();
        // The open blocks; a `repeat` or a `for` with how many names were bound before it.
        let mut blocks: Vec<(String, Option<usize>)> = Vec::new();
        // The component being read, and how many blocks are around it.
        let mut inside: Option<(String, usize)> = None;
        // The names that it has declared so far, for all that follows.
        let mut bound: Vec<String> = Vec::new();
        for step in file.outline() {
            let sentence = match step {
                Step::Written(sentence) => sentence,
                Step::Closed(_) => {
                    if let Some((_, Some(length))) = blocks.pop() {
                        bound.truncate(length);
                    }
                    inside = inside.filter(|(_, depth)| blocks.len() > *depth);
                    continue;
                }
            };
            let head = name_of(sentence.words.first()).unwrap_or_default();
            let declared = declared_by(sentence);
            let kept = matches!(head, "for" | "repeat").then_some(bound.len());
            if let Some((name, _)) = &inside {
                let is_writing = blocks.last().is_some_and(|(block, _)| WRITING_BLOCKS.contains(&block.as_str()));
                let body = found.components.entry(name.clone()).or_default();
                body.own.extend(declared.map(str::to_owned));
                if let Some(place) = binding_place(sentence) {
                    // Its value is read before the name exists.
                    let (before, named) = sentence.words.split_at(place);
                    body.add(before, &bound, is_writing);
                    body.add(named.get(1..).unwrap_or_default(), &bound, is_writing);
                    bound.extend(declared.map(str::to_owned));
                } else {
                    body.add(&sentence.words, &bound, is_writing);
                }
            } else {
                found.outside.extend(declared.map(str::to_owned));
                if let Some(name) = declared.filter(|_| head == "component") {
                    let body = found.components.entry(name.to_owned()).or_default();
                    let (own, defaults) = parameters(&sentence.words);
                    body.add(&defaults, &[], false);
                    bound = own.iter().cloned().collect();
                    body.own.extend(own);
                    if sentence.opens {
                        inside = Some((name.to_owned(), blocks.len()));
                    }
                }
            }
            if sentence.opens {
                blocks.push((head.to_owned(), kept));
            }
        }
        found
    }
}

/// What the ways out are looked for in.
pub(super) struct WaysOut<'run, 'files> {
    map: &'run Construction,
    files: &'run Files<'files>,
    links: &'run [FileLink<'run>],
    folders: &'run [Folder],
    orders: &'run [Order],
    judge: Judge,
    before: BTreeSet<Fault>,
    names: BTreeMap<&'files str, Names>,
}

impl<'run, 'files> WaysOut<'run, 'files> {
    /// The ways out of the faults that `judge` finds in `links`, whose layers are `folders`.
    pub(super) fn new(
        (map, files): (&'run Construction, &'run Files<'files>),
        reads: &[Arc<ReadFile<'files>>],
        (links, folders): (&'run [FileLink<'run>], &'run [Folder]),
        (judge, orders): (Judge, &'run [Order]),
    ) -> Self {
        let names = reads.iter().map(|read| (read.source().path, Names::read(read))).collect();
        Self { map, files, links, folders, orders, judge, before: judge(links, orders), names }
    }

    /// The ways out of `fault`, in no order of merit.
    pub(super) fn of(&self, fault: &Fault) -> Vec<String> {
        let is_cause = |link: &&FileLink<'_>| {
            link.from == fault.path
                && link.line == fault.line
                && stages(link.from, link.to).is_some_and(|(_, from, to)| from == fault.caller && to == fault.called)
        };
        let causes: BTreeSet<(Option<usize>, usize, &str)> =
            self.links.iter().filter(is_cause).map(|link| (link.caller, link.called, link.to)).collect();
        // With several calls on the line, changing one leaves the fault.
        let mut causes = causes.into_iter();
        let (Some((Some(from), to, home)), None) = (causes.next(), causes.next()) else { return Vec::new() };
        if fault.is_doubt {
            return Vec::new();
        }
        let path = fault.path.as_str();
        let moved = self.moved(to, home, path, fault);
        moved.into_iter().chain(self.raised((from, path), (to, home), fault)).collect()
    }

    /// The component numbered `unit`, with what it uses of the state.
    fn component(&self, unit: usize) -> Option<(&'run Unit, &'run Role)> {
        let unit = self.map.units.get(unit)?;
        match &unit.kind {
            UnitKind::Component(role) => Some((unit, role)),
            UnitKind::Part { .. } | UnitKind::Scene => None,
        }
    }

    /// The calls of the component numbered `unit`; none when one of them is not sure or uses a surname.
    fn calls_of(&self, unit: usize, name: &str) -> Option<Vec<&'run CallSite>> {
        let is_named = |call: &&CallSite| call.name.rsplit('.').next() == Some(name);
        let calls: Vec<&CallSite> = self.map.calls.iter().filter(is_named).collect();
        calls.iter().all(|call| call.unit == Some(unit) && !call.is_ambiguous && call.name == name).then_some(calls)
    }

    /// Whether `links` no longer hold `fault`, and nothing new.
    fn is_better(&self, links: &[FileLink<'_>], fault: &Fault) -> bool {
        let after = (self.judge)(links, self.orders);
        !after.contains(fault) && after.is_subset(&self.before)
    }

    /// The way out that puts the component `called` of the file `home` in the file `destination`.
    fn moved(&self, called: usize, home: &str, destination: &str, fault: &Fault) -> Option<String> {
        let (unit, role) = self.component(called)?;
        let has_state = match role {
            Role::Generic { .. } | Role::NeverCalled(_) => false,
            Role::Shared { uses, .. } | Role::Own { uses, .. } => !uses.is_empty(),
        };
        let body = self.names.get(home)?.components.get(&unit.name)?;
        let is_fixed = self.files.mounted.contains(home) || !self.are_editable([home, destination]);
        if has_state || is_fixed || body.has_path {
            return None;
        }
        let calls = self.calls_of(called, &unit.name)?;
        let is_free = self.names.iter().all(|(path, names)| *path == home || !names.outside.contains(&unit.name));
        let mut names = body.names.iter().filter(|name| **name != unit.name);
        if !is_free || !names.all(|name| self.is_same_there(name, body, home, destination)) {
            return None;
        }
        let joins = self.joins(destination, calls.iter().map(|call| call.path.as_str()))?;
        let changed: Vec<FileLink<'_>> = self
            .links
            .iter()
            .map(|link| FileLink {
                from: if link.caller == Some(called) { destination } else { link.from },
                to: if link.called == called && link.to == home { destination } else { link.to },
                ..*link
            })
            .collect();
        self.is_better(&changed, fault)
            .then(|| format!("move `{}` to `{destination}`, where all it uses is seen{joins}", unit.name))
    }

    /// Whether `name`, read by `body`, means in the file `there` what it means in the file `here`.
    fn is_same_there(&self, name: &str, body: &Body, here: &str, there: &str) -> bool {
        let declares = |path: &str| self.names.get(path).is_some_and(|names| names.outside.contains(name));
        let seen = |path: &str, scene: &[String]| self.declaring_in(name, path, scene);
        let scenes = self.scenes_of(here);
        if scenes.iter().any(|scene| seen(here, scene) != seen(there, scene)) {
            return false;
        }
        let known: BTreeSet<String> = scenes.iter().flat_map(|scene| seen(here, scene)).collect();
        if known.is_empty() {
            // No file declares it here, but a caller may give it: a strict file never asks its callers.
            let mut components = self.names.values().flat_map(|names| names.components.values());
            let is_elsewhere = self.names.keys().any(|path| declares(path));
            let is_alike = self.is_strict(here) == self.is_strict(there) || body.own.contains(name);
            return !is_elsewhere && (is_alike || !components.any(|one| one.own.contains(name)));
        }
        // What stays in the file left, or is above the new one, would be read upwards.
        let is_below = |file: &str| match stages(there, file) {
            Some((_, own, other)) => own == other || rank_against(self.folders, there, file) == Some(Ordering::Greater),
            None => true,
        };
        known.iter().all(|file| file != here && is_below(file))
    }

    /// The way out that calls the component `piece` of the file `home` from what calls `passer`, of
    /// the file `from`.
    fn raised(&self, (passer, from): (usize, &str), (piece, home): (usize, &str), fault: &Fault) -> Option<String> {
        let ((unit, _), (target, _)) = (self.component(passer)?, self.component(piece)?);
        let calls = self.calls_of(passer, &unit.name)?;
        let is_recursive = calls.iter().any(|call| call.from == Some(passer));
        if calls.is_empty() || is_recursive || self.files.mounted.contains(from) || passer == piece {
            return None;
        }
        self.calls_of(piece, &target.name)?;
        if !self.means_the_same_without((passer, from), piece, &calls) {
            return None;
        }
        if !self.are_editable(calls.iter().map(|call| call.path.as_str()).chain([from])) {
            return None;
        }
        let joins = self.joins(home, calls.iter().map(|call| call.path.as_str()))?;
        let kept = self.links.iter().copied().filter(|link| link.caller != Some(passer) || link.called != piece);
        let judged = calls.iter().filter(|call| self.map.is_judged(&call.path));
        let raised = judged.map(|call| FileLink {
            from: &call.path,
            line: call.line,
            to: home,
            caller: call.from,
            called: piece,
        });
        let changed: Vec<FileLink<'_>> = kept.chain(raised).collect();
        if !self.is_better(&changed, fault) {
            return None;
        }
        let cited: Vec<String> =
            calls.iter().take(CITED).map(|call| format!("`{}:{}`", call.path, call.line)).collect();
        let more = if calls.len() > CITED { ", …" } else { "" };
        let (name, raised) = (&unit.name, &target.name);
        Some(format!(
            "call `{raised}` where `{name}` is called ({}{more}), not in `{name}`{joins}; not checked: its place in \
             the drawing and the values that `{name}` gives it",
            cited.join(", ")
        ))
    }

    /// Whether the component `piece`, and those it calls, read nothing that `passer`, of the file `from`, gives
    /// them by its names: once `calls`, those of `passer`, call `piece` themselves, `passer` is no longer asked.
    fn means_the_same_without(&self, (passer, from): (usize, &str), piece: usize, calls: &[&CallSite]) -> bool {
        let body_of = |unit: usize| {
            let unit = self.map.units.get(unit)?;
            Some((unit.path.as_str(), self.names.get(unit.path.as_str())?.components.get(&unit.name)?))
        };
        let Some((_, giving)) = body_of(passer) else { return false };
        let mut seen = BTreeSet::from([piece]);
        let mut next = vec![piece];
        while let Some(unit) = next.pop() {
            let Some((path, body)) = body_of(unit) else { return false };
            // A strict file never asks its callers, nor do those it calls through it.
            if self.is_strict(path) {
                continue;
            }
            let mut asked = body.names.iter().filter(|name| self.declaring_everywhere(name, path).is_empty());
            let is_given = |name: &String| {
                let there = self.declaring_everywhere(name, from);
                // What the file of `passer` sees must be what each new caller finds first.
                let is_kept = |call: &&CallSite| {
                    let is_own = call.from.and_then(body_of).is_some_and(|(_, body)| body.own.contains(name));
                    !is_own && self.declaring_everywhere(name, &call.path) == there
                };
                giving.own.contains(name) || (!there.is_empty() && !calls.iter().all(is_kept))
            };
            if asked.any(is_given) {
                return false;
            }
            for call in self.map.calls.iter().filter(|call| call.from == Some(unit)) {
                if call.is_ambiguous {
                    return false;
                }
                next.extend(call.unit.filter(|called| seen.insert(*called)));
            }
        }
        true
    }

    fn is_strict(&self, path: &str) -> bool {
        self.files.by_path.get(path).is_some_and(|file| file.is_strict)
    }

    /// The files that declare `name`, outside their components, among those that `path` sees with `scene`.
    fn declaring_in(&self, name: &str, path: &str, scene: &[String]) -> BTreeSet<String> {
        let declares = |file: &&str| self.names.get(file).is_some_and(|names| names.outside.contains(name));
        self.files.sees(path, scene).into_iter().filter(declares).map(str::to_owned).collect()
    }

    /// The same in each scene that reads `path`; empty when a scene has none.
    fn declaring_everywhere(&self, name: &str, path: &str) -> BTreeSet<String> {
        let scenes: Vec<BTreeSet<String>> =
            self.scenes_of(path).into_iter().map(|scene| self.declaring_in(name, path, scene)).collect();
        if scenes.iter().any(BTreeSet::is_empty) { BTreeSet::new() } else { scenes.into_iter().flatten().collect() }
    }

    /// The files of each scene that reads `path`: no file, once, when none does.
    fn scenes_of<'map>(&'map self, path: &'map str) -> Vec<&'map [String]> {
        let scenes: Vec<&[String]> = self.map.scenes_reading(path).map(|scene| scene.files.as_slice()).collect();
        if scenes.is_empty() { vec![&[]] } else { scenes }
    }

    fn are_editable<'path>(&self, paths: impl IntoIterator<Item = &'path str>) -> bool {
        paths.into_iter().all(|path| self.files.is_editable(path))
    }

    /// What to say of the imports that `places` need to see the names of `target`, empty when they all
    /// see it; none when one of them cannot import it.
    fn joins<'path>(&self, target: &str, places: impl Iterator<Item = &'path str>) -> Option<String> {
        let is_blind = |path: &&str| *path != target && !self.files.sees_everywhere(self.map, path, target);
        let needing: BTreeSet<&str> = places.filter(is_blind).collect();
        if needing.is_empty() {
            return Some(String::new());
        }
        let is_library = self.files.by_path.get(target).is_some_and(|file| file.is_library);
        let is_possible = is_library
            && self.are_editable(needing.iter().copied())
            && !self.files.is_circle(self.map, target, needing.iter().copied())
            && !self.has_surname(target)
            && !needing.iter().any(|path| self.is_clash(path, target));
        let written = |path: &str| self.map.installed.path_from(path, target);
        let each = needing.iter().map(|path| format!("`import \"{}\"` in `{path}`", written(path)));
        is_possible.then(|| format!(", and write {}", each.collect::<Vec<_>>().join(", ")))
    }

    /// Whether a file imports `target` under a surname: a scene takes only one for a library.
    fn has_surname(&self, target: &str) -> bool {
        let links = &self.files.links;
        let number = links.number(target);
        self.files.by_path.iter().any(|(path, file)| {
            let Some(from) = links.number(path) else { return false };
            let mut surnamed = file.joins.difference(&file.imports);
            surnamed.any(|joined| links.found(from, joined).into_iter().any(|found| Some(found) == number))
        })
    }

    /// Whether `path`, once it imports `target`, sees a name declared twice.
    fn is_clash(&self, path: &str, target: &str) -> bool {
        let alone: &[String] = &[];
        let brought = self.files.reached_by(target);
        let scenes = self.map.scenes_reading(path).map(|scene| scene.files.as_slice());
        scenes.chain([alone]).any(|scene| {
            let seen = self.files.sees(path, scene);
            let outside = |file: &str| self.names.get(file).map(|names| &names.outside);
            let known: BTreeSet<&String> = seen.iter().filter_map(|file| outside(file)).flatten().collect();
            let mut added =
                brought.iter().filter(|file| !seen.contains(file)).filter_map(|file| outside(file)).flatten();
            added.any(|name| known.contains(name))
        })
    }
}
