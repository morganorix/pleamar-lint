//! `captured-name`: in `.plm`, a component reads the parameters and the `let`s of the components that
//! call it before its own `prop`s and the names of the scene. The same name on both sides therefore
//! gives the value of the caller, and `pleamar --check` says nothing.
//!
//! A read of `n` in a component `C` is a finding when `n` is a `prop` of `C` or a `let`, a `prop` or a
//! `fact` written outside every component, and a component that calls `C`, directly or through others,
//! has a `n` visible at the call: a parameter, a `let`, a `repeat` variable, or a `prop` (which only
//! hides the names of the scene). The default value of a parameter is read before the names of `C`
//! exist: none of them hides the caller's. A `library … strict` does not protect its components.
//!
//! All the files of the rule are read together; a call means the component of its own file, or else
//! every component of that name. No option of its own.

use crate::core::plm::{Kind, Token, tokens};
use crate::model::configuration::NoOptions;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, Source};
use std::collections::{BTreeMap, BTreeSet};

/// Name of the kind of rule.
pub const NAME: &str = "captured-name";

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

/// What a name holds, which says which reads it can take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Holds {
    /// A number.
    Value,
    /// A colour.
    Colour,
    /// A text: read in the holes of texts only.
    Text,
    /// A parameter without a type: whatever it is given.
    Any,
    /// The variable of a `for`: its bare name is never a value, so no read gets it from a caller.
    Record,
}

/// A name of a component that the components it calls can read.
#[derive(Debug, Clone)]
struct Binder {
    name: String,
    holds: Holds,
    is_property: bool,
    component: String,
    file: usize,
    line: usize,
}

/// Where a name is read.
#[derive(Debug, Clone, Copy)]
struct Place {
    in_hole: bool,
    /// In the default value of a parameter.
    in_default: bool,
    /// In the `size:` of the component, which the engine reads after its body.
    in_size: bool,
}

/// What the component that reads a name declares itself under it.
#[derive(Debug, Clone, Copy)]
struct Own {
    parameter: bool,
    /// A `let` or a variable of the component hides the caller's here.
    local: bool,
    /// A `prop` of the component, already declared, hides the `prop`s of the callers.
    property: bool,
}

/// A name read inside a component.
#[derive(Debug)]
struct Read {
    component: String,
    name: String,
    file: usize,
    line: usize,
    place: Place,
    own: Own,
}

/// A component called: by which one, and the names visible there.
#[derive(Debug)]
struct Call {
    callee: String,
    caller: String,
    /// Where the call is written, which is where its caller is declared.
    file: usize,
    visible: Vec<Binder>,
}

/// What a component declares.
#[derive(Debug, Default)]
struct Declared {
    parameters: BTreeSet<String>,
    lets: BTreeSet<String>,
    properties: BTreeSet<String>,
}

/// What all the files say.
#[derive(Debug, Default)]
struct Scenes {
    /// Each component under its name, then the file that declares it: two scenes may use one name.
    components: BTreeMap<String, BTreeMap<usize, Declared>>,
    /// The names written outside every component, and whether each is a colour.
    globals: BTreeMap<String, bool>,
    reads: Vec<Read>,
    calls: Vec<Call>,
}

/// An open block.
enum Block {
    Component,
    /// A `repeat` or a `for`: what is declared inside ends with it.
    Turns(usize),
    Other,
}

/// The reading of one file.
struct Reader<'scenes> {
    scenes: &'scenes mut Scenes,
    file: usize,
    blocks: Vec<Block>,
    /// The component being read, with the names visible in it.
    component: Option<(String, Vec<Binder>)>,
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

