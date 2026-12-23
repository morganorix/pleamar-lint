//! What the `.plm` files declare, for the rules that judge the logic against the scene.

use crate::core::path::extension;
use crate::core::plm::{Kind, Token, is_mark, name_of, tokens, written};
use crate::model::finding::LineFinding;
use crate::model::rule::Source;
use crate::model::rules::links::Links;
use std::collections::{BTreeMap, BTreeSet};

/// The statements that give the logic a name it can write: a `prop` is not one, the engine refuses it.
const DECLARING: &[&str] = &["fact", "hints", "model", "pages"];

/// Those among them that make a list, with its `count` and its rows (`rows.0.label`).
const LISTS: &[&str] = &["hints", "model"];

/// The statements whose names own others that the engine makes (`now.hour`, `win.0.title`).
const OWNING: &[&str] = &["service", "windows", "mount"];

/// The facts that always exist (`ALWAYS`, `CAPTURES`, `locale` and `screens.count` in the engine).
const ENGINE: &[&str] = &[
    "screen.width",
    "screen.height",
    "screen.index",
    "monitor.width",
    "monitor.height",
    "pointer.x",
    "pointer.y",
    "cursor.x",
    "cursor.y",
    "local.x",
    "local.y",
    "drag.dx",
    "drag.dy",
    "wheel",
    "wheel.x",
    "wheel.y",
    "pinch.scale",
    "key.ctrl",
    "key.shift",
    "key.alt",
    "key.super",
    "lock.held",
    "drag.over",
    "motion.reduced",
    "color.scheme",
    "self.maximized",
    "self.fullscreen",
    "self.active",
    "self.can_minimize",
    "self.can_maximize",
    "self.can_fullscreen",
    "input.idle",
    "camera.on",
    "screen.on",
    "screens.count",
    "locale",
];

/// The last part of the names the engine makes for an element: `list.pinned`, `field.mention`.
const ELEMENT_PARTS: &[&str] = &["mention", "mentioning", "grab", "pinned", "first", "total"];

/// Whether the engine makes `name` by itself.
fn made_by_engine(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    ENGINE.contains(&name)
        || match parts.as_slice() {
            ["screen", _, "name" | "index" | "width" | "height"]
            | ["stream", _, "width" | "height" | "fps" | "live" | "ended" | "error"]
            | [_, .., "screen", "index" | "width" | "height"] => true,
            [_, .., last] => ELEMENT_PARTS.contains(last),
            _ => false,
        }
}

/// The events the engine sends to `on` by itself, without any declaration
/// (`src/logic_luau.rs` of pleamar 0.9.0-exp.12: `Logic::on_event`).
const ENGINE_EVENTS: &[&str] =
    &["shown", "key", "key_down", "key_up", "link", "copy", "focus", "blur", "frame", "demo", "microphone"];

/// The starts of those it makes from a zone, a field, a fact, a list, a layer or a live source.
const ENGINE_EVENT_PREFIXES: &[&str] = &[
    "enter:", "leave:", "press:", "release:", "scroll:", "text:", "submit:", "paste:", "drop:", "fact:", "model:",
    "layer:", "stream:",
];

/// Names the engine reads that only the rules judging declarations need.
const ENGINE_READ: &[&str] = &["pointer.pressure", "pointer.kind"];

/// Whether the engine reads or sends the fact `name` without any file citing it.
pub(super) fn is_engine_fact(name: &str) -> bool {
    made_by_engine(name) || ENGINE_READ.contains(&name)
}

/// Whether the engine sends the event `name` by itself.
pub(super) fn is_engine_event(name: &str) -> bool {
    ENGINE_EVENTS.contains(&name)
}

/// Where a name written by the logic is declared, as far as the files of the rule tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Declaration {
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
pub(super) struct UnreadNames(BTreeMap<usize, BTreeSet<String>>);

impl UnreadNames {
    /// Notes that each file of `numbers` may declare `name`.
    pub(super) fn insert(&mut self, numbers: Vec<usize>, name: &str) {
        for number in numbers {
            self.0.entry(number).or_default().insert(name.to_owned());
        }
    }
}

/// Stands for the `$` of a name made by a `repeat`: a letter, so that the tokens keep the name whole.
pub(super) const HOLE: char = 'ǂ';

/// The tokens of the scene `text`, each `$` read as a `HOLE`.
pub(super) fn scene_tokens(text: &str) -> Vec<Token> {
    tokens(&text.replace('$', &HOLE.to_string()))
}

