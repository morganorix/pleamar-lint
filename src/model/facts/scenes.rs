//! What the `.plm` files say: the components, the names each of them can read, who calls whom and
//! which files join them. Read by `captured-name` and by the map of `--structure`.

use crate::core::path::extension;
use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token, is_mark, name_of, written};
use crate::model::ReadFile;
use crate::model::facts::language::CURSORS;
use crate::model::facts::outline::{Sentence, Step, words_of};
use crate::model::facts::said::{Declaring, declaring};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::Arc;

/// The statements whose second word declares a name, which is therefore not a read.
const NAMING: &[&str] = &[
    "arc",
    "body",
    "box",
    "column",
    "ellipse",
    "event",
    "figure",
    "gesture",
    "group",
    "image",
    "input",
    "layer",
    "line",
    "measure",
    "model",
    "particles",
    "path",
    "popup",
    "posture",
    "row",
    "shader",
    "space",
    "spring",
    "surface",
    "terminal",
    "text",
    "window",
    "zone",
];

/// The properties whose values are words of the language.
const WORDED: &[&str] = &["agent", "align", "anchor", "fit", "mode", "role", "shape"];

/// The shapes a `zone` or a `clip` takes, each with or without a name.
pub(in crate::model) const SHAPES: &[&str] = &["arc", "box", "ellipse", "line", "path"];

/// The words after `on` that are not the name of an event (`TRIGGERS` in the engine).
const TRIGGERS: &[&str] = &[
    "away", "blur", "carry", "change", "double", "drag", "drop", "enter", "focus", "hold", "hover", "idle", "key",
    "keyup", "leave", "pinch", "press", "release", "scroll", "still", "submit",
];

/// The buttons that may come between `on press` and its zone.
const BUTTONS: &[&str] = &["back", "forward", "middle", "right"];

/// The statements whose block writes states: `name: value` there is not a property of an element.
pub(in crate::model) const WRITING_BLOCKS: &[&str] = &["every", "gesture", "layer", "on", "posture"];

/// The kinds of values a name can have, which say which reads it can take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) struct Kinds {
    /// A number.
    pub value: bool,
    /// A colour.
    pub colour: bool,
    /// A text.
    pub text: bool,
}

impl Kinds {
    /// Nothing that a bare name reads: a record, a gesture, an event.
    const NONE: Self = Self { value: false, colour: false, text: false };
    const VALUE: Self = Self { value: true, ..Self::NONE };
    const COLOUR: Self = Self { colour: true, ..Self::NONE };
    const TEXT: Self = Self { text: true, ..Self::NONE };
    /// Not known: it can be any of them.
    pub(in crate::model) const ANY: Self = Self { value: true, colour: true, text: true };

    /// The kinds of either.
    pub(in crate::model) fn or(self, other: Self) -> Self {
        Self { value: self.value || other.value, colour: self.colour || other.colour, text: self.text || other.text }
    }
}

/// What a name holds, as far as its own file says.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) enum Holds {
    /// What is written says it.
    Known(Kinds),
    /// The same as this name, written outside every component.
    Global(String),
    /// The same as this parameter without a type: whatever the calls give it.
    Parameter(Body, String),
}

/// Something that is drawn: a component, or what a file writes outside its components.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) struct Body {
    /// The component; `None` for what is written outside them.
    pub component: Option<String>,
    /// The file that writes it.
    pub file: usize,
}

/// A name that the components called from a body can read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::model) struct Binder {
    pub name: String,
    pub is_property: bool,
    pub body: Body,
    pub line: usize,
    pub holds: Holds,
}

/// Where a name is read.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::model) struct Place {
    /// In the hole of a text, or as the text shown.
    pub in_text: bool,
    /// In the default value of a parameter.
    pub in_default: bool,
    /// In the `size:` of the component, which the engine reads after its body.
    pub in_size: bool,
}

/// What the component that reads a name declares itself under it.
#[derive(Debug, Clone, Copy)]
pub(in crate::model) struct Own {
    /// A `let` or a variable of the component hides the caller's here.
    pub local: bool,
    /// A `prop` of the component, already declared, hides the `prop`s of the callers.
    pub property: bool,
    /// Only for the order of 0.9.0-exp.13: a zone of the component, already declared, or, in a
    /// default value, a parameter written before this one.
    pub nearer: bool,
}

