//! The shapes and animations one `.plm` file writes. The statements are given: the file is cut once.

use super::measure::{Atom, atoms};
use crate::core::plm::{Kind, Token, is_mark, name_of};
use std::collections::{BTreeMap, BTreeSet};

/// The elements that are drawn and may have a `size:` or a `radius:` (language reference, §8).
const SHAPES: [&str; 7] = ["arc", "box", "ellipse", "figure", "image", "path", "shader"];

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
    /// `size:` (two measures) or `radius:` (one), and as written.
    pub size: Vec<Vec<Atom>>,
    pub size_written: String,
    pub corner: Vec<Vec<Atom>>,
    /// Each property as written.
    pub written: BTreeMap<String, String>,
    /// The names it reads that nothing around it declares.
    pub reads: BTreeSet<String>,
}

/// A property that follows something and is set back at once by a rule.
#[derive(Debug, Clone)]
pub(super) struct Motion {
    pub line: usize,
    /// The declaration, the `follow` and the reset, the names of the project taken out.
    pub key: String,
    /// Its spring, as told.
    pub spring: String,
    pub reads: BTreeSet<String>,
}

/// What one file draws and moves.
#[derive(Debug, Default)]
pub(in crate::model) struct Drawn {
    pub(super) elements: Vec<Element>,
    pub(super) motions: Vec<Motion>,
    /// The `let`s outside components; a name that is not a fixed `let` is `Unfixed`.
    pub(super) lets: BTreeMap<String, Vec<Atom>>,
}

