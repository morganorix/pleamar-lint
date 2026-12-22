//! What the `.plm` files declare, for the rules that judge the logic against the scene.

use crate::core::path::extension;
use crate::core::plm::{Kind, Token, is_mark, name_of, tokens, written};
use crate::model::rule::Source;
use crate::model::rules::links::Links;
use std::collections::BTreeSet;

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

/// Stands for the `$` of a name made by a `repeat`: a letter, so that the tokens keep the name whole.
const HOLE: char = 'ǂ';

/// Whether `template`, such as `ws.$i.there`, can make `name`.
fn can_make(template: &str, name: &str) -> bool {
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
    /// An `include` leads to a file that is not read: any name may be in it.
    is_incomplete: bool,
    /// An import without a surname leads to a file that is not read: its library is not known.
    has_unread_library: bool,
    declared: BTreeSet<String>,
    /// The declared names that hold a `HOLE`.
    templates: BTreeSet<String>,
    /// The first part of the dotted names that can be judged: libraries, surnames, `toast.ago`.
    prefixes: BTreeSet<String>,
    /// The first part of the names that cannot: their owner is made by the engine or not read.
    doubtful: BTreeSet<String>,
    models: BTreeSet<String>,
    /// The surnames of whole scenes: what follows is any name of a scene.
    scenes: BTreeSet<String>,
    events: BTreeSet<String>,
    sent: BTreeSet<String>,
}

/// What one file declares, before the surnames of those that import it.
#[derive(Debug, Default)]
struct FileNames {
    library: Option<String>,
    names: Vec<String>,
}

/// Whether a statement can start after `previous`.
fn starts_statement(previous: Option<&Token>) -> bool {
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
            let found = tokens(&source.text.replace('$', &HOLE.to_string()));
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
                        if let Some(surname) = surname.filter(|_| is_scene && !targets.is_empty()) {
                            scene.scenes.insert(surname.to_owned());
                        } else if let Some(surname) = surname {
                            surnames.extend(targets.iter().map(|target| (*target, surname.to_owned())));
                        }
                        if targets.is_empty() {
                            scene.unread(head, path, surname);
                        }
                    }
                    "library" => file.library = name_of(found.get(position + 1)).map(str::to_owned),
                    "event" => {
                        if let Some(name) = name_of(found.get(position + 1)) {
                            scene.events.insert(name.to_owned());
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
                        let rest = found.iter().skip(position + 1).take_while(|next| next.kind != Kind::Line);
                        scene.doubtful.extend(rest.filter_map(|next| name_of(Some(next))).map(str::to_owned));
                    }
                    _ => {}
                }
            }
        }
        scene.join(&read, &surnames);
        scene
    }

    /// An `import` or `include` of `path`, which leads to no file of the rule.
    fn unread(&mut self, head: &str, path: &str, surname: Option<&str>) {
        if path == "ui" {
            // The library the engine carries.
            self.doubtful.extend(["ui", "Ui"].map(str::to_owned));
            self.doubtful.extend(surname.map(str::to_owned));
        } else if head == "include" {
            self.is_incomplete = true;
        } else if let Some(surname) = surname {
            self.doubtful.insert(surname.to_owned());
        } else {
            self.has_unread_library = true;
        }
    }

    /// Adds the names of each file, plain, under its library and under its surnames.
    fn join(&mut self, read: &[FileNames], surnames: &[(usize, String)]) {
        for (number, file) in read.iter().enumerate() {
            let own = surnames.iter().filter(|(target, _)| *target == number).map(|(_, surname)| surname);
            let owners: Vec<&String> = file.library.iter().chain(own).collect();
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

    /// Whether `name` is declared, or may be: the engine or a file that is not read may make it.
    pub(super) fn may_declare(&self, name: &str) -> bool {
        if !self.has_scene || self.is_incomplete || self.declared.contains(name) || made_by_engine(name) {
            return true;
        }
        if self.templates.iter().any(|template| can_make(template, name)) {
            return true;
        }
        let Some((prefix, rest)) = name.split_once('.') else { return false };
        self.doubtful.contains(prefix)
            || (self.scenes.contains(prefix) && self.may_declare(rest))
            || (self.models.contains(prefix)
                && (matches!(rest, "count" | "total") || rest.starts_with(|letter: char| letter.is_ascii_digit())))
            || (self.has_unread_library && !self.prefixes.contains(prefix))
    }

    /// Whether `name` is declared as an event, and never with `->`.
    pub(super) fn is_unsent(&self, name: &str) -> bool {
        self.events.contains(name) && !self.sent.contains(name)
    }
}
