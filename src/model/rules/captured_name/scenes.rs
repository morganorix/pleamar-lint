//! What the `.plm` files say: the components, the names each of them can read, and who calls whom.

use crate::core::plm::{Kind, Token, tokens};
use crate::model::rule::Source;
use std::collections::{BTreeMap, BTreeSet};

/// The statements whose second word declares a name, which is therefore not a read.
const NAMING: &[&str] = &[
    "arc",
    "body",
    "box",
    "column",
    "ellipse",
    "event",
    "figure",
    "group",
    "image",
    "input",
    "line",
    "measure",
    "model",
    "particles",
    "path",
    "popup",
    "row",
    "shader",
    "space",
    "spring",
    "surface",
    "text",
    "zone",
];

/// The properties whose values are words of the language.
const WORDED: &[&str] = &["align", "anchor"];

/// The names of cursors, which a `cursor:` reads before any other name.
const CURSORS: &[&str] = &[
    "default",
    "pointer",
    "text",
    "grab",
    "grabbing",
    "ew_resize",
    "ns_resize",
    "nwse_resize",
    "nesw_resize",
    "move",
    "not_allowed",
    "crosshair",
    "context_menu",
    "help",
    "progress",
    "wait",
    "cell",
    "vertical_text",
    "alias",
    "copy",
    "no_drop",
    "e_resize",
    "n_resize",
    "ne_resize",
    "nw_resize",
    "s_resize",
    "se_resize",
    "sw_resize",
    "w_resize",
    "col_resize",
    "row_resize",
    "all_scroll",
    "zoom_in",
    "zoom_out",
    "dnd_ask",
    "all_resize",
];

/// The shapes a `zone` or a `clip` takes, each with or without a name.
const SHAPES: &[&str] = &["arc", "box", "ellipse", "line", "path"];

/// The kinds of values a name can have, which say which reads it can take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Kinds {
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
    pub(super) const ANY: Self = Self { value: true, colour: true, text: true };

    /// The kinds of either.
    pub(super) fn or(self, other: Self) -> Self {
        Self { value: self.value || other.value, colour: self.colour || other.colour, text: self.text || other.text }
    }
}

/// What a name holds, as far as its own file says.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Holds {
    /// What is written says it.
    Known(Kinds),
    /// The same as this name, written outside every component.
    Global(String),
    /// The same as this parameter without a type: whatever the calls give it.
    Parameter(Body, String),
}

/// Something that is drawn: a component, or what a file writes outside its components.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Body {
    /// The component; `None` for what is written outside them.
    pub component: Option<String>,
    /// The file that writes it.
    pub file: usize,
}

/// A name that the components called from a body can read.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Binder {
    pub name: String,
    pub is_property: bool,
    pub body: Body,
    pub line: usize,
    pub holds: Holds,
}

/// Where a name is read.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Place {
    /// In the hole of a text, or as the text shown.
    pub in_text: bool,
    /// In the default value of a parameter.
    pub in_default: bool,
    /// In the `size:` of the component, which the engine reads after its body.
    pub in_size: bool,
}

/// What the component that reads a name declares itself under it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Own {
    /// A `let` or a variable of the component hides the caller's here.
    pub local: bool,
    /// A `prop` of the component, already declared, hides the `prop`s of the callers.
    pub property: bool,
}

/// A name read inside a component.
#[derive(Debug)]
pub(super) struct Read {
    pub body: Body,
    pub name: String,
    pub line: usize,
    pub place: Place,
    pub own: Own,
}

/// What a body draws from elsewhere.
#[derive(Debug)]
pub(super) enum Target {
    /// `Name(…)` or `surname.Name(…)`.
    Component(String),
    /// `include "path.plm"`.
    Part(String),
}

/// What a call gives to a parameter.
#[derive(Debug)]
pub(super) struct Argument {
    /// The parameter, when the call names it; otherwise its position says it.
    pub name: Option<String>,
    pub holds: Holds,
}

/// A component called or a part included: by which body, and the names visible there.
#[derive(Debug)]
pub(super) struct Call {
    pub target: Target,
    pub from: Body,
    pub visible: Vec<Binder>,
    pub arguments: Vec<Argument>,
}

/// A parameter of a component.
#[derive(Debug)]
pub(super) struct Parameter {
    pub name: String,
    pub holds: Holds,
    pub default: Option<Holds>,
}

/// What a component declares.
#[derive(Debug, Default)]
pub(super) struct Declared {
    pub parameters: Vec<Parameter>,
    pub lets: BTreeSet<String>,
    /// Its `prop`s and its texts.
    pub properties: BTreeMap<String, Holds>,
}

