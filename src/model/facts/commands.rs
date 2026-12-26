//! The programs that a project starts, and the script that an interpreter receives among its
//! arguments: `run("sh", { "-c", … })`, `spawn`, `stream.open(…, { spawn = { … } })`, and the
//! `launch "…"` of a scene, which the engine gives to `sh -c`.

use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token, name_of};
use crate::model::facts::luau_code::LuauCode;
use crate::model::facts::luau_project::{Key, Place, Project};
use std::collections::{BTreeMap, BTreeSet};

/// The programs that run a text given after an option, with the letter of that option.
const INTERPRETERS: [(&str, &str); 10] = [
    ("sh", "c"),
    ("bash", "c"),
    ("dash", "c"),
    ("zsh", "c"),
    ("fish", "c"),
    ("python", "c"),
    ("node", "ep"),
    ("nodejs", "ep"),
    ("perl", "eE"),
    ("lua", "e"),
];

/// How many of them, from the first, read a shell script.
const SHELLS: usize = 5;

/// The short options that take the next argument.
const VALUED: [&str; 5] = ["-o", "+o", "-O", "-W", "-X"];

/// A program that runs a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) struct Interpreter {
    pub name: &'static str,
    /// The letters of the options that a script follows.
    letters: &'static str,
    pub is_shell: bool,
}

impl Interpreter {
    /// The interpreter that `program` names, its folder and its version left out.
    pub(in crate::model) fn named(program: &str) -> Option<Self> {
        let name = program.rsplit('/').next()?;
        let name = name.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == '.');
        let rank = INTERPRETERS.iter().position(|(known, _)| *known == name)?;
        let &(name, letters) = INTERPRETERS.get(rank)?;
        Some(Self { name, letters, is_shell: rank < SHELLS })
    }

    /// Whether `option` takes the next argument.
    pub(in crate::model) fn is_valued(option: &str) -> bool {
        VALUED.contains(&option)
    }

    /// Whether `option` announces a script.
    pub(in crate::model) fn takes_script(self, option: &str) -> bool {
        if matches!(option, "--eval" | "--print" | "--command") {
            return true;
        }
        let Some(letters) = option.strip_prefix('-').filter(|rest| !rest.starts_with('-')) else { return false };
        if self.letters == "c" { letters.contains('c') } else { letters.ends_with(|last| self.letters.contains(last)) }
    }
}

/// What an interpreter receives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::model) enum Script {
    /// The expression that gives the script, and the option before it.
    Given(Place, String),
    /// The arguments cannot be read: the expression that gives them.
    Unread(String),
}

/// A program that the logic starts.
#[derive(Debug)]
pub(in crate::model) struct Start {
    /// The number of the file among the logic.
    pub file: usize,
    pub line: usize,
    /// The program, as the code writes it.
    pub program: String,
    /// Its arguments, a list for each way to make them, or the expression that gives them when it cannot
    /// be read.
    pub lists: Result<Vec<Vec<Place>>, String>,
}

impl Start {
    /// The interpreter that the program is.
    pub(in crate::model) fn interpreter(&self) -> Option<Interpreter> {
        Interpreter::named(&self.program)
    }

    /// What `interpreter`, the program, receives to run.
    pub(in crate::model) fn scripts(&self, project: &Project<'_, '_>, interpreter: Interpreter) -> Vec<Script> {
        let Some(code) = project.code(self.file) else { return Vec::new() };
        match &self.lists {
            Err(arguments) => vec![Script::Unread(arguments.clone())],
            Ok(lists) => {
                let scripts = lists.iter().filter_map(|list| script_of(code, interpreter, list));
                scripts.map(|(place, option)| Script::Given(place, option)).collect()
            }
        }
    }
}

/// Where a program and its arguments are written; no arguments when none is given.
type Started = (Place, Option<Place>);

/// The program and the arguments of the call whose name is at `word`, one of `runners`.
fn started_by(project: &Project<'_, '_>, file: usize, code: &LuauCode<'_>, word: usize) -> Option<Started> {
    if code.text(word + 1) == "(" {
        let (items, _) = project.items(file, word + 1)?;
        return Some((*items.first()?, items.get(1).copied()));
    }
    // `pcall(run, "sh", …)`
    let is_passed = code.text(word + 1) == "," && code.before(word) == "(";
    let open = word.checked_sub(1).filter(|&open| is_passed && code.before(open) == "pcall")?;
    let (items, _) = project.items(file, open)?;
    Some((*items.get(1)?, items.get(2).copied()))
}

/// The program and the arguments of `stream.open(name, { spawn = { … } })`, whose `open` is at `word`.
fn streamed_by(
    project: &Project<'_, '_>,
    file: usize,
    code: &LuauCode<'_>,
    word: usize,
) -> Option<(Place, Vec<Place>)> {
    let is_stream = code.before(word) == "." && word.checked_sub(1).is_some_and(|dot| code.before(dot) == "stream");
    let (items, _) = project.items(file, word + 1).filter(|_| is_stream && code.text(word + 1) == "(")?;
    let table = items.get(1).filter(|table| code.text(table.from) == "{")?;
    let spawned = project.entries((file, table.from)).iter().find(|entry| entry.key == Key::Name("spawn"))?;
    let mut words = project.lists(spawned.place)?.into_iter().next()?.into_iter();
    Some((words.next()?, words.collect()))
}

