//! `unknown-name`: a name that the engine takes without a word although nothing has it. A key that no
//! keyboard gives (`on key Page_Up`, `held("A")`) is a fault: the rule never runs. The logic that names a
//! zone, a field, a service, an action, an option or a state which neither the scenes nor the engine have is
//! asked about, with the closest name.

use crate::core::path::extension;
use crate::core::plm::{Kind, Token, is_mark, name_of};
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::engine_calls::{Called, Named, engine_calls, texts};
use crate::model::facts::engine_names::{
    ACTIONS, LISTS, MICROPHONE_STATES, Misnamed, OPTIONS, PICTURE_OPTIONS, WATCHED, misnamed_alone,
    misnamed_combination,
};
use crate::model::facts::luau_code::{LuauCode, content};
use crate::model::facts::luau_project::{Key, Place, Project};
use crate::model::facts::names::{Declaration, SceneNames, closest};
use crate::model::facts::said::HOLE;
use crate::model::facts::typed_fields::{elements, handlers};
use crate::model::finding::LineFinding;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::compiled;
use crate::model::source::Source;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

/// Name of the kind of rule.
pub const NAME: &str = "unknown-name";

/// The events of a zone, before its name (`src/logic_luau.rs` of pleamar 0.9.0-exp.17).
const ZONE_EVENTS: [&str; 6] = ["press", "release", "enter", "leave", "scroll", "drop"];

/// The events of a field, before its name; `text` is also the one of a text that the scene declares.
const FIELD_EVENTS: [&str; 3] = ["text", "submit", "paste"];

/// An image inside a text, and what is said of it between braces.
static PICTURE: LazyLock<Regex> = LazyLock::new(|| compiled(r"!\[[^\]]*\]\([^)]*\)\{([^{}]*)\}"));

/// The fields of the lists that the scenes declare, by their name.
type Models<'run> = BTreeMap<&'run str, BTreeSet<&'run str>>;

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnknownName;

