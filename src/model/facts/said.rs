//! What one scene file says by itself: what it declares, the events it sends, the files it joins,
//! the words it cites. Read once from its tree.

use crate::core::path::extension;
use crate::core::plm::tree::{Shape, Tree};
use crate::core::plm::{Kind, Token, is_mark, name_of, written};
use crate::model::facts::typed_fields::elements;
use std::collections::BTreeSet;

/// The `$` of a name made by a `repeat`, which the engine reads as a part of the name.
pub(in crate::model) const HOLE: char = '$';

/// The statements whose names `unused-name` judges.
pub(in crate::model) const KINDS: &[&str] = &["let", "fact", "component", "event"];

/// What the name a statement declares is, as a state of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) enum Declaring {
    /// A value the logic writes.
    Written,
    /// A list the logic writes, with its `count` and its rows (`rows.0.label`).
    List,
    /// A name that owns others the engine makes (`now.hour`, `win.0.title`): the word after `as`,
    /// else the second one (not for a `mount`, whose second word is a path).
    Owner,
    /// A state the logic cannot write.
    Scene,
    /// A state only when the statement gives it a value with `=`.
    Assigned,
}

/// The words that declare a state, besides `zone`, whose name follows its shape.
const STATE_WORDS: &[(&str, Declaring)] = &[
    ("event", Declaring::Scene),
    ("fact", Declaring::Written),
    ("gesture", Declaring::Scene),
    ("hints", Declaring::List),
    ("image", Declaring::Assigned),
    ("measure", Declaring::Scene),
    ("model", Declaring::List),
    ("mount", Declaring::Owner),
    ("pages", Declaring::Written),
    ("pose", Declaring::Scene),
    ("prop", Declaring::Scene),
    ("service", Declaring::Owner),
    ("text", Declaring::Assigned),
    ("windows", Declaring::Owner),
];

/// What the statement that starts with `word` declares.
pub(in crate::model) fn declaring(word: &str) -> Option<Declaring> {
    STATE_WORDS.iter().find(|(known, _)| *known == word).map(|(_, declaring)| *declaring)
}

/// An `import`, `include` or `uses`.
#[derive(Debug)]
pub(in crate::model) struct Joined {
    pub head: String,
    pub is_scene: bool,
    pub path: String,
    pub surname: Option<String>,
    pub line: usize,
}

/// A declaration of one of the `KINDS`, with the words where its name only cites itself.
#[derive(Debug)]
pub(in crate::model) struct Named {
    pub kind: &'static str,
    pub name: String,
    pub line: usize,
    pub first: usize,
    pub last: usize,
}

/// A statement that starts with a name followed by `[` or an assignment: part of the declaration of
/// a `let` of that name.
#[derive(Debug)]
pub(in crate::model) struct Rebound {
    pub name: String,
    pub first: usize,
    pub last: usize,
}

/// What a `permissions` block allows: `run: "date"` allows the program `date`.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::model) struct Allowed {
    pub kind: String,
    pub name: String,
    pub line: usize,
}

/// What a library may hold that does nothing until its name is used.
const NAMING: &[&str] = &["let", "component", "spring", "figure", "shader"];