/// A name read inside a component.
#[derive(Debug)]
pub(in crate::model) struct Read {
    pub body: Body,
    pub name: String,
    pub line: usize,
    pub place: Place,
    pub own: Own,
}

/// What a body draws from elsewhere.
#[derive(Debug)]
pub(in crate::model) enum Target {
    /// `Name(…)` or `surname.Name(…)`.
    Component(String),
    /// `include "path.plm"`.
    Part(String),
}

/// What a call gives to a parameter.
#[derive(Debug)]
pub(in crate::model) struct Argument {
    /// The parameter, when the call names it; otherwise its position says it.
    pub name: Option<String>,
    pub holds: Holds,
}

/// A component called or a part included: by which body, and the names visible there.
#[derive(Debug)]
pub(in crate::model) struct Call {
    pub target: Target,
    pub from: Body,
    pub visible: Vec<Binder>,
    pub arguments: Vec<Argument>,
    pub line: usize,
}

/// A parameter of a component.
#[derive(Debug)]
pub(in crate::model) struct Parameter {
    pub name: String,
    pub holds: Holds,
    pub default: Option<Holds>,
}

/// What a component declares.
#[derive(Debug, Default)]
pub(in crate::model) struct Declared {
    pub parameters: Vec<Parameter>,
    pub lets: BTreeSet<String>,
    /// Its `prop`s, `pose`s, facts and texts.
    pub properties: BTreeMap<String, Holds>,
    /// It is in a `strict` library: it never reads its caller's names.
    pub is_strict: bool,
    /// The line of its `component`.
    pub line: usize,
    /// Its events, models and the other names it declares without a value, its zones included.
    pub own: BTreeSet<String>,
}

impl Declared {
    /// The parameter called `name`.
    pub(in crate::model) fn parameter(&self, name: &str) -> Option<&Parameter> {
        self.parameters.iter().find(|parameter| parameter.name == name)
    }
}

/// A name written outside every component.
#[derive(Debug)]
pub(in crate::model) struct Global {
    pub holds: Holds,
    pub file: usize,
    pub line: usize,
    /// A `prop`, a `pose`, a `fact` or a text of a library: the other files call it by the library's name.
    pub is_private: bool,
}

/// `import "path" as surname`.
#[derive(Debug)]
pub(in crate::model) struct Import {
    pub path: String,
    pub surname: Option<String>,
}

/// `scene Name` or `part Name`.
#[derive(Debug)]
pub(in crate::model) struct Root {
    pub name: String,
    pub file: usize,
    pub line: usize,
    pub is_part: bool,
}

/// How a file joins another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::model) enum Join {
    /// `import "path" [as surname]`.
    Import(Option<String>),
    /// `import scene "path" as name`, `uses scene "path" as name`.
    Scene,
    /// `include "path"`.
    Include,
}

/// A file joined by another one.
#[derive(Debug)]
pub(in crate::model) struct Link {
    pub file: usize,
    pub line: usize,
    pub path: String,
    pub join: Join,
}

/// `mount "path" Component(…)`.
#[derive(Debug)]
pub(in crate::model) struct Mount {
    pub from: Body,
    pub path: String,
    pub component: String,
    pub line: usize,
}

/// What is called like a component and that no file declares.
#[derive(Debug)]
pub(in crate::model) struct Unknown {
    pub from: Body,
    pub name: String,
    pub line: usize,
}