impl Configurable for UnknownName {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// `head`, then the name that is likely meant, as a question.
fn asked(line: usize, head: &str, meant: Option<String>) -> LineFinding {
    let question = match meant {
        Some(name) => format!("is `{name}` the one meant?"),
        None => "is the name right?".to_owned(),
    };
    LineFinding::doubt(line, format!("{head}: {question}"))
}

/// What is said of `written`, a key that never comes under this name.
fn key_message(written: &str, wrong: &Misnamed) -> String {
    let what = format!("`{written}` never happens: {}", wrong.reason);
    match &wrong.right {
        Some(right) => format!("{what}; write `{right}`"),
        None => format!("{what}; run the scene with `PLEAMAR_DEBUG_KEYS=1` to see the name of each key"),
    }
}

/// The key written from `start`, with its modifiers: `Ctrl+Shift+k`.
fn key_at(words: &[Token], start: usize) -> Option<String> {
    let mut written = String::new();
    let mut position = start;
    loop {
        match &words.get(position)?.kind {
            Kind::Name(name) => written.push_str(name),
            Kind::Number(digits) => written.push_str(digits),
            _ => return None,
        }
        if !is_mark(words.get(position + 1), "+") {
            return Some(written);
        }
        written.push('+');
        position += 2;
    }
}

/// The rules of a scene on a key that no keyboard gives.
fn scene_keys(words: &[Token]) -> Vec<LineFinding> {
    let rules = words.windows(2).enumerate().filter_map(|(start, pair)| {
        let [on, trigger] = pair else { return None };
        if name_of(Some(on)) != Some("on") {
            return None;
        }
        let trigger_name = name_of(Some(trigger)).filter(|name| matches!(*name, "key" | "keyup"))?;
        let written = key_at(words, start + 2).filter(|written| !written.contains(HOLE))?;
        let wrong =
            if trigger_name == "key" { misnamed_combination(&written) } else { misnamed_alone(&written, false) }?;
        Some(LineFinding::new(on.line, key_message(&written, &wrong)))
    });
    rules.collect()
}

/// The options that the engine does not read after the images of `text`.
fn picture_options(line: usize, text: &str) -> Vec<LineFinding> {
    let options = PICTURE.captures_iter(text).filter_map(|found| found.get(1)).flat_map(|inside| {
        let words = inside.as_str().split(|letter: char| letter.is_whitespace() || matches!(letter, ',' | ';'));
        words.filter_map(|word| word.split_once(['=', ':'])).map(|(name, _)| name.trim())
    });
    let unknown = options.filter(|name| !name.is_empty() && !PICTURE_OPTIONS.contains(name));
    let told = unknown.map(|name| {
        let head = format!("an image in a text has no option `{name}`, which is left out");
        asked(line, &head, closest(name, PICTURE_OPTIONS.iter().copied()))
    });
    told.collect()
}

/// What one scene says by itself: its keys, the options of its images, the fields it takes from services.
fn scene_findings(read: &ReadFile<'_>, models: &Models<'_>) -> Vec<LineFinding> {
    let tree = read.scene();
    let mut findings = scene_keys(&tree.words);
    for (word, span) in tree.words.iter().zip(&tree.spans) {
        if matches!(word.kind, Kind::Text { .. }) {
            findings.extend(picture_options(word.line, tree.text.get(span.clone()).unwrap_or_default()));
        }
    }
    for element in elements(tree) {
        let mut words = element.words();
        let (Some("service"), Some(service)) = (words.next(), words.next()) else { continue };
        for (_, list, given) in LISTS.iter().filter(|(owner, _, _)| *owner == service) {
            let Some((model, fields)) = element.word(list).and_then(|model| models.get_key_value(model)) else {
                continue;
            };
            // A field of the scene's own is right: only one that looks like a field of the service is asked about.
            for field in fields.iter().filter(|field| !given.contains(field)) {
                let left = given.iter().copied().filter(|name| !fields.contains(name));
                let Some(meant) = closest(field, left) else { continue };
                let head = format!("`{service}` gives no `{field}` to `{model}`, where it stays as it is declared");
                findings.push(asked(element.line(), &head, Some(meant)));
            }
        }
    }
    findings
}

/// The lists that the scenes declare; without those whose fields come from another file.
fn models<'run>(reads: &'run [Arc<ReadFile<'_>>]) -> Models<'run> {
    let mut models = Models::new();
    let mut unread = BTreeSet::new();
    for read in reads.iter().filter(|read| extension(read.source().path) == Some("plm")) {
        for element in elements(read.scene()) {
            let mut words = element.words();
            let (Some("model"), Some(name)) = (words.next(), words.next()) else { continue };
            if element.inside().iter().any(|word| name_of(Some(word)) == Some("include")) {
                unread.insert(name);
            }
            models.entry(name).or_default().extend(element.properties());
        }
    }
    models.retain(|name, fields| !unread.contains(name) && !fields.is_empty());
    models
}

/// What the logic names, looked for in the scenes and in the engine.
struct Reader<'run, 'code, 'text> {
    project: &'run Project<'code, 'text>,
    scene: &'run SceneNames,
    models: &'run Models<'run>,
}

impl Reader<'_, '_, '_> {
    /// What is said of a text that is not one of `names`.
    fn among(&self, place: Place, names: &[&str], what: &str) -> Vec<(usize, LineFinding)> {
        let unknown = texts(self.project, place).into_iter().filter(|one| !names.contains(&one.text.as_str()));
        let told = unknown.map(|one| {
            let head = format!("the engine has no {what} `{}`", one.text);
            (one.file, asked(one.line, &head, closest(&one.text, names.iter().copied())))
        });
        told.collect()
    }

    /// What is said of an event of a zone or of a field, whose name nothing has.
    fn event(&self, one: &Named) -> Option<LineFinding> {
        let (event, name) = one.text.split_once(':')?;
        let is_zone = ZONE_EVENTS.contains(&event);
        let (sort, found) = if is_zone {
            ("zone nor shape", self.scene.find_zone(name))
        } else if FIELD_EVENTS.contains(&event) {
            let is_text = event == "text" && self.scene.find(name) != Declaration::Unknown;
            let found = if is_text { Declaration::Known } else { self.scene.find_field(name) };
            ("field", found)
        } else {
            return None;
        };
        (found == Declaration::Unknown).then(|| {
            let head = format!("`{}` is listened to, but no scene file has a {sort} `{name}`", one.text);
            let meant = if is_zone { closest(name, self.scene.shapes()) } else { closest(name, self.scene.fields()) };
            asked(one.line, &head, meant)
        })
    }