/// Whether `value` writes a colour.
fn is_colour(value: &[Token], colours: impl Fn(&str) -> bool) -> bool {
    match value.first().map(|token| &token.kind) {
        Some(Kind::Colour) => true,
        Some(Kind::Name(name)) => name == "mix" || name == "rgb" || colours(name),
        _ => false,
    }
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
    /// The names read by `value`, in the component being read.
    fn read(&mut self, value: &[Token], in_default: bool, in_size: bool) {
        for (position, token) in value.iter().enumerate() {
            match &token.kind {
                Kind::Text(holes) => {
                    for hole in holes {
                        if let Kind::Name(name) = &hole.kind {
                            self.note(name, hole.line, true, in_default, in_size);
                        }
                    }
                }
                Kind::Name(name) => {
                    let after = value.get(position + 1);
                    let before = position.checked_sub(1).and_then(|previous| value.get(previous));
                    let written = [":", "(", "="].iter().any(|mark| is_mark(after, mark));
                    if !written && !is_mark(before, "~") && !name.contains('.') {
                        self.note(name, token.line, false, in_default, in_size);
                    }
                }
                _ => {}
            }
        }
    }

    fn note(&mut self, name: &str, line: usize, in_hole: bool, in_default: bool, in_size: bool) {
        let Some((component, visible)) = &self.component else { return };
        let Some(declared) = self.scenes.components.get(component).and_then(|files| files.get(&self.file)) else {
            return;
        };
        let own = |is_property: bool| {
            visible.iter().any(|binder| {
                binder.name == name && binder.is_property == is_property && !declared.parameters.contains(name)
            })
        };
        self.scenes.reads.push(Read {
            component: component.clone(),
            name: name.to_owned(),
            file: self.file,
            line,
            place: Place { in_hole, in_default, in_size },
            own: Own { parameter: declared.parameters.contains(name), local: own(false), property: own(true) },
        });
    }

    fn declare(&mut self, name: &str, holds: Holds, is_property: bool, line: usize) {
        if let Some((component, visible)) = &mut self.component {
            if let Some(declared) =
                self.scenes.components.get_mut(component).and_then(|files| files.get_mut(&self.file))
            {
                let names = if is_property { &mut declared.properties } else { &mut declared.lets };
                names.insert(name.to_owned());
            }
            let component = component.clone();
            visible.push(Binder { name: name.to_owned(), holds, is_property, component, file: self.file, line });
        } else {
            let colour = self.scenes.globals.entry(name.to_owned()).or_default();
            *colour |= holds == Holds::Colour;
        }
    }

    /// `component Name(a, b: number = 2)`: opens it and declares its parameters.
    fn open_component(&mut self, statement: &[Token]) {
        let Some(name) = name_of(statement.get(1)) else { return };
        let inside = statement.get(3..statement.len().saturating_sub(1)).unwrap_or_default();
        let mut depth = 0_usize;
        let parameters: Vec<&[Token]> = inside
            .split(|token| {
                match token.kind {
                    Kind::Mark("(" | "[") => depth += 1,
                    Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
                    _ => {}
                }
                depth == 0 && token.kind == Kind::Mark(",")
            })
            .collect();
        let mut visible = Vec::new();
        let mut declared = Declared::default();
        for parameter in &parameters {
            let Some(own) = name_of(parameter.first()) else { continue };
            declared.parameters.insert(own.to_owned());
            let typed = is_mark(parameter.get(1), ":").then(|| name_of(parameter.get(2))).flatten();
            let holds = match typed {
                None => Holds::Any,
                Some("number" | "bool") => Holds::Value,
                Some("color") => Holds::Colour,
                Some("text") => Holds::Text,
                // A spring, a gesture, an event, an image or a record: reading it as a value is an error.
                Some(_) => continue,
            };
            let line = parameter.first().map_or(0, |token| token.line);
            visible.push(Binder {
                name: own.to_owned(),
                holds,
                is_property: false,
                component: name.to_owned(),
                file: self.file,
                line,
            });
        }
        self.scenes.components.entry(name.to_owned()).or_default().insert(self.file, declared);
        self.component = Some((name.to_owned(), visible));
        for parameter in parameters {
            if let Some(equals) = parameter.iter().position(|token| token.kind == Kind::Mark("=")) {
                self.read(parameter.get(equals + 1..).unwrap_or_default(), true, false);
            }
        }
    }

    /// `let n = …`, `prop n = …`, `fact n: number = …`: the value is read before the name exists.
    fn declaration(&mut self, statement: &[Token]) {
        let Some(name) = name_of(statement.get(1)) else { return };
        let value = statement
            .iter()
            .position(|token| token.kind == Kind::Mark("="))
            .and_then(|equals| statement.get(equals + 1..))
            .unwrap_or_default();
        let visible = self.component.as_ref().map(|(_, visible)| visible);
        let colour = is_colour(value, |other| match visible {
            Some(visible) => visible.iter().any(|binder| binder.name == other && binder.holds == Holds::Colour),
            None => self.scenes.globals.get(other).copied().unwrap_or_default(),
        });
        self.read(value, false, false);
        let holds = if colour { Holds::Colour } else { Holds::Value };
        let line = statement.first().map_or(0, |token| token.line);
        self.declare(name, holds, name_of(statement.first()) == Some("prop"), line);
    }

    /// `box name …`, `zone box name …`, `clip inset 2 box name …`, `Name(…)`: all but the words and the name.
    fn read_element(&mut self, head: &str, statement: &[Token]) {
        let is_shape = |token: &Token| name_of(Some(token)).is_some_and(|name| SHAPES.contains(&name));
        let shape = matches!(head, "zone" | "clip").then(|| statement.iter().position(is_shape)).flatten();
        if let Some(shape) = shape {
            self.read(statement.get(2..shape).unwrap_or_default(), false, false);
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
        self.read(statement.get(from..).unwrap_or_default(), false, false);
    }

    fn statement(&mut self, statement: &[Token], ends: Option<&str>) {
        let head = name_of(statement.first()).unwrap_or_default();
        let property = is_mark(statement.get(1), ":");
        let mut block = Block::Other;
        match head {
            "component" if !property => {
                self.open_component(statement);
                block = Block::Component;
            }
            "library" | "scene" | "import" if !property => {}
            "let" | "prop" | "fact" if !property => self.declaration(statement),
            "repeat" | "for" if !property => {
                self.read(statement.get(3..).unwrap_or_default(), false, false);
                let visible = self.component.as_ref().map_or(0, |(_, visible)| visible.len());
                block = Block::Turns(visible);
                if let Some(variable) = name_of(statement.get(1))
                    && self.component.is_some()
                {
                    let line = statement.first().map_or(0, |token| token.line);
                    let holds = if head == "for" { Holds::Record } else { Holds::Value };
                    self.declare(variable, holds, false, line);
                }
            }
            "on" | "emit" if !property => {
                // `on change expression` and `on still expression for 1s` read values; the others name a zone, a key…
                let from = if head == "emit" || matches!(name_of(statement.get(1)), Some("change" | "still")) {
                    Some(2)
                } else {
                    statement.iter().position(|token| name_of(Some(token)) == Some("while"))
                };
                self.read(from.and_then(|from| statement.get(from..)).unwrap_or_default(), false, false);
            }
            _ if property && WORDED.contains(&head) => {}
            "cursor" if property => {
                let is_cursor = |token: &Token| name_of(Some(token)).is_some_and(|name| CURSORS.contains(&name));
                let value: Vec<Token> = statement.iter().filter(|token| !is_cursor(token)).cloned().collect();
                self.read(&value, false, false);
            }
            _ if property => {
                let in_size = head == "size" && matches!(self.blocks.last(), Some(Block::Component));
                self.read(statement, false, in_size);
            }
            _ => {
                if let Some((caller, visible)) = &self.component
                    && self.scenes.components.contains_key(head)
                {
                    let call = Call {
                        callee: head.to_owned(),
                        caller: caller.clone(),
                        file: self.file,
                        visible: visible.clone(),
                    };
                    self.scenes.calls.push(call);
                }
                self.read_element(head, statement);
            }
        }
        match ends {
            Some("{") => self.blocks.push(block),
            Some("}") => match self.blocks.pop() {
                Some(Block::Component) => self.component = None,
                Some(Block::Turns(length)) => {
                    if let Some((_, visible)) = &mut self.component {
                        visible.truncate(length);
                    }
                }
                Some(Block::Other) | None => {}
            },
            _ => {}
        }
    }
}

/// What `files` declare, read and call.
fn read_scenes(files: &[Source<'_>]) -> Scenes {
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
        let mut reader = Reader { scenes: &mut scenes, file, blocks: Vec::new(), component: None };
        for (statement, ends) in statements(found) {
            reader.statement(&statement, ends);
        }
    }
    scenes
}

/// The names a component can get from those that call it.
type Given<'calls> = BTreeMap<(&'calls str, Holds, bool), &'calls Binder>;