/// The script among `arguments`, and the option before it.
fn script_of(code: &LuauCode<'_>, interpreter: Interpreter, arguments: &[Place]) -> Option<(Place, String)> {
    let mut is_value = false;
    for (rank, place) in arguments.iter().enumerate() {
        let Some(written) = code.name_in(place.from, place.to) else {
            is_value = false;
            continue;
        };
        if interpreter.takes_script(written) && !is_value {
            return Some((*arguments.get(rank + 1)?, written.to_owned()));
        }
        if !is_value && !written.starts_with(['-', '+']) {
            // The file to run: what follows is for it.
            return None;
        }
        is_value = !is_value && Interpreter::is_valued(written);
    }
    None
}

/// The programs that the logic of `project` starts through one of `runners`, when they are written.
pub(in crate::model) fn starts(project: &Project<'_, '_>, runners: &BTreeSet<String>) -> Vec<Start> {
    let mut found = Vec::new();
    for (file, code) in project.files() {
        let named = |place: Place| code.name_in(place.from, place.to).map(str::to_owned);
        for word in 0..code.count() {
            let name = code.text(word);
            let line = code.line(word);
            if name == "open"
                && let Some((program, arguments)) = streamed_by(project, file, code, word)
            {
                found.extend(named(program).map(|program| Start { file, line, program, lists: Ok(vec![arguments]) }));
            }
            if !runners.contains(name) || code.before(word) == "function" {
                continue;
            }
            let Some((program, Some(arguments))) = started_by(project, file, code, word) else { continue };
            let Some(program) = named(program) else { continue };
            let lists = project.lists(arguments).ok_or_else(|| code.expression(arguments.from, arguments.to));
            found.push(Start { file, line, program, lists });
        }
    }
    found
}

/// The line and the command of each `launch` of the scene of `tree`.
pub(in crate::model) fn launches<'tree>(tree: &'tree Tree<'_>) -> impl Iterator<Item = (usize, &'tree Kind)> {
    let pairs = tree.words.iter().zip(tree.words.iter().skip(1));
    pairs.filter(|(word, _)| name_of(Some(word)) == Some("launch")).map(|(_, command)| (command.line, &command.kind))
}

/// What the scenes say of a name that a text may show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::model) enum Shown {
    Number,
    Text,
}

/// The names that the scenes declare, by what they hold; one declared both ways is a text.
#[derive(Debug, Default)]
pub(in crate::model) struct ShownNames<'scene>(BTreeMap<&'scene str, Shown>);

impl<'scene> ShownNames<'scene> {
    /// Adds what the scene of `tree` declares.
    pub(in crate::model) fn add(&mut self, tree: &'scene Tree<'_>) {
        for (position, token) in tree.words.iter().enumerate() {
            let Some(head) = name_of(Some(token)) else { continue };
            let next = tree.words.get(position + 1);
            let declared = match (head, name_of(next)) {
                ("fact" | "prop" | "pose", Some(name)) => Some((name, Shown::Number)),
                ("text", Some(name)) => Some((name, Shown::Text)),
                _ if next.is_some_and(|next| next.kind == Kind::Mark(":")) => {
                    match name_of(tree.words.get(position + 2)) {
                        Some("number" | "bool") => Some((head, Shown::Number)),
                        Some("text") => Some((head, Shown::Text)),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some((name, shown)) = declared {
                let known = self.0.entry(name).or_insert(shown);
                if shown == Shown::Text {
                    *known = shown;
                }
            }
        }
    }

    /// What the hole made of `tokens` shows; nothing when no scene declares its names.
    fn shown(&self, tokens: &[Token]) -> Option<Shown> {
        let names = tokens.iter().filter_map(|token| name_of(Some(token)));
        let known = names.filter_map(|name| name.rsplit('.').find_map(|part| self.0.get(part)));
        known.copied().reduce(|one, other| if one == Shown::Text { one } else { other })
    }
}

/// A `launch` whose command holds something else than what is written and numbers.
#[derive(Debug)]
pub(in crate::model) struct Launched {
    pub line: usize,
    /// The command, as written.
    pub command: String,
    /// Whether the hole holds a text for certain, among other words of the command.
    pub is_sure: bool,
}

/// The `launch` of the scene of `tree` that hold a text, or something unknown to `names`.
pub(in crate::model) fn launched(tree: &Tree<'_>, names: &ShownNames<'_>) -> Vec<Launched> {
    let mut found = Vec::new();
    for (line, command) in launches(tree) {
        let Kind::Text { written, holes } = command else { continue };
        let shown = names.shown(holes);
        if holes.is_empty() || shown == Some(Shown::Number) {
            continue;
        }
        let command = written.trim();
        let is_alone = command.starts_with('{') && command.find('}') == Some(command.len() - 1);
        found.push(Launched { line, command: command.to_owned(), is_sure: shown == Some(Shown::Text) && !is_alone });
    }
    found
}