    /// What is said of a call of the engine.
    fn call(&self, call: &Called) -> Vec<(usize, LineFinding)> {
        let Some(&first) = call.items.first() else { return Vec::new() };
        match call.function.as_str() {
            "sys.call" | "sys.ask" => self.among(first, ACTIONS, "action"),
            "sys.watch" => {
                let found = self.among(first, WATCHED, "service");
                let is_folder = texts(self.project, first).iter().any(|one| one.text.starts_with("files:"));
                if is_folder { Vec::new() } else { found }
            }
            "held" => {
                let keys = texts(self.project, first).into_iter().filter_map(|one| {
                    let message = key_message(&one.text, &misnamed_alone(&one.text, true)?);
                    let is_sure = one.is_sure;
                    let finding = if is_sure { LineFinding::new } else { LineFinding::doubt };
                    Some((one.file, finding(one.line, message)))
                });
                keys.collect()
            }
            "focus" => {
                let unknown = texts(self.project, first)
                    .into_iter()
                    .filter(|one| !one.text.is_empty() && self.scene.find_field(&one.text) == Declaration::Unknown);
                let told = unknown.map(|one| {
                    let head = format!("`{}` is given the keyboard, but no scene file has this field", one.text);
                    (one.file, asked(one.line, &head, closest(&one.text, self.scene.fields())))
                });
                told.collect()
            }
            "on" => {
                let events = texts(self.project, first);
                events.iter().filter_map(|one| Some((one.file, self.event(one)?))).collect()
            }
            function => self.options(function, &call.items),
        }
    }

    /// The options that `function` does not read.
    fn options(&self, function: &str, items: &[Place]) -> Vec<(usize, LineFinding)> {
        let Some((_, rank, known)) = OPTIONS.iter().find(|(name, _, _)| *name == function) else { return Vec::new() };
        let Some(&table) = items.get(*rank) else { return Vec::new() };
        let unknown = self.keys(table).into_iter().filter(|(_, _, name)| !known.contains(name));
        let told = unknown.map(|(file, line, name)| {
            let head = format!("`{function}` has no option `{name}`, which is left out");
            (file, asked(line, &head, closest(name, known.iter().copied())))
        });
        told.collect()
    }

    /// The names written in the tables at `place`, with their file and their line.
    fn keys(&self, place: Place) -> Vec<(usize, usize, &str)> {
        let tables = self.project.known_tables(place).unwrap_or_default();
        let entries = tables.into_iter().flat_map(|table| self.project.entries(table));
        let named = entries.filter_map(|entry| match entry.key {
            Key::Name(name) => {
                Some((entry.place.file, self.project.code(entry.place.file)?.line(entry.place.from), name))
            }
            Key::Rank | Key::Other => None,
        });
        named.collect()
    }

    /// The states of the microphone that `function`, given to `on("microphone", …)`, compares with its own.
    fn states(&self, function: Place) -> Vec<(usize, LineFinding)> {
        let Some(code) = self.project.code(function.file) else { return Vec::new() };
        if code.text(function.from) != "function" || code.text(function.from + 1) != "(" {
            return Vec::new();
        }
        let given = code.text(function.from + 2);
        // `function()`: nothing is given to it.
        if given == ")" {
            return Vec::new();
        }
        let is_state =
            |index: usize| code.text(index) == given && code.text(index + 1) == "." && code.text(index + 2) == "state";
        let compared = (function.from..function.to).filter(|&index| is_state(index)).filter_map(|index| {
            let is_compared = matches!(code.text(index + 3), "==" | "~=");
            let state = content(code.text(index + 4)).filter(|_| is_compared)?;
            let head = format!("the microphone is never in the state `{state}`");
            let is_known = MICROPHONE_STATES.contains(&state);
            (!is_known).then(|| {
                let finding = match closest(state, MICROPHONE_STATES.iter().copied()) {
                    Some(meant) => asked(code.line(index), &head, Some(meant)),
                    None => LineFinding::doubt(
                        code.line(index),
                        format!("{head}, only `{}`: which one is meant?", MICROPHONE_STATES.join("`, `")),
                    ),
                };
                (function.file, finding)
            })
        });
        compared.collect()
    }

