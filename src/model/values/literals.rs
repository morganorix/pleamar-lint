//! The literal values a `.plm` file writes (colours, durations, text sizes) and the values it names
//! with a `let`. Only the places where the language takes a name are told as nameable.

use crate::core::plm::{Kind, Token, is_mark, name_of, written};
use std::collections::{BTreeMap, BTreeSet};

/// The properties that take a colour, each tried with a name in `pleamar --check`.
const COLOUR_PROPERTIES: [&str; 10] =
    ["border", "caret", "color", "colors", "fill", "glow", "gradient", "outline", "selection", "shadow"];

/// The elements whose `size:` is the size of a text.
const TEXT_ELEMENTS: [&str; 2] = ["input", "text"];

/// The words after which the language only takes a written duration.
const LITERAL_ONLY_AFTER: [&str; 6] = ["after", "every", "for", "hold", "keep", "wait"];

/// The marks that make what is around them a calculation.
const OPERATORS: [&str; 10] = ["+", "-", "*", "/", "<", ">", "<=", ">=", "==", "!="];

/// How many lines at the top of a file may say that it is generated.
const HEADER_LINES: usize = 10;

/// The words with which a file says that it is generated.
const GENERATED_WORDS: [&str; 2] = ["generated", "do not edit"];

/// The sorts of values that are judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sort {
    /// A colour (`#fff`).
    Colour,
    /// A duration (`200ms`).
    Duration,
    /// The `size:` of a text.
    TextSize,
}

impl Sort {
    /// Every sort, in the order they are told.
    pub const ALL: [Self; 3] = [Self::Colour, Self::Duration, Self::TextSize];

    /// Its name in the output.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Colour => "colour",
            Self::Duration => "duration",
            Self::TextSize => "text size",
        }
    }
}

/// A value, whatever way it is written: the colour as `rrggbbaa`, the duration in microseconds,
/// the size in thousandths.
pub(in crate::model) type Key = u64;

/// A literal written outside every `let` and `spring`.
#[derive(Debug, Clone)]
pub(in crate::model) struct Literal {
    pub sort: Sort,
    pub key: Key,
    pub written: String,
    pub line: usize,
    /// The property or the call that holds it.
    pub role: String,
    /// The component it is in.
    pub component: Option<String>,
    /// Whether the language takes a name there.
    pub nameable: bool,
}

/// A `let` outside components whose value is one literal. A number is a text size only when a text
/// reads it.
#[derive(Debug, Clone)]
pub(in crate::model) struct Named {
    pub sort: Sort,
    pub key: Key,
    pub name: String,
    pub line: usize,
}

/// A `let` or a `spring`, wherever it is written.
#[derive(Debug, Clone)]
pub(in crate::model) struct Declaration {
    pub name: String,
    pub line: usize,
    /// The component it is in.
    pub component: Option<String>,
    pub is_spring: bool,
    /// What it holds, as written.
    pub shown: String,
    /// What it holds in one way of writing it.
    pub canonical: String,
    /// Whether only written values make it: two of them that look alike are alike.
    pub is_literal: bool,
}

/// What one file writes.
#[derive(Debug, Default)]
pub(in crate::model) struct Written {
    pub literals: Vec<Literal>,
    pub named: Vec<Named>,
    /// The names that a `size:` of a text reads.
    pub sizes_read: BTreeSet<String>,
    /// Every name a `let` outside components declares, with its value when it is one literal.
    pub declared: BTreeMap<String, Option<(Sort, Key)>>,
    /// Every `let` and `spring`, those of components included.
    pub declarations: Vec<Declaration>,
    /// The paths it imports without a surname: their names are read as written there.
    pub imports: BTreeSet<String>,
    /// Its header says that a program writes it.
    pub is_generated: bool,
    /// `library Name strict`.
    pub is_strict: bool,
    /// It declares a `library`.
    pub is_library: bool,
    /// The paths it imports, as written.
    pub joins: BTreeSet<String>,
}

