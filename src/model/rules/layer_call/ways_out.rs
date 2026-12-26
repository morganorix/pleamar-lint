//! The ways out of a call that goes against the order: move what is called, or call it from what
//! calls the caller. One is told only when the files say that it holds: everything the moved
//! component names must mean the same from its new file, and the calls, counted again with the
//! change, must say nothing new. In doubt a way is not told.

use crate::core::path::path_from;
use crate::core::plm::{Token, is_mark, name_of};
use crate::model::ReadFile;
use crate::model::facts::outline::{Sentence, Step};
use crate::model::facts::scenes::{WRITING_BLOCKS, names_in, root_of};
use crate::model::files::Files;
use crate::model::layers::{FileLink, Folder, rank_against, stages};
use crate::model::orders::Order;
use crate::model::structure::{CallSite, Construction, Role, Unit, UnitKind};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The words whose second word is no declaration.
const SPEAKING: &[&str] = &["emit", "impulse", "include", "on"];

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
    /// Every name in it that may come from outside.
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

/// The name that `sentence` declares.
fn declared_by(sentence: &Sentence) -> Option<&str> {
    let head = name_of(sentence.words.first()).filter(|head| !SPEAKING.contains(head))?;
    // `import "path" as surname`.
    let place = if head == "import" || head == "uses" { sentence.words.len().checked_sub(1)? } else { 1 };
    name_of(sentence.words.get(place)).filter(|_| place > 0 && !sentence.is_property)
}

/// The parameters written in the header `words`.
fn parameters(words: &[Token]) -> BTreeSet<String> {
    let mut depth = 0_usize;
    let mut found = BTreeSet::new();
    for pair in words.windows(2) {
        let [mark, after] = pair else { continue };
        if is_mark(Some(mark), "(") {
            depth += 1;
        } else if is_mark(Some(mark), ")") {
            depth = depth.saturating_sub(1);
        }
        if depth == 1 && (is_mark(Some(mark), "(") || is_mark(Some(mark), ",")) {
            found.extend(name_of(Some(after)).map(str::to_owned));
        }
    }
    found
}

impl Body {
    /// Adds `sentence`; `is_writing` when its block writes states.
    fn add(&mut self, sentence: &Sentence, is_writing: bool) {
        let names = names_in(&sentence.words);
        self.has_path |= names.iter().any(|name| LOCATING.contains(&name.as_str()));
        // `size: 3` gives a value to a property, not to a name of the scene.
        let keys = sentence.words.windows(2).enumerate().filter_map(|(place, pair)| {
            let key = name_of(pair.first()).filter(|_| is_mark(pair.get(1), ":"))?;
            (place > 0 || !is_writing).then_some(key)
        });
        let keys: BTreeSet<&str> = keys.collect();
        let reads = |name: &str| {
            sentence.words.windows(2).any(|pair| name_of(pair.first()) == Some(name) && !is_mark(pair.get(1), ":"))
                || name_of(sentence.words.last()) == Some(name)
        };
        let used = names.iter().filter(|name| !keys.contains(name.as_str()) || reads(name));
        self.names.extend(used.map(|name| root_of(name).to_owned()));
        self.own.extend(declared_by(sentence).map(str::to_owned));
    }
}

impl Names {
    fn read(file: &ReadFile<'_>) -> Self {
        let mut found = Self::default();
        let mut blocks: Vec<String> = Vec::new();
        // The component being read, and how many blocks are around it.
        let mut inside: Option<(String, usize)> = None;
        for step in file.outline() {
            let sentence = match step {
                Step::Written(sentence) => sentence,
                Step::Closed(_) => {
                    blocks.pop();
                    inside = inside.filter(|(_, depth)| blocks.len() > *depth);
                    continue;
                }
            };
            let head = name_of(sentence.words.first()).unwrap_or_default();
            let declared = declared_by(sentence);
            if let Some((name, _)) = &inside {
                let is_writing = blocks.last().is_some_and(|block| WRITING_BLOCKS.contains(&block.as_str()));
                found.components.entry(name.clone()).or_default().add(sentence, is_writing);
            } else {
                found.outside.extend(declared.map(str::to_owned));
                if let Some(name) = declared.filter(|_| head == "component") {
                    let body = found.components.entry(name.to_owned()).or_default();
                    body.add(sentence, false);
                    body.own.extend(parameters(&sentence.words));
                    if sentence.opens {
                        inside = Some((name.to_owned(), blocks.len()));
                    }
                }
            }
            if sentence.opens {
                blocks.push(head.to_owned());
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
        let seen = |path: &str, scene: &[String]| -> BTreeSet<String> {
            let files = self.files.sees(path, scene).into_iter().filter(|file| declares(file));
            files.map(str::to_owned).collect()
        };
        let mut scenes: Vec<&[String]> = self.map.scenes_reading(here).map(|scene| scene.files.as_slice()).collect();
        if scenes.is_empty() {
            scenes.push(&[]);
        }
        if scenes.iter().any(|scene| seen(here, scene) != seen(there, scene)) {
            return false;
        }
        let known: BTreeSet<String> = scenes.iter().flat_map(|scene| seen(here, scene)).collect();
        if known.is_empty() {
            // No file declares it here, but a caller may give it: a strict file never asks its callers.
            let is_strict = |path: &str| self.files.by_path.get(path).is_some_and(|file| file.is_strict);
            let mut components = self.names.values().flat_map(|names| names.components.values());
            let is_elsewhere = self.names.keys().any(|path| declares(path));
            let is_alike = is_strict(here) == is_strict(there) || body.own.contains(name);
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
        let each = needing.iter().map(|path| format!("`import \"{}\"` in `{path}`", path_from(path, target)));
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