impl Declared {
    /// The parameter called `name`.
    pub(super) fn parameter(&self, name: &str) -> Option<&Parameter> {
        self.parameters.iter().find(|parameter| parameter.name == name)
    }
}

/// A name written outside every component.
#[derive(Debug)]
pub(super) struct Global {
    pub holds: Holds,
    pub file: usize,
    /// A `prop`, a `fact` or a text of a library: the other files call it by the library's name.
    pub is_private: bool,
}

/// `import "path" as surname`.
#[derive(Debug)]
pub(super) struct Import {
    pub path: String,
    pub surname: Option<String>,
}

/// What all the files say.
#[derive(Debug, Default)]
pub(super) struct Scenes {
    /// The components, under their name then their file: two scenes may use one name.
    pub components: BTreeMap<String, BTreeMap<usize, Declared>>,
    pub globals: BTreeMap<String, Vec<Global>>,
    pub reads: Vec<Read>,
    pub calls: Vec<Call>,
    /// The libraries each file imports.
    pub imports: BTreeMap<usize, Vec<Import>>,
}

/// An open block.
enum Block {
    /// A component, with the names that were visible around it.
    Component(Vec<Binder>),
    /// A `repeat` or a `for`: what is declared inside ends with it.
    Turns(usize),
    Other,
}

/// The reading of one file.
struct Reader<'scenes> {
    scenes: &'scenes mut Scenes,
    file: usize,
    in_library: bool,
    blocks: Vec<Block>,
    /// The component being read.
    component: Option<String>,
    /// The names visible here, besides those that every body sees.
    visible: Vec<Binder>,
}

fn name_of(token: Option<&Token>) -> Option<&str> {
    match token.map(|found| &found.kind) {
        Some(Kind::Name(name)) => Some(name),
        _ => None,
    }
}

fn is_mark(token: Option<&Token>, mark: &str) -> bool {
    matches!(token.map(|found| &found.kind), Some(Kind::Mark(found)) if *found == mark)
}

/// What is written between the quotes of `token`.
fn written(token: Option<&Token>) -> Option<&str> {
    match token.map(|found| &found.kind) {
        Some(Kind::Text { written, .. }) => Some(written),
        _ => None,
    }
}