    /// The rows written in `model.name = { … }` with a field that is one of the list but for a letter or two.
    /// A row may hold more than the scene shows, so that a name unlike any is right.
    fn rows(&self, file: usize, code: &LuauCode<'_>) -> Vec<(usize, LineFinding)> {
        let mut findings = Vec::new();
        for (index, name) in (0..code.count()).filter_map(|index| Some((index, written_model(code, index)?))) {
            let is_own = self.project.blocks(file).is_none_or(|blocks| blocks.bound_at(code, index).is_some());
            // `Weather.hours` is the list `hours` of what is called `Weather`.
            let short = name.rsplit('.').next().unwrap_or(name);
            let Some(fields) = self.models.get(name).or_else(|| self.models.get(short)).filter(|_| !is_own) else {
                continue;
            };
            let after = if code.text(index + 1) == "." { index + 4 } else { index + 5 };
            let rows = self.project.expression(file, after).and_then(|place| self.project.known_tables(place));
            for row in rows.unwrap_or_default().into_iter().flat_map(|table| self.project.entries(table)) {
                let keys = self.keys(row.place);
                let written: BTreeSet<&str> = keys.iter().map(|(_, _, key)| *key).collect();
                for (file, line, key) in keys.iter().filter(|(_, _, key)| !fields.contains(key)) {
                    let left = fields.iter().copied().filter(|field| !written.contains(field));
                    let Some(meant) = closest(key, left) else { continue };
                    let head = format!("the list `{name}` has no field `{key}`, which the scene does not see");
                    findings.push((*file, asked(*line, &head, Some(meant))));
                }
            }
        }
        findings
    }
}

/// The list that `model.name = …` or `model["name"] = …` writes at `index`.
fn written_model<'text>(code: &LuauCode<'text>, index: usize) -> Option<&'text str> {
    if code.text(index) != "model" || code.is_field(index) {
        return None;
    }
    let (name, end) = match code.text(index + 1) {
        "." => (code.text(index + 2), index + 3),
        "[" if code.text(index + 3) == "]" => (content(code.text(index + 2))?, index + 4),
        _ => return None,
    };
    (code.text(end) == "=").then_some(name)
}

impl Rule for UnknownName {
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
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for UnknownName {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let scene = SceneNames::read(&reads, maps.installed());
        let models = models(&reads);
        let mut findings: Vec<(usize, LineFinding)> = Vec::new();
        for (file, read) in reads.iter().enumerate() {
            if extension(read.source().path) == Some("plm") {
                findings.extend(scene_findings(read, &models).into_iter().map(|finding| (file, finding)));
            }
        }
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let reader = Reader { project: &project, scene: &scene, models: &models };
        let calls = engine_calls(&project);
        let mut told: Vec<(usize, LineFinding)> = calls.iter().flat_map(|call| reader.call(call)).collect();
        for (event, function) in handlers(&project, &calls) {
            if event == "microphone" {
                told.extend(reader.states(function));
            }
        }
        for (file, code) in project.files() {
            told.extend(reader.rows(file, code));
            for index in 0..code.count() {
                let options = content(code.text(index)).map(|text| picture_options(code.line(index), text));
                told.extend(options.unwrap_or_default().into_iter().map(|finding| (file, finding)));
            }
        }
        let number = |rank: usize| logic.get(rank).map(|(file, _)| *file);
        findings.extend(told.into_iter().filter_map(|(rank, finding)| Some((number(rank)?, finding))));
        // A call may be reached with the same text by several ways: told once.
        findings.sort_by(|(left, one), (right, other)| {
            (left, one.line, &one.message).cmp(&(right, other.line, &other.message))
        });
        findings.dedup();
        findings
    }
}