/// Whether `template`, such as `ws.$i.there`, can make `name`.
pub(super) fn can_make(template: &str, name: &str) -> bool {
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

/// The names of all the scene files of a rule.
#[derive(Debug, Default)]
pub(super) struct SceneNames {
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
}

/// What one file declares, before the surnames of those that import it.
#[derive(Debug, Default)]
struct FileNames {
    library: Option<String>,
    names: Vec<String>,
    events: Vec<String>,
}

/// Whether a statement can start after `previous`.
pub(super) fn starts_statement(previous: Option<&Token>) -> bool {
    previous.is_none_or(|token| matches!(token.kind, Kind::Line | Kind::Mark(";" | "{" | "}")))
}

/// Whether the `event` whose name is at `position` ends with `->`, after what it carries.
fn is_sent(found: &[Token], position: usize) -> bool {
    let mut after = position + 1;
    if is_mark(found.get(after), "(") {
        while found.get(after).is_some() && !is_mark(found.get(after), ")") {
            after += 1;
        }
        after += 1;
    }
    is_mark(found.get(after), "->")
}

impl SceneNames {
    pub(super) fn read(files: &[Source<'_>]) -> Self {
        let links = Links::new(files);
        let mut scene = Self::default();
        let mut read: Vec<FileNames> = files.iter().map(|_| FileNames::default()).collect();
        let mut surnames: Vec<(usize, String)> = Vec::new();
        for (number, source) in files.iter().enumerate() {
            if extension(source.path) != Some("plm") {
                continue;
            }
            scene.has_scene = true;
            let found = scene_tokens(source.text);
            let mut depth = 0_usize;
            for (position, token) in found.iter().enumerate() {
                match token.kind {
                    Kind::Mark("{") => depth += 1,
                    Kind::Mark("}") => depth = depth.saturating_sub(1),
                    _ => {}
                }
                let previous = position.checked_sub(1).and_then(|before| found.get(before));
                let Some(head) = name_of(Some(token)).filter(|_| starts_statement(previous)) else { continue };
                let Some(file) = read.get_mut(number) else { continue };
                match head {
                    "import" | "include" | "uses" => {
                        let is_scene = name_of(found.get(position + 1)) == Some("scene");
                        let at = position + 1 + usize::from(is_scene);
                        let Some(path) = written(found.get(at)) else { continue };
                        let surname =
                            (name_of(found.get(at + 1)) == Some("as")).then(|| name_of(found.get(at + 2))).flatten();
                        let targets = links.found(number, path);
                        scene.imported.extend(&targets);
                        if let Some(surname) = surname.filter(|_| is_scene && !targets.is_empty()) {
                            scene.scenes.insert(surname.to_owned());
                        } else if let Some(surname) = surname {
                            surnames.extend(targets.iter().map(|target| (*target, surname.to_owned())));
                        }
                        if targets.is_empty() {
                            scene.note_unread((number, token.line), head, path, &links.named(number, path), surname);
                        }
                    }
                    "library" => file.library = name_of(found.get(position + 1)).map(str::to_owned),
                    "event" => {
                        if let Some(name) = name_of(found.get(position + 1)) {
                            scene.events.insert(name.to_owned());
                            file.events.push(name.to_owned());
                            if is_sent(&found, position + 1) {
                                scene.sent.insert(name.to_owned());
                            }
                        }
                    }
                    // `text name = "…"`, or `text name` directly in a library.
                    "text" => {
                        let is_declared =
                            is_mark(found.get(position + 2), "=") || (file.library.is_some() && depth == 1);
                        if let Some(name) = name_of(found.get(position + 1)).filter(|_| is_declared) {
                            file.names.push(name.to_owned());
                        }
                    }
                    _ if DECLARING.contains(&head) => {
                        if let Some(name) = name_of(found.get(position + 1)) {
                            file.names.push(name.to_owned());
                            if LISTS.contains(&head) {
                                scene.models.insert(name.to_owned());
                            }
                        }
                    }
                    _ if OWNING.contains(&head) => {
                        if head == "mount" {
                            scene.note_mounts(&links, number, found.get(position + 1..).unwrap_or_default());
                        }
                        let rest = found.iter().skip(position + 1).take_while(|next| next.kind != Kind::Line);
                        scene.engine_owned.extend(rest.filter_map(|next| name_of(Some(next))).map(str::to_owned));
                    }
                    _ => {}
                }
            }
        }
        scene.join(&read, &surnames);
        scene
    }

    /// The files of a `mount`, whose words after it are `after`: a value mount lists several, maybe on
    /// several lines.
    fn note_mounts(&mut self, links: &Links<'_>, number: usize, after: &[Token]) {
        let mut depth = 0_usize;
        for token in after {
            match &token.kind {
                Kind::Mark("{") => depth += 1,
                Kind::Mark("}") => depth = depth.saturating_sub(1),
                Kind::Line if depth == 0 => return,
                Kind::Text { written, .. } if extension(written) == Some("plm") => {
                    let targets = links.found(number, written);
                    if targets.is_empty() {
                        self.unread_mounts.entry(links.named(number, written)).or_insert((number, token.line));
                    }
                    self.imported.extend(targets);
                }
                _ => {}
            }
        }
    }

    /// Whether another file of the rule imports, includes or mounts the file `number`.
    pub(super) fn is_imported(&self, number: usize) -> bool {
        self.imported.contains(&number)
    }

    /// The files of the project that the rule is not given and that may use its names (not the
    /// libraries the engine carries), each with the file and the line that cite it: its first
    /// `import` or `include`, else its first `mount`.
    pub(super) fn unread_users(&self) -> Vec<(String, usize, usize)> {
        let mut places = self.unread_mounts.clone();
        places.extend(self.unread.iter().map(|unread| (unread.path.clone(), (unread.file, unread.line))));
        places
            .into_iter()
            .filter(|(path, _)| !path.starts_with("pleamar:"))
            .map(|(path, (file, line))| (path.replace(HOLE, "$"), file, line))
            .collect()
    }

    /// An `import` or `include` (`head`) of `path`, at `place`, which leads to no file of the rule.
    fn note_unread(&mut self, place: (usize, usize), head: &str, path: &str, named: &str, surname: Option<&str>) {
        if path == "ui" {
            // The library the engine carries.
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
    fn join(&mut self, read: &[FileNames], surnames: &[(usize, String)]) {
        for (number, file) in read.iter().enumerate() {
            let own = surnames.iter().filter(|(target, _)| *target == number).map(|(_, surname)| surname);
            let owners: Vec<&String> = file.library.iter().chain(own).collect();
            for name in &file.events {
                self.owned_events.extend(owners.iter().map(|owner| format!("{owner}.{name}")));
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
    pub(super) fn find(&self, name: &str) -> Declaration {
        if !self.has_scene
            || self.declared.contains(name)
            || made_by_engine(name)
            || self.templates.iter().any(|template| can_make(template, name))
        {
            return Declaration::Known;
        }
        if let Some((prefix, rest)) = name.split_once('.') {
            if self.engine_owned.contains(prefix)
                || (self.models.contains(prefix)
                    && (matches!(rest, "count" | "total") || rest.starts_with(|letter: char| letter.is_ascii_digit())))
            {
                return Declaration::Known;
            }
            if self.scenes.contains(prefix) {
                let inside = self.find(rest);
                if inside != Declaration::Unknown {
                    return inside;
                }
            }
        }
        self.among_unread(name)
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
    pub(super) fn find_event(&self, name: &str) -> Declaration {
        if !self.has_scene
            || ENGINE_EVENTS.contains(&name)
            || ENGINE_EVENT_PREFIXES.iter().any(|prefix| name.starts_with(prefix))
            || self.events.contains(name)
            || self.owned_events.contains(name)
            || self.events.iter().any(|template| template.contains(HOLE) && can_make(template, name))
        {
            return Declaration::Known;
        }
        if let Some((prefix, rest)) = name.split_once('.') {
            if self.engine_owned.contains(prefix) {
                return Declaration::Known;
            }
            if self.scenes.contains(prefix) {
                let inside = self.find_event(rest);
                if inside != Declaration::Unknown {
                    return inside;
                }
            }
        }
        self.among_unread(name)
    }

    /// The names of the declared events.
    pub(super) fn events(&self) -> impl Iterator<Item = &str> {
        self.events.iter().filter(|name| !name.contains(HOLE)).map(String::as_str)
    }

    /// Whether the engine makes the name built from `start`, then a part unknown, then `end`. Without a known
    /// start it cannot be told: `.first` ends a name of the engine only after a list that exists.
    pub(super) fn is_built_by_engine(&self, start: &str, end: &str) -> bool {
        !start.is_empty()
            && (made_by_engine(&format!("{start}0{end}"))
                || start.split_once('.').is_some_and(|(prefix, _)| self.engine_owned.contains(prefix)))
    }

    /// The files not given to the rule, as their `import` or `include` leads to them.
    pub(super) fn unread_paths(&self) -> impl Iterator<Item = String> {
        self.unread.iter().map(|unread| unread.path.replace(HOLE, "$"))
    }

    /// Whether the scene has files to judge by.
    pub(super) fn has_scene(&self) -> bool {
        self.has_scene
    }

    /// The declared names that start with `start` and end with `end`, a `repeat` one written with its `$`.
    pub(super) fn matching(&self, start: &str, end: &str) -> Vec<String> {
        let fits =
            |name: &&String| name.len() >= start.len() + end.len() && name.starts_with(start) && name.ends_with(end);
        let made = self.templates.iter().filter(|template| {
            let head = template.split(HOLE).next().unwrap_or_default();
            let tail = template.rsplit(HOLE).next().unwrap_or_default();
            (head.starts_with(start) || start.starts_with(head)) && (tail.ends_with(end) || end.ends_with(tail))
        });
        self.declared.iter().filter(fits).chain(made).map(|name| name.replace(HOLE, "$")).collect()
    }

    /// One doubt for each file not given to the rule, on its `import` or `include`, with the names
    /// of `explained` that it may declare.
    pub(super) fn unread_doubts(&self, explained: &UnreadNames) -> Vec<(usize, LineFinding)> {
        explained
            .0
            .iter()
            .filter_map(|(number, names)| {
                let unread = self.unread.get(*number)?;
                let names: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
                let message = format!(
                    "`{}` is not among the files of the rule: the logic uses {}, which it may declare: does it?",
                    unread.path.replace(HOLE, "$"),
                    names.join(", ")
                );
                Some((unread.file, LineFinding::doubt(unread.line, message)))
            })
            .collect()
    }

    /// Whether `name` is declared as an event, and never with `->`.
    pub(super) fn is_unsent(&self, name: &str) -> bool {
        self.events.contains(name) && !self.sent.contains(name)
    }
}
