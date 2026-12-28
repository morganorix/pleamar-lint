//! What the scene files of a rule declare together, for the rules that judge the logic against the
//! scene: the names of each file under its library and its surnames, and the files cited but not given.

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::facts::engine::{DOCUMENT_EVENT_PREFIX, ENGINE_EVENT_PREFIXES, ENGINE_EVENTS, made_by_engine};
use crate::model::facts::links::{EngineLibrary, Links, engine_library};
use crate::model::facts::said::HOLE;
use crate::model::finding::LineFinding;
use crate::model::installed::Installed;
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Where a name written by the logic is declared, as far as the files of the rule tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::model) enum Declaration {
    /// Declared by a scene file, or made by the engine.
    Known,
    /// Not found, but these files, which the rule is not given, may declare it (their numbers).
    MayBeIn(Vec<usize>),
    /// Declared nowhere.
    Unknown,
}

/// A file that an `import` or an `include` leads to and that the rule is not given.
#[derive(Debug)]
struct Unread {
    /// The file and the line of the first `import` or `include` of it.
    file: usize,
    line: usize,
    path: String,
    included: bool,
    /// Imported without a surname: the name of its library is not known.
    bare: bool,
    surnames: BTreeSet<String>,
}

/// The names that files not given to the rule may declare, by number of the file.
#[derive(Debug, Default)]
pub(in crate::model) struct UnreadNames(BTreeMap<usize, BTreeSet<String>>);

impl UnreadNames {
    /// Notes that each file of `numbers` may declare `name`.
    pub(in crate::model) fn insert(&mut self, numbers: Vec<usize>, name: &str) {
        for number in numbers {
            self.0.entry(number).or_default().insert(name.to_owned());
        }
    }
}