impl Scenes {
    /// The names each component can get from those that call it, directly or not. A call means the
    /// component of its own file, or else every component of that name.
    fn inherited(&self) -> BTreeMap<(&str, usize), Given<'_>> {
        let mut found: BTreeMap<(&str, usize), Given<'_>> = BTreeMap::new();
        loop {
            let mut changed = false;
            for call in &self.calls {
                let mut given: Vec<&Binder> = call.visible.iter().collect();
                let above = found.get(&(call.caller.as_str(), call.file));
                given.extend(above.into_iter().flat_map(|names| names.values().copied()));
                let Some(files) = self.components.get(&call.callee) else { continue };
                let local = files.contains_key(&call.file);
                for &file in files.keys().filter(|&&file| !local || file == call.file) {
                    let names = found.entry((&call.callee, file)).or_default();
                    for &binder in &given {
                        names.entry((&binder.name, binder.holds, binder.is_property)).or_insert_with(|| {
                            changed = true;
                            binder
                        });
                    }
                }
            }
            if !changed {
                return found;
            }
        }
    }
}

impl Scenes {
    /// The caller's name that `read` gets instead of the one it means.
    fn captor<'binders>(
        &self,
        read: &Read,
        names: &BTreeMap<(&str, Holds, bool), &'binders Binder>,
    ) -> Option<&'binders Binder> {
        let declared = self.components.get(&read.component)?.get(&read.file)?;
        let own_property_name = declared.properties.contains(&read.name);
        let global = self.globals.get(&read.name).copied();
        let hidden = !read.place.in_default
            && (read.own.parameter || read.own.local || (read.place.in_size && declared.lets.contains(&read.name)));
        let meant = own_property_name || global.is_some() || (read.place.in_default && read.own.parameter);
        if hidden || !meant {
            return None;
        }
        let colour = !own_property_name && global.unwrap_or_default();
        names
            .values()
            .copied()
            .filter(|binder| {
                binder.name == read.name && !(binder.is_property && read.own.property && !read.place.in_default)
            })
            .find(|binder| match binder.holds {
                Holds::Any => true,
                Holds::Value => !colour,
                Holds::Colour => colour,
                Holds::Text => read.place.in_hole,
                Holds::Record => false,
            })
    }
}

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapturedName;

impl Configurable for CapturedName {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for CapturedName {
    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        let scenes = read_scenes(files);
        let inherited = scenes.inherited();
        let mut seen = BTreeSet::new();
        let mut findings = Vec::new();
        for read in &scenes.reads {
            let Some(names) = inherited.get(&(read.component.as_str(), read.file)) else { continue };
            let Some(binder) = scenes.captor(read, names) else { continue };
            if !seen.insert((read.file, read.line, &read.name)) {
                continue;
            }
            let path = files.get(binder.file).map_or("", |source| source.path);
            let message = format!(
                "`{}` is read here from `{}`, which calls `{}` and declares it at {path}:{}: rename one of the two, or pass the value as a parameter",
                read.name, binder.component, read.component, binder.line
            );
            findings.push((read.file, LineFinding::new(read.line, message)));
        }
        findings
    }
}