/// The tokens as written, one space between them.
fn written_of(tokens: &[Token]) -> String {
    let each: Vec<&str> = tokens
        .iter()
        .map(|token| match &token.kind {
            Kind::Name(text) | Kind::Colour(text) | Kind::Number(text) => text.as_str(),
            Kind::Text { written, .. } => written.as_str(),
            Kind::Mark(mark) => mark,
            Kind::Line => "",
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

/// The tokens with every name that is no function replaced by `_`, a dotted one once.
fn neutral(tokens: &[Token]) -> String {
    let mut found: Vec<String> = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let one = match &token.kind {
            Kind::Name(_) if !is_mark(tokens.get(at + 1), "(") => "_".to_owned(),
            _ => written_of(std::slice::from_ref(token)),
        };
        if one == "_" && found.last().is_some_and(|last| last == ".") {
            found.pop();
        } else {
            found.push(one);
        }
    }
    found.join(" ")
}

/// What a block declares and what it has collected.
#[derive(Debug, Default)]
struct Block {
    number: usize,
    component: Option<String>,
    /// A component or a turn: what it declares is its own.
    is_scope: bool,
    /// Names that hide the `let`s of the file, with their value when it may be worked out.
    local: BTreeMap<String, Vec<Atom>>,
    /// The element this block is the body of.
    element: Option<Element>,
    /// The name a property is declared with, its line, its value and its spring.
    declared: Vec<(String, usize, String, String)>,
    followed: BTreeMap<String, (String, BTreeSet<String>)>,
    /// A rule: its `name: value ~0ms` are resets of the block around it.
    is_rule: bool,
    resets: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
struct Walk {
    blocks: Vec<Block>,
    opened: usize,
    found: Drawn,
}

impl Walk {
    fn local(&self, name: &str) -> Option<Vec<Atom>> {
        self.blocks.iter().filter_map(|block| block.local.get(name)).next_back().cloned()
    }

    /// The names read by `tokens` that no block declares.
    fn reads(&self, tokens: &[Token]) -> BTreeSet<String> {
        let names = tokens.iter().filter_map(|token| name_of(Some(token)));
        let is_free = |name: &str| !self.blocks.iter().any(|block| block.local.contains_key(name));
        names.filter(|name| is_free(name)).map(str::to_owned).collect()
    }

    /// Declares `name`, for the block or for the file.
    fn declare(&mut self, name: &str, mut value: Vec<Atom>) {
        // A local value is copied where it is read: a chain of them would grow without end.
        if value.len() > LONGEST || value.contains(&Atom::Unfixed) {
            value = vec![Atom::Unfixed];
        }
        match self.blocks.iter_mut().rfind(|block| block.is_scope) {
            Some(block) => {
                block.local.insert(name.to_owned(), value);
            }
            None => {
                self.found.lets.insert(name.to_owned(), value);
            }
        }
    }

    fn property(&mut self, name: &str, value: &[Token]) {
        let reads = self.reads(value);
        let measures: Vec<Vec<Atom>> =
            parts(value).into_iter().map(|part| atoms(part, |one| self.local(one))).collect();
        let Some(element) = self.blocks.last_mut().and_then(|block| block.element.as_mut()) else { return };
        let written = written_of(value);
        element.reads.extend(reads);
        match name {
            "at" | "from" => element.position = Some(format!("{name}: {written}")),
            "size" | "radius" => {
                element.size = measures;
                element.size_written.clone_from(&written);
            }
            "corner" => element.corner = measures,
            _ => {}
        }
        element.written.insert(name.to_owned(), written);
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
            if let Some(block) = self.blocks.last_mut() {
                block.declared.push((name, line, neutral(start), spring));
            }
        } else if head == "follow" {
            let followed = neutral(value);
            if let Some(block) = self.blocks.last_mut() {
                block.followed.insert(name, (followed, reads));
            }
        } else if written_of(spring) == "0ms"
            && let Some(rule) = self.blocks.iter_mut().rfind(|block| block.is_rule)
        {
            rule.resets.insert(name, neutral(start));
        }
    }

    fn open(&mut self, statement: &[Token]) {
        let head = name_of(statement.first()).unwrap_or_default();
        self.opened += 1;
        let inherited = self.blocks.last().and_then(|block| block.component.clone());
        let mut block = Block { number: self.opened, component: inherited, ..Block::default() };
        let parent = self.blocks.last().map_or(0, |block| block.number);
        let is_zone = head == "zone";
        let kind = if is_zone { name_of(statement.get(1)).unwrap_or_default() } else { head };
        block.is_scope = matches!(head, "component" | "repeat" | "for");
        if head == "component" {
            block.component = name_of(statement.get(1)).map(str::to_owned);
            for token in statement.iter().skip(2) {
                if let Some(name) = name_of(Some(token)) {
                    block.local.insert(name.to_owned(), vec![Atom::Unfixed]);
                }
            }
        } else if head == "repeat" || head == "for" {
            if let Some(name) = name_of(statement.get(1)) {
                block.local.insert(name.to_owned(), vec![Atom::Unfixed]);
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
                size: Vec::new(),
                size_written: String::new(),
                corner: Vec::new(),
                written: BTreeMap::new(),
                reads: BTreeSet::new(),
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
            let key = format!("{start} ~{spring} | {followed} | {reset}");
            self.found.motions.push(Motion { line, key, spring, reads: reads.clone() });
        }
    }

    fn statement(&mut self, statement: &[Token], ends: Option<&str>) {
        if ends == Some("{") {
            self.open(statement);
            return;
        }
        let head = name_of(statement.first()).unwrap_or_default();
        if head == "let" {
            if let (Some(name), true) = (name_of(statement.get(1)), is_mark(statement.get(2), "=")) {
                let value = atoms(statement.get(3..).unwrap_or_default(), |one| self.local(one));
                self.declare(name, value);
            }
        } else if head == "prop" || head == "follow" {
            if head == "prop"
                && let Some(name) = name_of(statement.get(1))
            {
                self.declare(name, vec![Atom::Unfixed]);
            }
            self.motion(head, statement);
        } else if DECLARING.contains(&head) && !is_mark(statement.get(1), ":") {
            if let Some(name) = name_of(statement.get(1)) {
                self.declare(name, vec![Atom::Unfixed]);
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
