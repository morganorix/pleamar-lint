//! The shapes and animations one `.plm` file writes. The statements are given: the file is cut once.

use super::measure::{Atom, atoms};
use crate::core::plm::{Kind, Token, is_mark, name_of, spaced};
use std::collections::{BTreeMap, BTreeSet};

/// The elements that are drawn and may have a `size:` or a `radius:` (language reference, §8).
/// A `row` or a `column` draws only with a `fill:`.
const SHAPES: [&str; 9] = ["arc", "box", "column", "ellipse", "figure", "image", "path", "row", "shader"];

/// The longest value, in atoms, that is still worked out.
const LONGEST: usize = 64;

/// The declarations whose name hides a `let` of the same name.
const DECLARING: [&str; 10] =
    ["event", "fact", "image", "measure", "model", "pose", "prop", "service", "spring", "text"];

/// What may differ between two places of one drawing, with the properties that say it.
pub(super) const VARYING: [(&str, &[&str]); 5] = [
    ("position", &["at", "from"]),
    ("colour", &["color", "colors", "fill", "gradient"]),
    ("outline", &["border", "outline", "stroke"]),
    ("opacity", &["opacity"]),
    ("show", &["show"]),
];

/// Adds `value` unless it is there.
pub(in crate::model) fn push_new(found: &mut Vec<String>, value: &str) {
    if !found.iter().any(|one| one == value) {
        found.push(value.to_owned());
    }
}

/// A shape or a zone.
#[derive(Debug, Clone)]
pub(super) struct Element {
    /// `box`, `ellipse`…
    pub kind: String,
    /// A zone is not drawn.
    pub is_zone: bool,
    pub line: usize,
    /// The block that holds it.
    pub block: usize,
    /// The component it is in.
    pub component: Option<String>,
    /// `at:` or `from:`, as written.
    pub position: Option<String>,
    /// Its measures, a parameter staying a parameter.
    pub measures: Measures,
    /// Whether one of `size:`, `radius:`, `width:` or `span:` is written with a name.
    pub is_named: bool,
    /// `size:` or `radius:` as written.
    pub size_written: String,
    /// Each property as written.
    pub written: BTreeMap<String, String>,
    /// The names it reads that nothing around it declares.
    pub reads: BTreeSet<String>,
    /// For each property, the names of values that nothing around it declares.
    pub reads_of: BTreeMap<String, Vec<String>>,
}

/// A component: what it declares of its own size and what it calls.
#[derive(Debug, Clone, Default)]
pub(super) struct Component {
    /// Its parameters in order, with their default values.
    pub parameters: Vec<(String, Option<Vec<Atom>>)>,
    /// The measures of the `size:` of its body.
    pub size: Vec<Vec<Atom>>,
    /// What its body writes as `Name(…)`.
    pub calls: Vec<Call>,
}

/// One `Name(…)` in the body of a component.
#[derive(Debug, Clone)]
pub(super) struct Call {
    pub name: String,
    /// The arguments, with their names when they are written.
    pub arguments: Vec<(Option<String>, Vec<Atom>)>,
}

/// The measures of a shape.
#[derive(Debug, Clone, Default)]
pub(super) struct Measures {
    /// `size:` (two measures) or `radius:` (one).
    pub size: Vec<Vec<Atom>>,
    pub corner: Vec<Vec<Atom>>,
    /// The other measures of an arc: `width:` and `span:`.
    pub extent: BTreeMap<&'static str, Vec<Atom>>,
}

/// One word of an animation, before it is compared from one place to another.
#[derive(Debug, Clone)]
pub(super) enum Word {
    Written(String),
    /// What belongs to the place: a parameter, the variable of a turn, a property it declares.
    Own,
    /// A `let` declared around it: its atoms, and what it holds as words.
    Local(Vec<Atom>, Vec<Word>, String),
    /// A name of the file or of what it sees, or one that nothing declares.
    Name(String),
}

/// A property that follows something and is set back at once by a rule.
#[derive(Debug, Clone)]
pub(super) struct Motion {
    pub line: usize,
    /// The component it is in.
    pub component: Option<String>,
    /// The block that declares it.
    pub block: usize,
    /// The group of its property (`lag` of `lag.x`), when it has one.
    pub group: Option<String>,
    /// The declaration, the `follow` and the reset.
    pub words: Vec<Word>,
    /// Its spring, as told.
    pub spring: String,
    pub reads: BTreeSet<String>,
}