/// The key of the colour written `#…`, and nothing when it is not one.
fn colour_key(written: &str) -> Option<Key> {
    let digits = written.strip_prefix('#')?;
    let full: String = match digits.len() {
        3 | 4 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
        6 | 8 => digits.to_owned(),
        _ => return None,
    };
    let full = if full.len() == 6 { format!("{full}ff") } else { full };
    full.chars().try_fold(0, |total, digit| digit.to_digit(16).map(|digit| total * 16 + Key::from(digit)))
}

/// The number that `text` writes, in units of a thousandth, without rounding through a float.
pub(in crate::model) fn thousandths(text: &str) -> Option<Key> {
    let (whole, decimals) = text.split_once('.').unwrap_or((text, ""));
    let decimals: String = decimals.chars().chain("000".chars()).take(3).collect();
    whole.parse::<Key>().ok()?.checked_mul(1000)?.checked_add(decimals.parse().ok()?)
}

/// The microseconds of a duration (`200ms`, `1.5s`).
fn duration_key(written: &str) -> Option<Key> {
    if let Some(number) = written.strip_suffix("ms") {
        thousandths(number)
    } else {
        thousandths(written.strip_suffix('s')?)?.checked_mul(1000)
    }
}

/// The value of one token: a colour or a duration.
fn value_of(token: &Token) -> Option<(Sort, Key, &str)> {
    match &token.kind {
        Kind::Colour(written) => Some((Sort::Colour, colour_key(written)?, written)),
        Kind::Number(written) => Some((Sort::Duration, duration_key(written)?, written)),
        _ => None,
    }
}

/// The size a number writes (`14`, `12.5`, `14px`).
fn size_of(token: &Token) -> Option<(Key, &str)> {
    match &token.kind {
        Kind::Number(written) => Some((thousandths(written.strip_suffix("px").unwrap_or(written))?, written.as_str())),
        _ => None,
    }
}

/// A token as written.
fn text_of(token: &Token) -> String {
    match &token.kind {
        Kind::Name(text) | Kind::Colour(text) | Kind::Number(text) => text.clone(),
        Kind::Text { written, .. } => format!("\"{written}\""),
        Kind::Mark(mark) => (*mark).to_owned(),
        Kind::Line => String::new(),
    }
}

/// Tokens as one would write them: no space inside a call.
fn shown_of(value: &[Token]) -> String {
    let mut shown = String::new();
    let mut before: Option<&Token> = None;
    for token in value {
        let is_call = is_mark(Some(token), "(") && name_of(before).is_some();
        let sticks = is_call || is_mark(before, "(") || is_mark(Some(token), ")") || is_mark(Some(token), ",");
        if before.is_some() && !sticks {
            shown.push(' ');
        }
        shown.push_str(&text_of(token));
        before = Some(token);
    }
    shown
}

/// A token in one way of writing it.
fn canonical_of(token: &Token) -> String {
    match &token.kind {
        Kind::Colour(written) => colour_key(written).map_or_else(|| written.clone(), |key| format!("#{key:08x}")),
        Kind::Number(written) => duration_key(written)
            .map(|key| format!("{key}us"))
            .or_else(|| size_of(token).map(|(key, _)| format!("{key}m")))
            .unwrap_or_else(|| written.clone()),
        _ => text_of(token),
    }
}

/// Whether the value is one that is no choice of design: no time at all, a colour that shows
/// nothing, a text of no size.
pub(in crate::model) fn is_neutral(sort: Sort, key: Key) -> bool {
    match sort {
        Sort::Colour => key.trailing_zeros() >= 8,
        Sort::Duration | Sort::TextSize => key == 0,
    }
}