/// What one scene file says.
///
/// `library`, `names` and `events` answer what the logic may write or listen to (a `text` is one of
/// them); `declarations` and `last_library` answer what may be left unused (only the `KINDS`).
#[derive(Debug, Default)]
pub(in crate::model) struct Said {
    pub library: Option<String>,
    /// The names that the library gives, when it only gives names: `None` for what does something
    /// without being named (a fact, a font, translations) and for what is no library.
    pub given: Option<Vec<String>>,
    pub names: Vec<String>,
    pub events: Vec<String>,
    /// The images that run a document (`image app = html from page live`), which send events.
    pub documents: Vec<String>,
    /// What each event carries: the names between its parentheses.
    pub carried: Vec<(String, Vec<String>)>,
    /// The files of the images (`image fox = file "fox.png"`), each with its line.
    pub pictures: Vec<(String, usize)>,
    /// The events declared with `->`.
    pub sent: BTreeSet<String>,
    /// The fields to type in, and the instances of a component, which may be one.
    pub fields: BTreeSet<String>,
    /// The names in the headers of the elements.
    pub shapes: BTreeSet<String>,
    pub models: BTreeSet<String>,
    /// The first part of the names that the engine makes for what is written here.
    pub engine_owned: BTreeSet<String>,
    pub joins: Vec<Joined>,
    /// The `.plm` files of the `mount`s, each with its line.
    pub mounts: Vec<(String, usize)>,
    /// What each `permissions` block allows.
    pub permissions: Vec<Vec<Allowed>>,
    /// The services of the engine that a `service` listens to, each with its line.
    pub services: Vec<(String, usize)>,
    /// Whether the file is a scene: neither a library nor a part.
    pub is_scene: bool,
    pub last_library: Option<String>,
    /// Libraries and surnames, which may be written before a name.
    pub owners: BTreeSet<String>,
    pub declarations: Vec<Named>,
    pub rebound: Vec<Rebound>,
    /// Each word that may cite a name, holes of texts included, with its position.
    pub cited: Vec<(String, usize)>,
}