/// Whether `template`, such as `ws.$i.there`, can make `name`.
pub(in crate::model) fn can_make(template: &str, name: &str) -> bool {
    let (mut parts, mut names) = (template.split('.'), name.split('.'));
    loop {
        match (parts.next(), names.next()) {
            (None, None) => return true,
            (Some(part), Some(found)) => {
                let same = part.split_once(HOLE).map_or_else(|| part == found, |(start, _)| found.starts_with(start));
                if !same {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// The most letters that may differ between a name and the one it is likely meant to be.
const CLOSE: usize = 2;

/// How many letters must be added, removed or changed to make `other` from `name`.
fn distance(name: &str, other: &str) -> usize {
    let mut row: Vec<usize> = (0..=other.chars().count()).collect();
    for (number, letter) in name.chars().enumerate() {
        let mut next = vec![number + 1];
        for (other_letter, pair) in other.chars().zip(row.windows(2)) {
            let &[diagonal, above] = pair else { continue };
            let left = next.last().copied().unwrap_or_default();
            next.push((diagonal + usize::from(letter != other_letter)).min(above + 1).min(left + 1));
        }
        row = next;
    }
    row.last().copied().unwrap_or_default()
}

/// The one of `names` that `name` is likely meant to be.
pub(in crate::model) fn closest<Name: AsRef<str>>(name: &str, names: impl Iterator<Item = Name>) -> Option<String> {
    let length = name.chars().count();
    let near = names
        .filter(|other| other.as_ref().chars().count().abs_diff(length) <= CLOSE)
        .map(|other| (distance(name, other.as_ref()), other.as_ref().to_owned()));
    near.filter(|(steps, other)| *steps <= CLOSE && *steps < other.len()).min().map(|(_, other)| other)
}

/// The names of all the scene files of a rule.
#[derive(Debug, Default)]
pub(in crate::model) struct SceneNames {
    has_scene: bool,
    unread: Vec<Unread>,
    /// The files that a `mount` leads to and that the rule is not given, each with the file and the
    /// line of its first `mount`.
    unread_mounts: BTreeMap<String, (usize, usize)>,
    /// The numbers of the files that an `import`, `include`, `uses` or `mount` leads to.
    imported: BTreeSet<usize>,
    declared: BTreeSet<String>,
    /// The declared names that hold a `HOLE`.
    templates: BTreeSet<String>,
    /// The first part of the dotted names that can be judged: libraries, surnames, `toast.ago`.
    prefixes: BTreeSet<String>,
    /// The first part of the names that the engine makes: `ui`, a service, a mounted scene.
    engine_owned: BTreeSet<String>,
    models: BTreeSet<String>,
    /// The surnames of whole scenes: what follows is any name of a scene.
    scenes: BTreeSet<String>,
    events: BTreeSet<String>,
    sent: BTreeSet<String>,
    /// The events under their library and their surnames.
    owned_events: BTreeSet<String>,
    /// The images that run a document, plain, under their library and their surnames.
    documents: BTreeSet<String>,
    /// The fields to type in.
    fields: BTreeSet<String>,
    /// What the headers of the elements name: the shapes, the zones, the instances of a component.
    shapes: BTreeSet<String>,
}

impl SceneNames {
    /// What the files of a rule declare together, some of which take another place once `installed`.
    pub(in crate::model) fn read(files: &[Arc<ReadFile<'_>>], installed: &Installed) -> Self {
        let sources: Vec<Source<'_>> = files.iter().map(|file| file.source()).collect();
        let links = Links::new(&sources, installed);
        let mut scene = Self::default();
        let mut surnames: Vec<(usize, String)> = Vec::new();
        for (number, file) in files.iter().enumerate() {
            if extension(file.source().path) != Some("plm") {
                continue;
            }
            scene.has_scene = true;
            let said = file.said();
            for joined in &said.joins {
                let (path, surname) = (joined.path.as_str(), joined.surname.as_deref());
                let targets = links.found(number, path);
                scene.imported.extend(&targets);
                if let Some(surname) = surname.filter(|_| joined.is_scene && !targets.is_empty()) {
                    scene.scenes.insert(surname.to_owned());
                } else if let Some(surname) = surname {
                    surnames.extend(targets.iter().map(|target| (*target, surname.to_owned())));
                }
                if targets.is_empty() {
                    scene.note_unread((number, joined.line), &joined.head, path, &links.named(number, path), surname);
                }
            }
            for (written, line) in &said.mounts {
                let targets = links.found(number, written);
                if targets.is_empty() {
                    scene.unread_mounts.entry(links.named(number, written)).or_insert((number, *line));
                }
                scene.imported.extend(targets);
            }
            scene.events.extend(said.events.iter().cloned());
            scene.sent.extend(said.sent.iter().cloned());
            scene.models.extend(said.models.iter().cloned());
            scene.engine_owned.extend(said.engine_owned.iter().cloned());
            scene.fields.extend(said.fields.iter().cloned());
            scene.shapes.extend(said.shapes.iter().cloned());
        }
        scene.join(files, &surnames);
        scene
    }

    /// Whether another file of the rule imports, includes or mounts the file `number`.
    pub(in crate::model) fn is_imported(&self, number: usize) -> bool {
        self.imported.contains(&number)
    }

    /// The files of the project that the rule is not given and that may use its names (not the
    /// libraries the engine carries), each with the file and the line that cite it: its first
    /// `import` or `include`, else its first `mount`.
    pub(in crate::model) fn unread_users(&self) -> Vec<(String, usize, usize)> {
        let mut places = self.unread_mounts.clone();
        places.extend(self.unread.iter().map(|unread| (unread.path.clone(), (unread.file, unread.line))));
        places
            .into_iter()
            .filter(|(path, _)| engine_library(path).is_none())
            .map(|(path, (file, line))| (path, file, line))
            .collect()
    }

    /// An `import` or `include` (`head`) of `path`, at `place`, which leads to no file of the rule.
    fn note_unread(&mut self, place: (usize, usize), head: &str, path: &str, named: &str, surname: Option<&str>) {
        // Only the short name: what `pleamar:` brings is kept among the files not read.
        if engine_library(path) == Some(EngineLibrary::Short) {
            self.engine_owned.extend(["ui", "Ui"].map(str::to_owned));
            self.engine_owned.extend(surname.map(str::to_owned));
            return;
        }
        let position = self.unread.iter().position(|unread| unread.path == named).unwrap_or_else(|| {
            let (file, line) = place;
            let surnames = BTreeSet::new();
            self.unread.push(Unread { file, line, path: named.to_owned(), included: false, bare: false, surnames });
            self.unread.len() - 1
        });
        let Some(unread) = self.unread.get_mut(position) else { return };
        if head == "include" {
            unread.included = true;
        } else if let Some(surname) = surname {
            unread.surnames.insert(surname.to_owned());
        } else {
            unread.bare = true;
        }
    }

    /// Adds the names of each file, plain, under its library and under its surnames.
    fn join(&mut self, files: &[Arc<ReadFile<'_>>], surnames: &[(usize, String)]) {
        for (number, read) in files.iter().enumerate() {
            if extension(read.source().path) != Some("plm") {
                continue;
            }
            let file = read.said();
            let own = surnames.iter().filter(|(target, _)| *target == number).map(|(_, surname)| surname);
            let owners: Vec<&String> = file.library.iter().chain(own).collect();
            for name in &file.events {
                self.owned_events.extend(owners.iter().map(|owner| format!("{owner}.{name}")));
            }
            for name in &file.documents {
                self.documents.insert(name.clone());
                self.documents.extend(owners.iter().map(|owner| format!("{owner}.{name}")));
            }
            for owner in &owners {
                self.prefixes.insert((*owner).clone());
            }
            for name in &file.names {
                if let Some((prefix, _)) = name.split_once('.') {
                    self.prefixes.insert(prefix.to_owned());
                }
                let names = if name.contains(HOLE) { &mut self.templates } else { &mut self.declared };
                names.insert(name.clone());
                names.extend(owners.iter().map(|owner| format!("{owner}.{name}")));
            }
        }
    }

    /// Where `name`, written by the logic, is declared. Without a scene file, nothing can be said.
    pub(in crate::model) fn find(&self, name: &str) -> Declaration {
        self.find_through_scenes(name, |name| {
            !self.has_scene
                || self.declared.contains(name)
                || made_by_engine(name)
                || self.templates.iter().any(|template| can_make(template, name))
                || name.split_once('.').is_some_and(|(prefix, rest)| {
                    self.engine_owned.contains(prefix)
                        || (self.models.contains(prefix)
                            && (matches!(rest, "count" | "total")
                                || rest.starts_with(|letter: char| letter.is_ascii_digit())))
                })
        })
    }

    /// Where `name` is declared, when `is_known` tells the names declared in the files of the rule: after the
    /// surname of a whole scene, the rest of the name is looked for in the same way.
    fn find_through_scenes(&self, name: &str, is_known: impl Fn(&str) -> bool) -> Declaration {
        let mut asked = vec![name];
        let mut current = name;
        loop {
            if is_known(current) {
                return Declaration::Known;
            }
            match current.split_once('.') {
                Some((prefix, rest)) if self.scenes.contains(prefix) => {
                    asked.push(rest);
                    current = rest;
                }
                _ => break,
            }
        }
        while let Some(innermost) = asked.pop() {
            let found = self.among_unread(innermost);
            if found != Declaration::Unknown {
                return found;
            }
        }
        Declaration::Unknown
    }

    /// The files not given to the rule that may declare `name`.
    fn among_unread(&self, name: &str) -> Declaration {
        let prefix = name.split_once('.').map(|(prefix, _)| prefix);
        let may = |unread: &Unread| {
            unread.included
                || prefix.is_some_and(|prefix| {
                    unread.surnames.contains(prefix) || (unread.bare && !self.prefixes.contains(prefix))
                })
        };
        let found: Vec<usize> =
            self.unread.iter().enumerate().filter(|(_, unread)| may(unread)).map(|(number, _)| number).collect();
        if found.is_empty() { Declaration::Unknown } else { Declaration::MayBeIn(found) }
    }

    /// Where the event `name`, listened to by the logic, comes from.
    pub(in crate::model) fn find_event(&self, name: &str) -> Declaration {
        if let Some(image) = name.strip_prefix(DOCUMENT_EVENT_PREFIX) {
            // `Page.doc@a` is the image `Page.doc` of the mount `a`.
            let image = image.split_once('@').map_or(image, |(image, _)| image);
            return self.find_through_scenes(image, |image| !self.has_scene || self.documents.contains(image));
        }
        self.find_through_scenes(name, |name| {
            !self.has_scene
                || ENGINE_EVENTS.contains(&name)
                || ENGINE_EVENT_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
                || self.events.contains(name)
                || self.owned_events.contains(name)
                || self.events.iter().any(|template| template.contains(HOLE) && can_make(template, name))
                || name.split_once('.').is_some_and(|(prefix, _)| self.engine_owned.contains(prefix))
        })
    }

    /// Where the field `name`, that the logic focuses or listens to, comes from.
    pub(in crate::model) fn find_field(&self, name: &str) -> Declaration {
        self.find_element(name, &self.fields)
    }

    /// Where the zone `name`, that the logic listens to, comes from. A rule that names a shape makes a zone
    /// of it, so any shape is one.
    pub(in crate::model) fn find_zone(&self, name: &str) -> Declaration {
        self.find_element(name, &self.shapes)
    }

    /// The fields to type in and the shapes, without those that a `repeat` makes.
    pub(in crate::model) fn fields(&self) -> impl Iterator<Item = &String> {
        self.fields.iter().filter(|name| !name.contains(HOLE))
    }

    /// See `fields`.
    pub(in crate::model) fn shapes(&self) -> impl Iterator<Item = &String> {
        self.shapes.iter().filter(|name| !name.contains(HOLE))
    }

    /// Where `name` is declared when `among` are the elements of its sort: it may be written after what owns
    /// it, a library or the instance of a component.
    fn find_element(&self, name: &str, among: &BTreeSet<String>) -> Declaration {
        let is_among = |name: &str| {
            among.contains(name) || among.iter().any(|other| other.contains(HOLE) && can_make(other, name))
        };
        self.find_through_scenes(name, |name| {
            let starts = std::iter::once(0).chain(name.match_indices('.').map(|(dot, _)| dot + 1));
            let mut ends = starts.filter_map(|start| name.get(start..));
            !self.has_scene
                || ends.any(is_among)
                || name.split_once('.').is_some_and(|(prefix, _)| self.engine_owned.contains(prefix))
        })
    }

    /// The names of the declared events, those of the live documents included.
    pub(in crate::model) fn events(&self) -> impl Iterator<Item = String> {
        let documents = self.documents.iter().map(|image| format!("{DOCUMENT_EVENT_PREFIX}{image}"));
        self.events.iter().filter(|name| !name.contains(HOLE)).cloned().chain(documents)
    }

    /// Whether the engine makes the name built from `start`, then a part unknown, then `end`. Without a known
    /// start it cannot be told: `.first` ends a name of the engine only after a list that exists.
    pub(in crate::model) fn is_built_by_engine(&self, start: &str, end: &str) -> bool {
        !start.is_empty()
            && (made_by_engine(&format!("{start}0{end}"))
                || start.split_once('.').is_some_and(|(prefix, _)| self.engine_owned.contains(prefix)))
    }

    /// The files not given to the rule, as their `import` or `include` leads to them.
    pub(in crate::model) fn unread_paths(&self) -> impl Iterator<Item = String> {
        self.unread.iter().map(|unread| unread.path.clone())
    }

    /// Whether the scene has files to judge by.
    pub(in crate::model) fn has_scene(&self) -> bool {
        self.has_scene
    }

    /// The declared names that start with `start` and end with `end`, a `repeat` one written with its `$`.
    pub(in crate::model) fn matching(&self, start: &str, end: &str) -> Vec<String> {
        let fits =
            |name: &&String| name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end);
        let made = self.templates.iter().filter(|template| {
            let head = template.split(HOLE).next().unwrap_or_default();
            let tail = template.rsplit(HOLE).next().unwrap_or_default();
            (head.starts_with(start) || start.starts_with(head)) && (tail.ends_with(end) || end.ends_with(tail))
        });
        self.declared.iter().filter(fits).chain(made).cloned().collect()
    }

    /// One doubt for each file not given to the rule, on its `import` or `include`, with the names
    /// of `explained` that it may declare.
    pub(in crate::model) fn unread_doubts(&self, explained: &UnreadNames) -> Vec<(usize, LineFinding)> {
        explained
            .0
            .iter()
            .filter_map(|(number, names)| {
                let unread = self.unread.get(*number)?;
                let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
                let message = format!(
                    "`{}` is not among the files of the rule: the logic uses {}, which it may declare: does it?",
                    unread.path,
                    names.join(", ")
                );
                Some((unread.file, LineFinding::doubt(unread.line, message)))
            })
            .collect()
    }

    /// Whether `name` is declared as an event, and never with `->`.
    pub(in crate::model) fn is_unsent(&self, name: &str) -> bool {
        self.events.contains(name) && !self.sent.contains(name)
    }
}