/// The names that open the parentheses around each token of a statement, the innermost.
fn callers_of(statement: &[Token]) -> Vec<Option<&str>> {
    let mut open: Vec<Option<&str>> = Vec::new();
    let mut found = Vec::with_capacity(statement.len());
    for (position, token) in statement.iter().enumerate() {
        match token.kind {
            Kind::Mark("(") => {
                open.push(position.checked_sub(1).and_then(|before| name_of(statement.get(before))));
            }
            Kind::Mark(")") => {
                open.pop();
            }
            _ => {}
        }
        found.push(open.last().copied().flatten());
    }
    found
}

/// Whether the duration at `position` is part of a calculation, where a name may stand for it.
fn is_calculated(statement: &[Token], position: usize, callers: &[Option<&str>]) -> bool {
    let before = position.checked_sub(1).and_then(|before| statement.get(before));
    let after = statement.get(position + 1);
    let is_literal_only = is_mark(before, "~")
        || is_mark(before, "..")
        || is_mark(after, "..")
        || name_of(before).is_some_and(|word| LITERAL_ONLY_AFTER.contains(&word));
    if is_literal_only {
        return false;
    }
    let is_operand = OPERATORS.iter().any(|mark| is_mark(before, mark) || is_mark(after, mark));
    let is_argument = callers.get(position).copied().flatten().is_some_and(|name| name != "spring")
        && (is_mark(before, "(") || is_mark(before, ","));
    is_operand || is_argument
}

/// Whether `let name = …` holds more than one written value: what it writes is then counted as
/// anywhere else. A `let` whose whole value is one literal is the name of it.
fn is_calculation(statement: &[Token]) -> bool {
    let value = statement.get(3..).unwrap_or_default();
    let one = match value {
        [token] => Some(token),
        [minus, token] if is_mark(Some(minus), "-") => Some(token),
        _ => None,
    };
    is_mark(statement.get(2), "=") && !value.is_empty() && one.and_then(value_of).is_none()
}

/// The reading of one file.
struct Walk<'components> {
    components: &'components BTreeSet<&'components str>,
    /// The first word and the component of each open block.
    blocks: Vec<(String, Option<String>)>,
    found: Written,
}