/// `name` without the dot of a member: the engine reads the `.label` of `rows[i].label` as one word.
fn plain(name: &str) -> &str {
    name.trim_start_matches('.')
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

/// The names between the parentheses that open at `open`, if they do.
fn carried(found: &[Token], open: usize) -> Vec<String> {
    if !is_mark(found.get(open), "(") {
        return Vec::new();
    }
    let inside = found.iter().skip(open + 1).take_while(|token| !matches!(token.kind, Kind::Mark(")")));
    inside.filter_map(|token| name_of(Some(token))).map(str::to_owned).collect()
}

/// The position of the last token of the statement that holds the token at `from`.
fn statement_end(found: &[Token], from: usize) -> usize {
    let mut depth = 0_usize;
    for (position, token) in found.iter().enumerate().skip(from) {
        match token.kind {
            Kind::Mark("{" | "(" | "[") => depth += 1,
            Kind::Mark("}" | ")" | "]") if depth == 0 => return position.saturating_sub(1),
            Kind::Mark("}" | ")" | "]") => depth -= 1,
            Kind::Line | Kind::Mark(";") if depth == 0 => return position,
            _ => {}
        }
    }
    found.len()
}

/// Whether the `image` at `position` is a document whose scripts run: `image app = html from page live`.
fn is_live_document(found: &[Token], position: usize) -> bool {
    let is_word = |ahead: usize, word: &str| name_of(found.get(position + ahead)) == Some(word);
    let mut options =
        found.iter().skip(position + 6).take_while(|token| !matches!(token.kind, Kind::Line | Kind::Mark(";" | "}")));
    is_mark(found.get(position + 2), "=")
        && is_word(3, "html")
        && is_word(4, "from")
        && options.any(|token| name_of(Some(token)) == Some("live"))
}

/// The position of the `}` that closes the first block opened after `from`.
fn block_end(found: &[Token], from: usize) -> usize {
    let mut depth = 0_usize;
    for (position, token) in found.iter().enumerate().skip(from) {
        match token.kind {
            Kind::Mark("{") => depth += 1,
            Kind::Mark("}") if depth <= 1 => return position,
            Kind::Mark("}") => depth -= 1,
            _ => {}
        }
    }
    found.len()
}

/// The names that the library of `tree` gives; `None` when it holds more than names.
fn given(tree: &Tree<'_>) -> Option<Vec<String>> {
    let word = |at: usize| name_of(tree.words.get(at));
    let head = |shape: &Shape| if let Shape::Element { head, .. } = shape { Some(head.start) } else { None };
    let library = tree.entries.iter().position(|entry| {
        entry.parent.is_none() && head(&entry.shape).is_some_and(|start| word(start) == Some("library"))
    })?;
    let inside = tree.entries.iter().filter(|entry| entry.parent == Some(library));
    inside
        .map(|entry| {
            let start = head(&entry.shape)?;
            let start = start + usize::from(word(start) == Some("share"));
            word(start).filter(|kind| NAMING.contains(kind)).and_then(|_| word(start + 1)).map(str::to_owned)
        })
        .collect()
}

/// What a `permissions` block allows, `after` that word.
fn allowed(after: &[Token]) -> Vec<Allowed> {
    let mut found = Vec::new();
    let mut kind = "";
    for (position, token) in after.iter().enumerate() {
        match &token.kind {
            Kind::Mark("}") => break,
            Kind::Name(name) if is_mark(after.get(position + 1), ":") => kind = name,
            Kind::Text { written, .. } => {
                found.push(Allowed { kind: kind.to_owned(), name: written.clone(), line: token.line });
            }
            _ => {}
        }
    }
    found
}

impl Said {
    /// What the scene of `tree` says.
    pub(in crate::model) fn read(tree: &Tree<'_>) -> Self {
        // An end of line inside parentheses or before a `{` still tells a name from a property.
        let words: Vec<Token> = tree.words_by_line().into_iter().map(|(word, _)| word).collect();
        let found = words.as_slice();
        let mut said = Self { given: given(tree), ..Self::default() };
        for element in elements(tree) {
            let mut names = element.words();
            let Some(head) = names.next() else { continue };
            let is_component = head.contains('.') || head.starts_with(|letter: char| letter.is_uppercase());
            let given_names: Vec<String> = names.map(str::to_owned).collect();
            if head == "input" || is_component {
                said.fields.extend(given_names.iter().cloned());
            }
            said.shapes.extend(given_names);
        }
        let mut depth = 0_usize;
        for (position, token) in found.iter().enumerate() {
            match token.kind {
                Kind::Mark("{") => depth += 1,
                Kind::Mark("}") => depth = depth.saturating_sub(1),
                _ => {}
            }
            let starts = starts_statement(position.checked_sub(1).and_then(|before| found.get(before)));
            said.cite(found, position, starts);
            let Some(head) = name_of(Some(token)) else { continue };
            if head == "as" {
                said.owners.extend(name_of(found.get(position + 1)).map(str::to_owned));
            }
            if starts {
                said.declare(found, position, head);
                said.note_statement(found, position, head, depth);
            }
        }
        said
    }

    fn cite(&mut self, found: &[Token], position: usize, starts: bool) {
        match found.get(position).map(|token| &token.kind) {
            // `size: 4` names a property, not the `let size`.
            Some(Kind::Name(name)) if !(starts && is_mark(found.get(position + 1), ":")) => {
                self.cited.push((plain(name).to_owned(), position));
            }
            Some(Kind::Text { holes, .. }) => {
                let names = holes.iter().filter_map(|hole| name_of(Some(hole)));
                self.cited.extend(names.map(|name| (plain(name).to_owned(), position)));
            }
            _ => {}
        }
    }

    /// What `unused-name` reads of the statement that starts at `position` with `head`.
    fn declare(&mut self, found: &[Token], position: usize, head: &str) {
        let mark = |ahead: usize, mark: &str| is_mark(found.get(position + ahead), mark);
        let is_fold = ["+", "-", "*"].iter().any(|sign| mark(1, sign)) && mark(2, "=");
        if mark(1, "[") || mark(1, "=") || is_fold {
            let last = statement_end(found, position);
            self.rebound.push(Rebound { name: head.to_owned(), first: position, last });
        }
        let Some(name) = name_of(found.get(position + 1)) else { return };
        if head == "library" {
            self.owners.insert(name.to_owned());
            self.last_library = Some(name.to_owned());
            return;
        }
        let Some(kind) = KINDS.iter().find(|kind| **kind == head) else { return };
        let first = position + 1;
        let last = match head {
            "let" => statement_end(found, first),
            "component" => block_end(found, first),
            _ => first,
        };
        let Some(line) = found.get(first).map(|token| token.line) else { return };
        self.declarations.push(Named { kind, name: name.to_owned(), line, first, last });
    }

    /// What the logic may use of the statement that starts at `position` with `head`, `depth` blocks deep.
    fn note_statement(&mut self, found: &[Token], position: usize, head: &str, depth: usize) {
        let next = name_of(found.get(position + 1));
        match head {
            "import" | "include" | "uses" => {
                let is_scene = next == Some("scene");
                let at = position + 1 + usize::from(is_scene);
                let Some(path) = written(found.get(at)) else { return };
                let surname = (name_of(found.get(at + 1)) == Some("as")).then(|| name_of(found.get(at + 2))).flatten();
                let line = found.get(position).map_or(0, |token| token.line);
                let surname = surname.map(str::to_owned);
                self.joins.push(Joined { head: head.to_owned(), is_scene, path: path.to_owned(), surname, line });
            }
            "library" => self.library = next.map(str::to_owned),
            "scene" if depth == 0 => self.is_scene = true,
            "event" => {
                if let Some(name) = next {
                    self.events.push(name.to_owned());
                    self.carried.push((name.to_owned(), carried(found, position + 2)));
                    if is_sent(found, position + 1) {
                        self.sent.insert(name.to_owned());
                    }
                }
            }
            // `text name = "…"`, or `text name` directly in a library.
            "text" => {
                let is_declared = is_mark(found.get(position + 2), "=") || (self.library.is_some() && depth == 1);
                self.names.extend(next.filter(|_| is_declared).map(str::to_owned));
            }
            "image" if is_mark(found.get(position + 2), "=") && name_of(found.get(position + 3)) == Some("file") => {
                let path = found.get(position + 4);
                self.pictures.extend(written(path).zip(path).map(|(text, token)| (text.to_owned(), token.line)));
            }
            "image" if is_live_document(found, position) => self.documents.extend(next.map(str::to_owned)),
            "permissions" => self.permissions.push(allowed(found.get(position + 1..).unwrap_or_default())),
            _ if matches!(declaring(head), Some(Declaring::Written | Declaring::List)) => {
                if let Some(name) = next {
                    self.names.push(name.to_owned());
                    if declaring(head) == Some(Declaring::List) {
                        self.models.insert(name.to_owned());
                    }
                }
            }
            _ if declaring(head) == Some(Declaring::Owner) => {
                match head {
                    "mount" => self.note_mounts(found.get(position + 1..).unwrap_or_default()),
                    "service" => {
                        let line = found.get(position).map_or(0, |token| token.line);
                        self.services.extend(next.map(|name| (name.to_owned(), line)));
                    }
                    _ => {}
                }
                let statement = found.get(position + 1..statement_end(found, position)).unwrap_or_default();
                let surnames = statement.windows(2).filter(|pair| name_of(pair.first()) == Some("as"));
                let mut owners: Vec<&str> = surnames.filter_map(|pair| name_of(pair.get(1))).collect();
                // The parameters of a `mount` without a surname are names of the scene, not of the engine.
                if owners.is_empty() && head != "mount" {
                    owners.extend(next);
                }
                let first_part = |name: &str| name.split('.').next().unwrap_or_default().to_owned();
                self.engine_owned.extend(owners.into_iter().map(first_part));
            }
            _ => {}
        }
    }

    /// The files of a `mount`, whose words after it are `after`: a value mount lists several, maybe on
    /// several lines.
    fn note_mounts(&mut self, after: &[Token]) {
        let mut depth = 0_usize;
        for token in after {
            match &token.kind {
                Kind::Mark("{") => depth += 1,
                Kind::Mark("}") => depth = depth.saturating_sub(1),
                Kind::Line if depth == 0 => return,
                Kind::Text { written, .. } if extension(written) == Some("plm") => {
                    self.mounts.push((written.clone(), token.line));
                }
                _ => {}
            }
        }
    }
}