/// What one file draws and moves.
#[derive(Debug, Default)]
pub(in crate::model) struct Drawn {
    pub(super) elements: Vec<Element>,
    pub(super) motions: Vec<Motion>,
    pub(super) components: BTreeMap<String, Component>,
    /// The `let`s outside components; a name that is not a fixed `let` is `Unfixed`.
    pub(super) lets: BTreeMap<String, Vec<Atom>>,
    /// The line of each of those names.
    pub(in crate::model) lines: BTreeMap<String, usize>,
    /// What each of those `let`s holds, as words.
    pub(super) texts: BTreeMap<String, Vec<Word>>,
}

/// What a name declared by a block stands for.
#[derive(Debug, Clone)]
struct Local {
    atoms: Vec<Atom>,
    /// The words of a `let`; nothing for what belongs to the place.
    text: Option<Vec<Word>>,
}

/// The name that `statement` declares by another word than its second one: the fact of `pages`, the model
/// of `hints`, the windows of `windows`, the interface of `mount … as`.
fn named_by(statement: &[Token]) -> Option<&str> {
    let name = match name_of(statement.first())? {
        "pages" | "windows" | "hints" if !is_mark(statement.get(1), ":") => statement.get(1),
        "mount" => {
            let [.., word, name] = statement else { return None };
            return name_of(Some(name)).filter(|_| name_of(Some(word)) == Some("as"));
        }
        _ => None,
    };
    name_of(name)
}

/// `value`, unless it is too long or partly unknown: a local value is copied where it is read, and a
/// chain of them would grow without end.
fn bounded(value: Vec<Atom>) -> Vec<Atom> {
    if value.len() > LONGEST || value.contains(&Atom::Unfixed) { vec![Atom::Unfixed] } else { value }
}

/// The names of values among `words`, those that a local `let` reads included.
fn free_names(words: &[Word], found: &mut Vec<String>) {
    for word in words {
        match word {
            Word::Name(name) if !name.contains('.') => push_new(found, name),
            Word::Local(_, held, _) => free_names(held, found),
            _ => {}
        }
    }
}

/// The words of `words`, those of the `let`s it holds counted too.
fn length(words: &[Word]) -> usize {
    words.iter().map(|word| if let Word::Local(_, held, _) = word { length(held) } else { 1 }).sum()
}

/// The tokens as written, one space between them.
pub(in crate::model) fn written_of(tokens: &[Token]) -> String {
    let each: Vec<String> = tokens
        .iter()
        .map(|token| match &token.kind {
            Kind::Number(text) => spaced(text),
            Kind::Name(text) | Kind::Colour(text) => text.clone(),
            Kind::Text { written, .. } => written.clone(),
            Kind::Mark(mark) => (*mark).to_owned(),
            Kind::Line | Kind::Other(_) => String::new(),
        })
        .collect();
    each.join(" ")
}