impl Walk<'_> {
    fn component(&self) -> Option<String> {
        self.blocks.last().and_then(|(_, component)| component.clone())
    }

    /// `let name = value` outside every component.
    fn declare(&mut self, statement: &[Token]) {
        let Some(name) = name_of(statement.get(1)) else { return };
        if !is_mark(statement.get(2), "=") {
            return;
        }
        let value = statement.get(3..).unwrap_or_default();
        let one = match value {
            [token] => value_of(token)
                .map(|(sort, key, _)| (sort, key))
                .or_else(|| size_of(token).map(|(key, _)| (Sort::TextSize, key))),
            _ => None,
        };
        self.found.declared.insert(name.to_owned(), one);
        if let Some((sort, key)) = one {
            let line = statement.first().map_or(0, |token| token.line);
            self.found.named.push(Named { sort, key, name: name.to_owned(), line });
        }
    }

    /// `let name = …` or `spring name = …`, in a component or not.
    fn record(&mut self, statement: &[Token], is_spring: bool) {
        let Some(name) = name_of(statement.get(1)) else { return };
        if !is_mark(statement.get(2), "=") {
            return;
        }
        let value = statement.get(3..).unwrap_or_default();
        let shown = shown_of(value);
        let canonical: Vec<String> = value.iter().map(canonical_of).collect();
        let is_literal = !value.is_empty()
            && value
                .iter()
                .all(|token| matches!(token.kind, Kind::Colour(_) | Kind::Number(_) | Kind::Mark("," | "-")));
        self.found.declarations.push(Declaration {
            name: name.to_owned(),
            line: statement.first().map_or(0, |token| token.line),
            component: self.component(),
            is_spring,
            shown,
            canonical: canonical.join(" "),
            is_literal,
        });
    }

    /// The literals of a statement whose first word is `head`.
    fn literals(&mut self, head: &str, statement: &[Token]) {
        let property = is_mark(statement.get(1), ":");
        let component = if head == "component" && !property {
            name_of(statement.get(1)).map(str::to_owned)
        } else {
            self.component()
        };
        let last = head.rsplit('.').next().unwrap_or_default();
        let is_call = !property
            && (self.components.contains(last)
                || (last.starts_with(char::is_uppercase) && is_mark(statement.get(1), "(")));
        let takes_colour =
            (property && COLOUR_PROPERTIES.contains(&head)) || head == "component" || head == "let" || is_call;
        let callers = callers_of(statement);
        for (position, token) in statement.iter().enumerate() {
            let Some((sort, key, text)) = value_of(token) else { continue };
            if sort == Sort::Colour && !takes_colour {
                continue;
            }
            let nameable = sort == Sort::Colour
                || (head == "component" && is_mark(position.checked_sub(1).and_then(|at| statement.get(at)), "="))
                || is_calculated(statement, position, &callers);
            self.found.literals.push(Literal {
                sort,
                key,
                written: text.to_owned(),
                line: token.line,
                role: head.to_owned(),
                component: component.clone(),
                nameable,
            });
        }
        let in_text = self.blocks.last().is_some_and(|(head, _)| TEXT_ELEMENTS.contains(&head.as_str()));
        if property && head == "size" && in_text && statement.len() == 3 {
            let Some(token) = statement.get(2) else { return };
            if let Some(name) = name_of(Some(token)) {
                self.found.sizes_read.insert(name.to_owned());
            } else if let Some((key, text)) = size_of(token) {
                self.found.literals.push(Literal {
                    sort: Sort::TextSize,
                    key,
                    written: text.to_owned(),
                    line: token.line,
                    role: head.to_owned(),
                    component,
                    nameable: true,
                });
            }
        }
    }

    fn statement(&mut self, statement: &[Token], ends: Option<&str>) {
        let head = name_of(statement.first()).unwrap_or_default();
        let property = is_mark(statement.get(1), ":");
        match head {
            "let" if !property => {
                self.record(statement, false);
                if self.component().is_none() {
                    self.declare(statement);
                }
                if is_calculation(statement) {
                    self.literals(head, statement);
                }
            }
            "spring" if !property => self.record(statement, true),
            "import" if !property => {
                if name_of(statement.get(2)) != Some("as") {
                    self.found.imports.extend(written(statement.get(1)).map(str::to_owned));
                }
                self.found.joins.extend(written(statement.get(1)).map(str::to_owned));
            }
            "library" if !property => {
                self.found.is_library = true;
                self.found.is_strict = name_of(statement.get(2)) == Some("strict");
            }
            _ => self.literals(head, statement),
        }
        match ends {
            Some("{") => {
                let component = if head == "component" && !property {
                    name_of(statement.get(1)).map(str::to_owned)
                } else {
                    self.component()
                };
                self.blocks.push((head.to_owned(), component));
            }
            Some("}") => {
                self.blocks.pop();
            }
            _ => {}
        }
    }
}

/// Whether the header of a file says that a program writes it.
pub(in crate::model) fn says_generated(text: &str) -> bool {
    text.lines().take(HEADER_LINES).map(str::trim_start).filter(|line| line.starts_with("//")).any(|line| {
        let line = line.to_lowercase();
        GENERATED_WORDS.iter().any(|word| line.contains(word))
    })
}

/// What the file whose text is `text`, cut into `statements`, writes; `components` are the names a
/// call may have.
pub(in crate::model) fn written_by(
    text: &str,
    statements: &[(Vec<Token>, Option<&'static str>)],
    components: &BTreeSet<&str>,
) -> Written {
    let mut walk = Walk { components, blocks: Vec::new(), found: Written::default() };
    for (statement, ends) in statements {
        walk.statement(statement, *ends);
    }
    walk.found.is_generated = says_generated(text);
    walk.found
}