/// What all the files say.
#[derive(Debug, Default)]
pub(in crate::model) struct Scenes {
    /// The components, under their name then their file: two scenes may use one name.
    pub components: BTreeMap<String, BTreeMap<usize, Declared>>,
    pub globals: BTreeMap<String, Vec<Global>>,
    pub reads: Vec<Read>,
    pub calls: Vec<Call>,
    /// The libraries each file imports.
    pub imports: BTreeMap<usize, Vec<Import>>,
    /// The files that are libraries.
    pub libraries: BTreeSet<usize>,
    /// The name of each file that is a library: its facts and properties live under it.
    pub library_names: BTreeMap<usize, String>,
    pub roots: Vec<Root>,
    pub links: Vec<Link>,
    pub mounts: Vec<Mount>,
    pub unknown: Vec<Unknown>,
    /// The names that hold a state, declared outside every component, each with its file.
    pub state: BTreeSet<(usize, String)>,
    /// The `let`s written outside every component: file, name, and the names their value reads.
    pub lets: Vec<(usize, String, BTreeSet<String>)>,
    /// The names a component reads that none of its `let`s, parameters or variables bind there.
    pub mentions: BTreeSet<(Body, String)>,
}

/// An open block.
enum Block {
    /// A component, with the names that were visible around it.
    Component(Vec<Binder>),
    /// A `repeat` or a `for`: what is declared inside ends with it.
    Turns(usize),
    /// A rule, a layer or a gesture.
    Effects,
    Other,
}

/// The reading of one file.
struct Reader<'scenes, 'tree, 'text> {
    tree: &'tree Tree<'text>,
    scenes: &'scenes mut Scenes,
    file: usize,
    in_library: bool,
    is_strict: bool,
    /// The zones of the component being read.
    zones: BTreeSet<String>,
    /// The position of the parameter whose default value is being read.
    default_of: usize,
    blocks: Vec<Block>,
    /// The component being read.
    component: Option<String>,
    /// The names visible here, besides those that every body sees.
    visible: Vec<Binder>,
}