/// The parts of `list` between its commas, not those inside brackets.
fn between_commas(list: &[Token]) -> Vec<&[Token]> {
    let mut depth = 0_usize;
    list.split(|token| {
        match token.kind {
            Kind::Mark("(" | "[") => depth += 1,
            Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0 && token.kind == Kind::Mark(",")
    })
    .collect()
}

/// What is between the bracket that starts `list` and the one that closes it.
fn bracketed(list: &[Token]) -> &[Token] {
    let mut depth = 0_usize;
    let closing = list.iter().position(|token| {
        match token.kind {
            Kind::Mark("(" | "[") => depth += 1,
            Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
            _ => {}
        }
        depth == 0
    });
    list.get(1..closing.unwrap_or(list.len())).unwrap_or_default()
}

/// The statements of `all`, each with the mark that ends it: `{`, `}`, or nothing (`;`, a line).
fn statements(all: &[Token]) -> Vec<(Vec<Token>, Option<&'static str>)> {
    let mut found = Vec::new();
    let mut current: Vec<Token> = Vec::new();
    let mut depth = 0_usize;
    for (position, token) in all.iter().enumerate() {
        match &token.kind {
            Kind::Mark(mark @ ("{" | "}")) if depth == 0 => {
                found.push((std::mem::take(&mut current), Some(*mark)));
            }
            Kind::Mark(";") if depth == 0 => found.push((std::mem::take(&mut current), None)),
            Kind::Line => {
                let next = all.iter().skip(position + 1).find(|later| later.kind != Kind::Line);
                let goes_on = |mark: &Kind| matches!(mark, Kind::Mark(mark) if !matches!(*mark, ")" | "]" | "{" | "}" | ";" | "~"));
                let open = current.last().is_some_and(|last| goes_on(&last.kind))
                    || next.is_some_and(|later| goes_on(&later.kind) || later.kind == Kind::Mark("{"));
                if depth == 0 && !open {
                    found.push((std::mem::take(&mut current), None));
                }
            }
            kind => {
                match kind {
                    Kind::Mark("(" | "[") => depth += 1,
                    Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
                    _ => {}
                }
                current.push(token.clone());
            }
        }
    }
    found.push((current, None));
    found
}

impl Reader<'_> {
    fn body(&self) -> Body {
        Body { component: self.component.clone(), file: self.file }
    }

    /// What the component being read declares.
    fn declared(&mut self) -> Option<&mut Declared> {
        self.scenes.components.get_mut(self.component.as_ref()?)?.get_mut(&self.file)
    }

    /// What `value` holds.
    fn holds(&self, value: &[Token]) -> Holds {
        let Some(first) = value.first() else { return Holds::Known(Kinds::ANY) };
        match &first.kind {
            Kind::Colour => Holds::Known(Kinds::COLOUR),
            Kind::Text { .. } if value.len() == 1 => Holds::Known(Kinds::TEXT),
            Kind::Name(name) if is_mark(value.get(1), "(") => match name.as_str() {
                "mix" | "rgb" => Holds::Known(Kinds::COLOUR),
                "upper" | "lower" => Holds::Known(Kinds::TEXT),
                "if" | "pick" => {
                    let chosen = between_commas(bracketed(value.get(1..).unwrap_or_default()));
                    self.holds(chosen.last().copied().unwrap_or_default())
                }
                _ => Holds::Known(Kinds::VALUE),
            },
            Kind::Name(name) if value.len() == 1 => {
                if name == "true" || name == "false" {
                    Holds::Known(Kinds::VALUE)
                } else if let Some(binder) = self.visible.iter().rfind(|binder| binder.name == *name) {
                    binder.holds.clone()
                } else if name.contains('.') {
                    Holds::Known(Kinds::ANY)
                } else {
                    Holds::Global(name.clone())
                }
            }
            _ => Holds::Known(Kinds::VALUE),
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
                        }
                    }
                }
                Kind::Name(name) => {
                    let after = value.get(position + 1);
                    let before = position.checked_sub(1).and_then(|previous| value.get(previous));
                    let written = [":", "(", "="].iter().any(|mark| is_mark(after, mark));
                    if !written && !is_mark(before, "~") && !name.contains('.') {
                        self.note(name, token.line, place);
                    }
                }
                _ => {}
            }
        }
    }

    fn note(&mut self, name: &str, line: usize, place: Place) {
        if self.component.is_none() {
            return;
        }
        let body = self.body();
        let is_parameter = self.declared().is_some_and(|declared| declared.parameter(name).is_some());
        let own = |is_property: bool| {
            !is_parameter && self.visible.iter().any(|binder| binder.name == name && binder.is_property == is_property)
        };
        let own = Own { local: own(false), property: own(true) };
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
            let global = Global { holds, file: self.file, is_private: self.in_library && is_property };
            self.scenes.globals.entry(name.to_owned()).or_default().push(global);
            return;
        }
        let body = self.body();
        self.visible.push(Binder { name: name.to_owned(), is_property, body, line, holds });
    }

    /// `component Name(a, b: number = 2)`: opens it and declares its parameters.
    fn open_component(&mut self, statement: &[Token]) -> Block {
        let around = std::mem::take(&mut self.visible);
        let Some(name) = name_of(statement.get(1)) else { return Block::Component(around) };
        self.component = Some(name.to_owned());
        let parameters = between_commas(bracketed(statement.get(2..).unwrap_or_default()));
        let mut declared = Vec::new();
        for parameter in &parameters {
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
            declared.push(Parameter {
                name: own.to_owned(),
                holds,
                default: default_of(parameter).map(|value| self.holds(value)),
            });
        }
        let line = statement.first().map_or(0, |token| token.line);
        for (parameter, tokens) in declared.iter().zip(&parameters) {
            self.visible.push(Binder {
                name: parameter.name.clone(),
                is_property: false,
                body: self.body(),
                line: tokens.first().map_or(line, |token| token.line),
                holds: parameter.holds.clone(),
            });
        }
        if let Some(component) = self.declared() {
            component.parameters = declared;
        }
        for value in parameters.into_iter().filter_map(default_of) {
            self.read(value, Place { in_default: true, ..Place::default() });
        }
        Block::Component(around)
    }

    /// `let n = …`, `prop n = …`, `fact n: number = …`, `text n = …`: the value is read before the name exists.
    fn declaration(&mut self, statement: &[Token]) {
        let Some(name) = name_of(statement.get(1)) else { return };
        let head = name_of(statement.first()).unwrap_or_default();
        let value = default_of(statement).unwrap_or_default();
        let holds = match self.holds(value) {
            _ if head == "text" => Holds::Known(Kinds::TEXT),
            // The name of one of the values of a fact, or of a field.
            Holds::Known(Kinds::ANY) => Holds::Known(Kinds::VALUE),
            Holds::Global(_) if head != "let" => Holds::Known(Kinds::VALUE),
            holds => holds,
        };
        self.read(value, Place::default());
        let line = statement.first().map_or(0, |token| token.line);
        self.declare(name, holds, head != "let", line);
    }

    /// `Name(a, n: b) …` or `include "path.plm" …`, with the names visible here.
    fn call(&mut self, target: Target, statement: &[Token]) {
        let mut arguments = Vec::new();
        if matches!(target, Target::Component(_)) && is_mark(statement.get(1), "(") {
            for argument in between_commas(bracketed(statement.get(1..).unwrap_or_default())) {
                let name = is_mark(argument.get(1), ":").then(|| name_of(argument.first())).flatten();
                let value = if name.is_some() { argument.get(2..).unwrap_or_default() } else { argument };
                if !value.is_empty() {
                    arguments.push(Argument { name: name.map(str::to_owned), holds: self.holds(value) });
                }
            }
        }
        let call = Call { target, from: self.body(), visible: self.visible.clone(), arguments };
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
        let word = shape.unwrap_or(0);
        let named = name_of(statement.get(word)).is_some_and(|name| NAMING.contains(&name))
            && name_of(statement.get(word + 1)).is_some()
            && !is_mark(statement.get(word + 2), "(");
        let from = match name_of(statement.get(word)) {
            None => word,
            Some(_) if named => word + 2,
            Some(_) => word + 1,
        };
        self.read(statement.get(from..).unwrap_or_default(), Place::default());
    }

    /// `import "path.plm" as surname`. A whole scene brought in (`import scene`) keeps its names to itself.
    fn import(&mut self, statement: &[Token]) {
        let Some(path) = written(statement.get(1)) else { return };
        let surname = (name_of(statement.get(2)) == Some("as")).then(|| name_of(statement.get(3))).flatten();
        let import = Import { path: path.to_owned(), surname: surname.map(str::to_owned) };
        self.scenes.imports.entry(self.file).or_default().push(import);
    }

    fn statement(&mut self, statement: &[Token], ends: Option<&str>) {
        let head = name_of(statement.first()).unwrap_or_default();
        let property = is_mark(statement.get(1), ":");
        let mut block = Block::Other;
        match head {
            "component" if !property => block = self.open_component(statement),
            "library" if !property => self.in_library = true,
            "import" if !property => self.import(statement),
            "scene" | "uses" | "part" if !property => {}
            "let" | "prop" | "fact" if !property => self.declaration(statement),
            "text" if is_mark(statement.get(2), "=") => self.declaration(statement),
            "include" if written(statement.get(1)).is_some() => {
                let path = written(statement.get(1)).unwrap_or_default().to_owned();
                self.call(Target::Part(path), statement);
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
                    self.call(Target::Component(head.to_owned()), statement);
                }
                self.read_element(head, statement);
            }
        }
        match ends {
            Some("{") => self.blocks.push(block),
            Some("}") => match self.blocks.pop() {
                Some(Block::Component(around)) => {
                    self.component = None;
                    self.visible = around;
                }
                Some(Block::Turns(length)) => self.visible.truncate(length),
                Some(Block::Other) | None => {}
            },
            _ => {}
        }
    }
}

/// What follows the `=` of a declaration.
fn default_of(statement: &[Token]) -> Option<&[Token]> {
    let equals = statement.iter().position(|token| token.kind == Kind::Mark("="))?;
    statement.get(equals + 1..)
}

/// What `files` declare, read and call.
pub(super) fn read_scenes(files: &[Source<'_>]) -> Scenes {
    let mut scenes = Scenes::default();
    let all: Vec<Vec<Token>> = files.iter().map(|source| tokens(source.text)).collect();
    // The names of the components first: a call may be written before its component.
    for (number, file) in all.iter().enumerate() {
        for pair in file.windows(2) {
            if let [first, second] = pair
                && name_of(Some(first)) == Some("component")
                && let Some(name) = name_of(Some(second))
            {
                scenes.components.entry(name.to_owned()).or_default().entry(number).or_default();
            }
        }
    }
    for (file, found) in all.iter().enumerate() {
        let mut reader = Reader {
            scenes: &mut scenes,
            file,
            in_library: false,
            blocks: Vec::new(),
            component: None,
            visible: Vec::new(),
        };
        for (statement, ends) in statements(found) {
            reader.statement(&statement, ends);
        }
    }
    scenes
}