/// The tokens between the commas that are in no parenthesis.
fn parts(tokens: &[Token]) -> Vec<&[Token]> {
    let mut depth = 0_usize;
    tokens
        .split(|token| {
            match token.kind {
                Kind::Mark("(" | "[") => depth += 1,
                Kind::Mark(")" | "]") => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0 && token.kind == Kind::Mark(",")
        })
        .collect()
}

/// What a block declares and what it has collected.
#[derive(Debug, Default)]
struct Block {
    number: usize,
    component: Option<String>,
    /// A component or a turn: what it declares is its own.
    is_scope: bool,
    /// The body of a component itself.
    is_component: bool,
    /// Names that hide the `let`s of the file, with what they stand for.
    local: BTreeMap<String, Local>,
    /// The element this block is the body of.
    element: Option<Element>,
    /// The name a property is declared with, its line, its value and its spring.
    declared: Vec<(String, usize, Vec<Word>, String)>,
    followed: BTreeMap<String, (Vec<Word>, BTreeSet<String>)>,
    /// A rule: its `name: value ~0ms` are resets of the block around it.
    is_rule: bool,
    resets: BTreeMap<String, Vec<Word>>,
}

#[derive(Debug, Default)]
struct Walk {
    blocks: Vec<Block>,
    opened: usize,
    found: Drawn,
}

impl Walk {
    fn local(&self, name: &str) -> Option<&Local> {
        self.blocks.iter().filter_map(|block| block.local.get(name)).next_back()
    }

    fn atoms_of(&self, name: &str) -> Option<Vec<Atom>> {
        self.local(name).map(|one| one.atoms.clone())
    }

    /// The names read by `tokens` that no block declares.
    fn reads(&self, tokens: &[Token]) -> BTreeSet<String> {
        let names = tokens.iter().filter_map(|token| name_of(Some(token)));
        let is_free = |name: &str| !self.blocks.iter().any(|block| block.local.contains_key(name));
        names.filter(|name| is_free(name)).map(str::to_owned).collect()
    }

    /// The names of values that `tokens` read and no block declares, in the order they are written: neither
    /// a function nor a dotted name.
    fn free_values(&self, tokens: &[Token]) -> Vec<String> {
        let mut found = Vec::new();
        free_names(&self.words(tokens), &mut found);
        found
    }

    /// The words of `tokens`: a dotted name is one, a function stays written.
    fn words(&self, tokens: &[Token]) -> Vec<Word> {
        let mut found = Vec::new();
        let mut rest = tokens.iter().enumerate().peekable();
        while let Some((at, token)) = rest.next() {
            let Kind::Name(first) = &token.kind else {
                match &token.kind {
                    // A percentage counts as two words, the number and its `%`.
                    Kind::Number(number) if number.ends_with('%') => {
                        found.extend([number.trim_end_matches('%'), "%"].map(|part| Word::Written(part.to_owned())));
                    }
                    _ => found.push(Word::Written(written_of(std::slice::from_ref(token)))),
                }
                continue;
            };
            if is_mark(tokens.get(at + 1), "(") {
                found.push(Word::Written(first.clone()));
                continue;
            }
            let mut name = first.clone();
            while rest.next_if(|(_, next)| next.kind == Kind::Mark(".")).is_some() {
                if let Some(member) = rest.next().and_then(|(_, next)| name_of(Some(next))) {
                    name = format!("{name}.{member}");
                }
            }
            found.push(match self.local(first) {
                Some(Local { atoms, text: Some(text), .. }) => Word::Local(atoms.clone(), text.clone(), name),
                Some(Local { text: None, .. }) => Word::Own,
                None => Word::Name(name),
            });
        }
        found
    }

    /// Declares `name`, for the block or for the file.
    fn declare(&mut self, name: &str, line: usize, value: Vec<Atom>, mut text: Option<Vec<Word>>) {
        let value = bounded(value);
        if text.as_ref().is_some_and(|words| length(words) > LONGEST) {
            text = Some(vec![Word::Written(name.to_owned())]);
        }
        if let Some(block) = self.blocks.iter_mut().rfind(|block| block.is_scope) {
            block.local.insert(name.to_owned(), Local { atoms: value, text });
            return;
        }
        if let Some(text) = text {
            self.found.texts.insert(name.to_owned(), text);
        }
        self.found.lines.insert(name.to_owned(), line);
        self.found.lets.insert(name.to_owned(), value);
    }

    fn property(&mut self, name: &str, value: &[Token]) {
        let reads = self.reads(value);
        let values = self.free_values(value);
        let measures: Vec<Vec<Atom>> =
            parts(value).into_iter().map(|part| atoms(part, |one| self.atoms_of(one))).collect();
        let is_named = value.iter().any(|token| name_of(Some(token)).is_some());
        if name == "size"
            && let Some(block) = self.blocks.last().filter(|block| block.is_component)
            && let Some(component) = block.component.clone()
        {
            self.found.components.entry(component).or_default().size.clone_from(&measures);
        }
        let Some(element) = self.blocks.last_mut().and_then(|block| block.element.as_mut()) else { return };
        let written = written_of(value);
        element.reads.extend(reads);
        match name {
            "at" | "from" => element.position = Some(format!("{name}: {written}")),
            "size" | "radius" => {
                element.measures.size = measures;
                element.is_named |= is_named;
                element.size_written.clone_from(&written);
            }
            "corner" => {
                element.measures.corner = measures;
            }
            "width" | "span" if element.kind == "arc" => {
                let key = if name == "width" { "width" } else { "span" };
                element.measures.extent.insert(key, measures.concat());
                element.is_named |= is_named;
            }
            _ => {}
        }
        element.written.insert(name.to_owned(), written);
        element.reads_of.insert(name.to_owned(), values);
    }

    /// `prop name = value ~spring`, `follow name = expr`, `name: value ~0ms` in a rule.
    fn motion(&mut self, head: &str, statement: &[Token]) {
        let separator = if head == "prop" || head == "follow" { "=" } else { ":" };
        let Some(split) = statement.iter().position(|token| is_mark(Some(token), separator)) else { return };
        let before = statement.get(usize::from(head == "prop" || head == "follow")..split).unwrap_or_default();
        let name = written_of(before);
        let value = statement.get(split + 1..).unwrap_or_default();
        let tilde = value.iter().position(|token| is_mark(Some(token), "~"));
        let (start, spring) = match tilde {
            Some(at) => (value.get(..at).unwrap_or_default(), value.get(at + 1..).unwrap_or_default()),
            None => (value, &[][..]),
        };
        let line = statement.first().map_or(0, |token| token.line);
        let reads = self.reads(value);
        if head == "prop" {
            let spring = written_of(spring).replace(' ', "");
            let start = self.words(start);
            if let Some(block) = self.blocks.last_mut() {
                block.declared.push((name, line, start, spring));
            }
        } else if head == "follow" {
            let followed = self.words(value);
            if let Some(block) = self.blocks.last_mut() {
                block.followed.insert(name, (followed, reads));
            }
        } else if written_of(spring) == "0ms" {
            let reset = self.words(start);
            if let Some(rule) = self.blocks.iter_mut().rfind(|block| block.is_rule) {
                rule.resets.insert(name, reset);
            }
        }
    }

    fn open(&mut self, statement: &[Token]) {
        let head = name_of(statement.first()).unwrap_or_default();
        self.declare_named(statement);
        self.opened += 1;
        let inherited = self.blocks.last().and_then(|block| block.component.clone());
        let mut block = Block { number: self.opened, component: inherited, ..Block::default() };
        let parent = self.blocks.last().map_or(0, |block| block.number);
        let is_zone = head == "zone";
        let kind = if is_zone { name_of(statement.get(1)).unwrap_or_default() } else { head };
        block.is_scope = matches!(head, "component" | "repeat" | "for");
        if head == "component" {
            block.component = name_of(statement.get(1)).map(str::to_owned);
            // Only the names of the parameters are its own, not what their default values read.
            let opened = statement.iter().position(|token| is_mark(Some(token), "("));
            let closed = statement.iter().rposition(|token| is_mark(Some(token), ")"));
            let header = opened.zip(closed).and_then(|(from, to)| statement.get(from + 1..to)).unwrap_or_default();
            let mut parameters = Vec::new();
            for part in parts(header) {
                let Some(name) = name_of(part.first()) else { continue };
                let default = part.iter().position(|token| is_mark(Some(token), "=")).and_then(|at| part.get(at + 1..));
                // A default value may read the parameters before it.
                let default = default.map(|tokens| {
                    let found = atoms(tokens, |one| {
                        block.local.get(one).map_or_else(|| self.atoms_of(one), |it| Some(it.atoms.clone()))
                    });
                    bounded(found)
                });
                parameters.push((name.to_owned(), default));
                let local = Local { atoms: vec![Atom::Param(name.to_owned())], text: None };
                block.local.insert(name.to_owned(), local);
            }
            block.is_component = true;
            if let Some(name) = block.component.clone() {
                self.found.components.entry(name).or_default().parameters = parameters;
            }
        } else if head == "repeat" || head == "for" {
            if let Some(name) = name_of(statement.get(1)) {
                let unfixed = vec![Atom::Unfixed];
                block.local.insert(name.to_owned(), Local { atoms: unfixed, text: None });
            }
        } else if head == "on" {
            block.is_rule = true;
        } else if SHAPES.contains(&kind) {
            block.element = Some(Element {
                kind: kind.to_owned(),
                is_zone,
                line: statement.first().map_or(0, |token| token.line),
                block: parent,
                component: block.component.clone(),
                position: None,
                measures: Measures::default(),
                is_named: false,
                size_written: String::new(),
                written: BTreeMap::new(),
                reads: BTreeSet::new(),
                reads_of: BTreeMap::new(),
            });
        }
        self.blocks.push(block);
    }

    fn close(&mut self) {
        let Some(block) = self.blocks.pop() else { return };
        self.found.elements.extend(block.element);
        // A rule hands its resets to the block that declares the property.
        if block.is_rule {
            if let Some(around) = self.blocks.last_mut() {
                around.resets.extend(block.resets);
            }
            return;
        }
        for (name, line, start, spring) in block.declared {
            let (Some((followed, reads)), Some(reset)) = (block.followed.get(&name), block.resets.get(&name)) else {
                continue;
            };
            let bar = || Word::Written("|".to_owned());
            let words = start
                .into_iter()
                .chain([bar()])
                .chain(followed.iter().cloned())
                .chain([bar()])
                .chain(reset.iter().cloned())
                .collect();
            let component = block.component.clone();
            let group = name.rsplit_once('.').map(|(group, _)| group.to_owned());
            let (number, reads) = (block.number, reads.clone());
            self.found.motions.push(Motion { line, component, block: number, group, words, spring, reads });
        }
    }

    /// Keeps `Name(…)`, which may call a component, for the component around it.
    fn call(&mut self, statement: &[Token]) {
        let (Some(name), true) = (name_of(statement.first()), is_mark(statement.get(1), "(")) else { return };
        let Some(component) = self.blocks.last().and_then(|block| block.component.clone()) else { return };
        let mut depth = 0_usize;
        let closed = statement.iter().skip(1).position(|token| {
            match token.kind {
                Kind::Mark("(") => depth += 1,
                Kind::Mark(")") => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0
        });
        let inside = closed.and_then(|closed| statement.get(2..=closed)).unwrap_or_default();
        let arguments = parts(inside)
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(|part| {
                let named = name_of(part.first()).filter(|_| is_mark(part.get(1), ":"));
                let value = if named.is_some() { part.get(2..).unwrap_or_default() } else { part };
                (named.map(str::to_owned), bounded(atoms(value, |one| self.atoms_of(one))))
            })
            .collect();
        self.found.components.entry(component).or_default().calls.push(Call { name: name.to_owned(), arguments });
    }

    fn declare_named(&mut self, statement: &[Token]) {
        if let Some(name) = named_by(statement) {
            let line = statement.first().map_or(0, |token| token.line);
            self.declare(name, line, vec![Atom::Unfixed], None);
        }
    }

    fn statement(&mut self, statement: &[Token], ends: Option<&str>) {
        self.call(statement);
        if ends == Some("{") {
            self.open(statement);
            return;
        }
        let head = name_of(statement.first()).unwrap_or_default();
        let line = statement.first().map_or(0, |token| token.line);
        self.declare_named(statement);
        if head == "let" {
            if let (Some(name), true) = (name_of(statement.get(1)), is_mark(statement.get(2), "=")) {
                let after = statement.get(3..).unwrap_or_default();
                let value = atoms(after, |one| self.atoms_of(one));
                let text = self.words(after);
                self.declare(name, line, value, Some(text));
            }
        } else if head == "prop" || head == "follow" {
            if head == "prop"
                && let Some(name) = name_of(statement.get(1))
            {
                self.declare(name, line, vec![Atom::Unfixed], None);
            }
            self.motion(head, statement);
        } else if DECLARING.contains(&head) && !is_mark(statement.get(1), ":") {
            if let Some(name) = name_of(statement.get(1)) {
                self.declare(name, line, vec![Atom::Unfixed], None);
            }
        } else if is_mark(statement.get(1), ":") && !self.blocks.iter().any(|block| block.is_rule) {
            self.property(head, statement.get(2..).unwrap_or_default());
        } else if self.blocks.iter().any(|block| block.is_rule) {
            self.motion(head, statement);
        }
        if ends == Some("}") {
            self.close();
        }
    }
}

/// What the file cut into `statements` draws and moves. The block of the file itself (its `scene`,
/// `part` or `library`) is block 1: its `let`s are those of the file.
pub(in crate::model) fn drawn_by(statements: &[(Vec<Token>, Option<&'static str>)]) -> Drawn {
    let mut walk = Walk::default();
    for (statement, ends) in statements {
        walk.statement(statement, *ends);
    }
    while !walk.blocks.is_empty() {
        walk.close();
    }
    walk.found
}