impl Reader<'_, '_, '_> {
    fn body(&self) -> Body {
        Body { component: self.component.clone(), file: self.file }
    }

    /// What the component being read declares.
    fn declared(&mut self) -> Option<&mut Declared> {
        self.scenes.components.get_mut(self.component.as_ref()?)?.get_mut(&self.file)
    }

    /// What the value written in `range` holds.
    fn holds(&self, mut range: Range<usize>) -> Holds {
        // Calls written in one another are followed without calling itself: a file may nest them by thousands.
        loop {
            // The first words are enough: a name, its `(`, and whether something follows a word alone.
            let head = words_of(self.tree, range.start..range.end.min(range.start + 3));
            let Some(first) = head.first() else { return Holds::Known(Kinds::ANY) };
            // What the call around the value is given, its empty places included.
            let given = || self.tree.items(self.tree.inside_brackets(range.start + 1..range.end));
            let chosen = match &first.kind {
                Kind::Colour(_) => return Holds::Known(Kinds::COLOUR),
                Kind::Text { .. } if head.len() == 1 => return Holds::Known(Kinds::TEXT),
                Kind::Name(name) if is_mark(head.get(1), "(") => match name.as_str() {
                    "rgb" => return Holds::Known(Kinds::COLOUR),
                    // What is mixed says what comes out: numbers or colours.
                    "mix" => given().into_iter().next(),
                    "upper" | "lower" => return Holds::Known(Kinds::TEXT),
                    "if" | "pick" => given().pop(),
                    _ => return Holds::Known(Kinds::VALUE),
                },
                Kind::Name(name) if head.len() == 1 => return self.name_holds(name),
                _ => return Holds::Known(Kinds::VALUE),
            };
            let Some(chosen) = chosen else { return Holds::Known(Kinds::ANY) };
            range = chosen;
        }
    }

    /// What the value `name`, written alone, holds.
    fn name_holds(&self, name: &str) -> Holds {
        if name == "true" || name == "false" {
            Holds::Known(Kinds::VALUE)
        } else if let Some(binder) = self.visible.iter().rfind(|binder| binder.name == name) {
            binder.holds.clone()
        } else if name.contains('.') {
            Holds::Known(Kinds::ANY)
        } else {
            Holds::Global(name.to_owned())
        }
    }

    /// The names read by `value`, in the component being read.
    fn read(&mut self, value: &[Token], place: Place) {
        for (position, token) in value.iter().enumerate() {
            match &token.kind {
                Kind::Text { holes, .. } => {
                    for hole in holes {
                        if let Kind::Name(name) = &hole.kind {
                            self.note(name, hole.line, Place { in_text: true, ..place });
                            self.mention(name);
                        }
                    }
                }
                Kind::Name(name) => {
                    let after = value.get(position + 1);
                    let before = position.checked_sub(1).and_then(|previous| value.get(previous));
                    // A key or a function; `name =` is no read, but it uses the name.
                    let is_key = [":", "("].iter().any(|mark| is_mark(after, mark));
                    if !is_key && !is_mark(before, "~") {
                        self.mention(name);
                        if !is_mark(after, "=") && !name.contains('.') {
                            self.note(name, token.line, place);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Remembers that the component being read uses `name`, unless its first part is a zone or a variable there.
    fn mention(&mut self, name: &str) {
        if self.component.is_none() {
            return;
        }
        let root = root_of(name);
        if !self.zones.contains(root) && !self.visible.iter().any(|binder| binder.name == root) {
            let body = self.body();
            self.scenes.mentions.insert((body, name.to_owned()));
        }
    }

    fn note(&mut self, name: &str, line: usize, place: Place) {
        if self.component.is_none() {
            return;
        }
        let body = self.body();
        let is_parameter = self.declared().is_some_and(|declared| declared.parameter(name).is_some());
        let position = self.default_of;
        let is_earlier_parameter = place.in_default
            && self.declared().is_some_and(|declared| {
                declared.parameters.iter().take(position).any(|parameter| parameter.name == name)
            });
        let nearer = is_earlier_parameter || self.zones.contains(name);
        let own = |is_property: bool| {
            !is_parameter && self.visible.iter().any(|binder| binder.name == name && binder.is_property == is_property)
        };
        let own = Own { local: own(false), property: own(true), nearer };
        self.scenes.reads.push(Read { body, name: name.to_owned(), line, place, own });
    }

    fn declare(&mut self, name: &str, holds: Holds, is_property: bool, line: usize) {
        if let Some(declared) = self.declared() {
            if is_property {
                declared.properties.insert(name.to_owned(), holds.clone());
            } else {
                declared.lets.insert(name.to_owned());
            }
        } else if !self.blocks.iter().any(|block| matches!(block, Block::Turns(_))) {
            let global = Global { holds, file: self.file, line, is_private: self.in_library && is_property };
            self.scenes.globals.entry(name.to_owned()).or_default().push(global);
            return;
        }
        let body = self.body();
        self.visible.push(Binder { name: name.to_owned(), is_property, body, line, holds });
    }

    /// `component Name(a, b: number = 2)`: opens it and declares its parameters.
    fn open_component(&mut self, sentence: &Sentence) -> Block {
        let statement = sentence.words.as_slice();
        let around = std::mem::take(&mut self.visible);
        self.zones.clear();
        let Some(name) = name_of(statement.get(1)) else { return Block::Component(around) };
        self.component = Some(name.to_owned());
        let listed = (sentence.range.start + 2).min(sentence.range.end)..sentence.range.end;
        let parameters = self.tree.items(self.tree.inside_brackets(listed));
        let mut declared = Vec::new();
        for range in &parameters {
            let parameter = words_of(self.tree, range.clone());
            let Some(own) = name_of(parameter.first()) else { continue };
            let typed = is_mark(parameter.get(1), ":").then(|| name_of(parameter.get(2))).flatten();
            let holds = match typed {
                None => Holds::Parameter(self.body(), own.to_owned()),
                Some("number" | "bool") => Holds::Known(Kinds::VALUE),
                Some("color") => Holds::Known(Kinds::COLOUR),
                Some("text") => Holds::Known(Kinds::TEXT),
                // A spring, a gesture, an event, an image or a record: reading it as a value is an error.
                Some(_) => Holds::Known(Kinds::NONE),
            };
            let default = default_of(self.tree, range.clone()).map(|value| self.holds(value));
            declared.push(Parameter { name: own.to_owned(), holds, default });
        }
        let line = statement.first().map_or(0, |token| token.line);
        for (parameter, range) in declared.iter().zip(&parameters) {
            self.visible.push(Binder {
                name: parameter.name.clone(),
                is_property: false,
                body: self.body(),
                line: self.tree.words.get(range.start).filter(|_| !range.is_empty()).map_or(line, |word| word.line),
                holds: parameter.holds.clone(),
            });
        }
        let is_strict = self.is_strict;
        if let Some(component) = self.declared() {
            component.line = line;
            component.parameters = declared;
            component.is_strict = is_strict;
        }
        for (position, parameter) in parameters.into_iter().enumerate() {
            if let Some(value) = default_of(self.tree, parameter) {
                self.default_of = position;
                self.read(&words_of(self.tree, value), Place { in_default: true, ..Place::default() });
            }
        }
        Block::Component(around)
    }

    /// `let n = …`, `prop n = …`, `fact n: number = …`, `text n = …`: the value is read before the name exists.
    fn declaration(&mut self, sentence: &Sentence) {
        let statement = sentence.words.as_slice();
        let Some(name) = name_of(statement.get(1)) else { return };
        let head = name_of(statement.first()).unwrap_or_default();
        let end = sentence.range.end;
        let written = default_of(self.tree, sentence.range.clone()).unwrap_or(end..end);
        let value = words_of(self.tree, written.clone());
        let holds = match self.holds(written) {
            _ if head == "text" => Holds::Known(Kinds::TEXT),
            // The name of one of the values of a fact, or of a field.
            Holds::Known(Kinds::ANY) => Holds::Known(Kinds::VALUE),
            Holds::Global(_) if head != "let" => Holds::Known(Kinds::VALUE),
            holds => holds,
        };
        self.read(&value, Place::default());
        let line = statement.first().map_or(0, |token| token.line);
        self.declare(name, holds, head != "let", line);
    }

    /// `Name(a, n: b) …` or `include "path.plm" …`, with the names visible here.
    fn call(&mut self, target: Target, sentence: &Sentence) {
        let statement = sentence.words.as_slice();
        let mut arguments = Vec::new();
        if matches!(target, Target::Component(_)) && is_mark(statement.get(1), "(") {
            for argument in self.tree.arguments(sentence.range.clone()).each {
                let words = words_of(self.tree, argument.clone());
                let name = is_mark(words.get(1), ":").then(|| name_of(words.first())).flatten();
                let value = if name.is_some() { argument.start + 2..argument.end } else { argument };
                if !value.is_empty() {
                    arguments.push(Argument { name: name.map(str::to_owned), holds: self.holds(value) });
                }
            }
        }
        let line = statement.first().map_or(0, |token| token.line);
        let call = Call { target, from: self.body(), visible: self.visible.clone(), arguments, line };
        self.scenes.calls.push(call);
    }

    /// `box name …`, `zone box name …`, `clip inset 2 box name …`, `Name(…)`: all but the words and the name.
    fn read_element(&mut self, head: &str, statement: &[Token]) {
        if head == "text"
            && let Some(name) = name_of(statement.get(1))
            && statement.len() == 2
        {
            // `text name { … }` shows the text called `name`.
            let line = statement.first().map_or(0, |token| token.line);
            self.note(name, line, Place { in_text: true, ..Place::default() });
        }
        let is_shape = |token: &Token| name_of(Some(token)).is_some_and(|name| SHAPES.contains(&name));
        let shape = matches!(head, "zone" | "clip").then(|| statement.iter().position(is_shape)).flatten();
        if let Some(shape) = shape {
            self.read(statement.get(2..shape).unwrap_or_default(), Place::default());
        }
        if head == "zone"
            && let Some(name) = shape.and_then(|shape| name_of(statement.get(shape + 1)))
        {
            if self.component.is_some() {
                self.zones.insert(name.to_owned());
            }
            self.state(name);
        }
        let word = shape.unwrap_or(0);
        let named = name_of(statement.get(word)).is_some_and(|name| NAMING.contains(&name))
            && name_of(statement.get(word + 1)).is_some()
            && !is_mark(statement.get(word + 2), "(");
        let from = match name_of(statement.get(word)) {
            // `gesture name class`, `posture name while …`: a name, then a word.
            Some("gesture" | "posture") => word + 3,
            None => word,
            Some(_) if named => word + 2,
            Some(_) => word + 1,
        };
        self.read(statement.get(from..).unwrap_or_default(), Place::default());
    }

    /// `import "path.plm" as surname`. A whole scene brought in (`import scene`) keeps its names to itself.
    fn import(&mut self, statement: &[Token]) {
        if name_of(statement.get(1)) == Some("scene") {
            self.link(statement, 2, Join::Scene);
        }
        let Some(path) = written(statement.get(1)) else { return };
        let surname = (name_of(statement.get(2)) == Some("as")).then(|| name_of(statement.get(3))).flatten();
        self.link(statement, 1, Join::Import(surname.map(str::to_owned)));
        let import = Import { path: path.to_owned(), surname: surname.map(str::to_owned) };
        self.scenes.imports.entry(self.file).or_default().push(import);
    }

    /// Notes that this file joins the one whose path is written at `position` of `statement`.
    fn link(&mut self, statement: &[Token], position: usize, join: Join) {
        let Some(path) = written(statement.get(position)) else { return };
        let line = statement.first().map_or(0, |token| token.line);
        self.scenes.links.push(Link { file: self.file, line, path: path.to_owned(), join });
    }

    /// `name` holds a state: of the component being read, else of the file.
    fn state(&mut self, name: &str) {
        if let Some(declared) = self.declared() {
            declared.own.insert(name.to_owned());
        } else if self.component.is_none() && !self.blocks.iter().any(|block| matches!(block, Block::Turns(_))) {
            self.scenes.state.insert((self.file, name.to_owned()));
        }
    }

    /// The names a statement declares that hold a state, and the value of a `let` outside components.
    fn note_state(&mut self, head: &str, sentence: &Sentence) {
        let statement = sentence.words.as_slice();
        let second = name_of(statement.get(1));
        let declared = match declaring(head) {
            Some(Declaring::Written | Declaring::List | Declaring::Scene) => second,
            Some(Declaring::Assigned) => second.filter(|_| is_mark(statement.get(2), "=")),
            Some(Declaring::Owner) => {
                let surname = statement.iter().rposition(|token| name_of(Some(token)) == Some("as"));
                surname
                    .and_then(|position| name_of(statement.get(position + 1)))
                    .or_else(|| second.filter(|_| head != "mount"))
            }
            None => None,
        };
        if let Some(name) = declared {
            self.state(name);
        }
        if head == "let"
            && self.component.is_none()
            && let (Some(name), Some(value)) = (second, default_of(self.tree, sentence.range.clone()))
        {
            self.scenes.lets.push((self.file, name.to_owned(), names_in(&words_of(self.tree, value))));
        }
    }

    /// The names a rule uses without reading them: the event it listens to or emits, its zone.
    fn note_rule(&mut self, head: &str, statement: &[Token]) {
        let second = name_of(statement.get(1));
        let used = match (head, second) {
            ("emit", _) => second,
            ("on", Some(word)) if !TRIGGERS.contains(&word) => second,
            // Without a zone, `on double` listens to an event of that name.
            ("on", Some("double")) if statement.len() == 2 => second,
            ("on", Some("change" | "still" | "idle" | "key" | "keyup")) => None,
            ("on", Some(_)) => {
                name_of(statement.get(2)).filter(|word| !BUTTONS.contains(word)).or_else(|| name_of(statement.get(3)))
            }
            _ => None,
        };
        if let Some(name) = used {
            self.mention(name);
        }
    }

    /// `name = value`, `name += value`, `name[i] = value`, and in a rule `name: value`, write `name`.
    fn note_write(&mut self, head: &str, statement: &[Token]) {
        let second = statement.get(1);
        let compound = ["+", "-", "*", "/"].iter().any(|mark| is_mark(second, mark)) && is_mark(statement.get(2), "=");
        let assigned = compound || is_mark(second, "=") || is_mark(second, "[");
        let in_effects = self.blocks.iter().any(|block| matches!(block, Block::Effects));
        if assigned || (in_effects && is_mark(second, ":")) {
            self.mention(head);
        }
    }

    /// Each `"path.plm" Component` of a `mount`, on its own line or in the list of a value mount.
    fn note_mounts(&mut self, head: &str, statement: &[Token]) {
        if matches!(head, "import" | "include" | "uses") {
            return;
        }
        for pair in statement.windows(2) {
            let (Some(path), Some(component)) = (written(pair.first()), name_of(pair.get(1))) else { continue };
            if extension(path) == Some("plm") {
                let line = pair.first().map_or(0, |token| token.line);
                let mount = Mount { from: self.body(), path: path.to_owned(), component: component.to_owned(), line };
                self.scenes.mounts.push(mount);
            }
        }
    }

    /// The innermost open block is closed.
    fn close(&mut self) {
        match self.blocks.pop() {
            Some(Block::Component(around)) => {
                self.component = None;
                self.visible = around;
            }
            Some(Block::Turns(length)) => self.visible.truncate(length),
            Some(Block::Effects | Block::Other) | None => {}
        }
    }

    fn statement(&mut self, sentence: &Sentence) {
        let statement = sentence.words.as_slice();
        let head = name_of(statement.first()).unwrap_or_default();
        let property = is_mark(statement.get(1), ":");
        let mut block = Block::Other;
        if !property {
            self.note_state(head, sentence);
            self.note_mounts(head, statement);
            self.note_rule(head, statement);
        }
        self.note_write(head, statement);
        match head {
            "component" if !property => block = self.open_component(sentence),
            "library" if !property => {
                self.in_library = true;
                self.is_strict = name_of(statement.get(2)) == Some("strict");
                self.scenes.libraries.insert(self.file);
                if let Some(name) = name_of(statement.get(1)) {
                    self.scenes.library_names.insert(self.file, name.to_owned());
                }
            }
            "import" if !property => self.import(statement),
            "scene" | "part" if !property => {
                if let Some(name) = name_of(statement.get(1)) {
                    let line = statement.first().map_or(0, |token| token.line);
                    let root = Root { name: name.to_owned(), file: self.file, line, is_part: head == "part" };
                    self.scenes.roots.push(root);
                }
            }
            "uses" if !property => {
                if name_of(statement.get(1)) == Some("scene") {
                    self.link(statement, 2, Join::Scene);
                }
            }
            "let" | "prop" | "pose" | "fact" if !property => self.declaration(sentence),
            "text" if is_mark(statement.get(2), "=") => self.declaration(sentence),
            "include" if written(statement.get(1)).is_some() => {
                let path = written(statement.get(1)).unwrap_or_default().to_owned();
                self.link(statement, 1, Join::Include);
                self.call(Target::Part(path), sentence);
                self.read(statement.get(2..).unwrap_or_default(), Place::default());
            }
            "repeat" | "for" if !property => {
                self.read(statement.get(3..).unwrap_or_default(), Place::default());
                block = Block::Turns(self.visible.len());
                if let Some(variable) = name_of(statement.get(1)) {
                    let line = statement.first().map_or(0, |token| token.line);
                    // The variable of a `for` is a record: its bare name is never a value.
                    let kinds = if head == "for" { Kinds::NONE } else { Kinds::VALUE };
                    self.blocks.push(block);
                    self.declare(variable, Holds::Known(kinds), false, line);
                    block = self.blocks.pop().unwrap_or(Block::Other);
                }
            }
            "on" | "emit" if !property => {
                // `on change expression` and `on still expression for 1s` read values; the others name a zone, a key…
                let from = if head == "emit" || matches!(name_of(statement.get(1)), Some("change" | "still")) {
                    Some(2)
                } else {
                    statement.iter().position(|token| name_of(Some(token)) == Some("while"))
                };
                self.read(from.and_then(|from| statement.get(from..)).unwrap_or_default(), Place::default());
            }
            _ if property && WORDED.contains(&head) => {}
            "cursor" if property => {
                let is_cursor = |token: &Token| name_of(Some(token)).is_some_and(|name| CURSORS.contains(&name));
                let value: Vec<Token> = statement.iter().filter(|token| !is_cursor(token)).cloned().collect();
                self.read(&value, Place::default());
            }
            _ if property => {
                let in_size = head == "size" && matches!(self.blocks.last(), Some(Block::Component(_)));
                self.read(statement, Place { in_size, ..Place::default() });
            }
            _ => {
                let component = head.rsplit('.').next().unwrap_or_default();
                if self.scenes.components.contains_key(component) {
                    self.call(Target::Component(head.to_owned()), sentence);
                } else if component.starts_with(char::is_uppercase)
                    && (statement.len() == 1 || is_mark(statement.get(1), "("))
                {
                    let line = statement.first().map_or(0, |token| token.line);
                    self.scenes.unknown.push(Unknown { from: self.body(), name: head.to_owned(), line });
                }
                self.read_element(head, statement);
            }
        }
        if !property && WRITING_BLOCKS.contains(&head) {
            block = Block::Effects;
        }
        if sentence.opens {
            self.blocks.push(block);
        }
    }
}

impl Scenes {
    /// The component that `name`, called in `file`, means and the files that declare it there. Under
    /// a surname, those among `surnamed`; else the file itself; else those of the first of `others`
    /// that has one.
    pub(in crate::model) fn declaring_of<'name>(
        &self,
        name: &'name str,
        file: usize,
        surnamed: impl FnOnce(&str) -> BTreeSet<usize>,
        others: &[&BTreeSet<usize>],
    ) -> (&'name str, Vec<usize>) {
        let among = |component: &str, files: &BTreeSet<usize>| -> Vec<usize> {
            let declaring = self.components.get(component);
            declaring.map_or_else(Vec::new, |found| found.keys().copied().filter(|file| files.contains(file)).collect())
        };
        if let Some((surname, component)) = name.split_once('.') {
            return (component, among(component, &surnamed(surname)));
        }
        let own = BTreeSet::from([file]);
        let sets = std::iter::once(&own).chain(others.iter().copied());
        (name, sets.map(|files| among(name, files)).find(|found| !found.is_empty()).unwrap_or_default())
    }
}

/// The first part of the dotted `name`.
pub(in crate::model) fn root_of(name: &str) -> &str {
    name.split_once('.').map_or(name, |(root, _)| root)
}

/// Every name read by `value`, those in the holes of its texts included.
pub(in crate::model) fn names_in(value: &[Token]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for token in value {
        let inner = match &token.kind {
            Kind::Text { holes, .. } => holes.as_slice(),
            _ => std::slice::from_ref(token),
        };
        found.extend(inner.iter().filter_map(|one| name_of(Some(one))).map(str::to_owned));
    }
    found
}

/// What follows the `=` written in `range`.
fn default_of(tree: &Tree<'_>, range: Range<usize>) -> Option<Range<usize>> {
    let equals = tree.mark_in(range.clone(), "=")?;
    Some(equals + 1..range.end)
}

/// What `files` declare, read and call.
pub(in crate::model) fn read_scenes(files: &[Arc<ReadFile<'_>>]) -> Scenes {
    let mut scenes = Scenes::default();
    // The names of the components first: a call may be written before its component.
    for (number, file) in files.iter().enumerate() {
        for step in file.outline() {
            let Step::Written(sentence) = step else { continue };
            for pair in sentence.words.windows(2) {
                if let [first, second] = pair
                    && name_of(Some(first)) == Some("component")
                    && let Some(name) = name_of(Some(second))
                {
                    scenes.components.entry(name.to_owned()).or_default().entry(number).or_default();
                }
            }
        }
    }
    for (file, read) in files.iter().enumerate() {
        let mut reader = Reader {
            tree: read.scene(),
            scenes: &mut scenes,
            file,
            in_library: false,
            is_strict: false,
            zones: BTreeSet::new(),
            default_of: 0,
            blocks: Vec::new(),
            component: None,
            visible: Vec::new(),
        };
        for step in read.outline() {
            match step {
                Step::Written(sentence) => reader.statement(sentence),
                Step::Closed(_) => reader.close(),
            }
        }
    }
    scenes
}
