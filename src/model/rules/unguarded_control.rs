//! `unguarded-control`: a precaution that the documentation of pleamar asks for a sensitive place, and
//! that is not written: a password shown as it is typed, a screen that locks and never opens again, an
//! answer for a person to give that an agent could give, an answer to a pairing that does not say which
//! question it answers. The engine says nothing of them, and each may be wanted: they are all asked about.

use crate::core::path::extension;
use crate::core::plm::tree::Tree;
use crate::core::plm::{is_mark, name_of};
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::engine_calls::{Called, engine_calls, only_text};
use crate::model::facts::luau_code::{LuauCode, Written, content};
use crate::model::facts::luau_project::{Place, Project};
use crate::model::facts::typed_fields::{Marked, elements, handlers, typed_in};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "unguarded-control";

/// How the names of the fields that take a password end, in lower case and without separator.
const PASSWORD_NAMES: [&str; 5] = ["password", "passwd", "passphrase", "passcode", "pwd"];

/// The words that say, in what is shown of a field, that it takes a password.
const PASSWORD_WORDS: [&str; 3] = ["password", "passphrase", "passcode"];

/// The words that say that something is lost, then those that say that nothing is left.
const LOSING: [&str; 5] = ["delete", "erase", "remove", "wipe", "destroy"];
const WHOLE: [&str; 2] = ["all", "everything"];

/// The answers to a pairing, with how many arguments they take after their name, the `pairing_id` first
/// (`platform/bluez.rs:627`).
const PAIRING: [(&str, usize); 3] = [("bluetooth.answer", 2), ("bluetooth.confirm", 1), ("bluetooth.cancel", 1)];

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnguardedControl;

impl Configurable for UnguardedControl {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// The words of a text shown, as written.
fn shown_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty())
}

/// Whether a field takes a password, by its name or by what it shows.
fn takes_password(field: &Marked<'_, '_>, name: &str) -> bool {
    let name = name.replace('_', "").to_lowercase();
    let says = |text: &str| {
        shown_words(text).any(|word| word == "PIN" || PASSWORD_WORDS.contains(&word.to_lowercase().as_str()))
    };
    PASSWORD_NAMES.iter().any(|end| name.ends_with(end))
        || ["placeholder", "label"].iter().filter_map(|property| field.text(property)).any(says)
}

/// Whether `label` says that everything is lost, or that something is paid.
fn is_final(label: &str) -> bool {
    let words: Vec<String> = shown_words(label).map(str::to_lowercase).collect();
    let holds = |known: &[&str]| words.iter().any(|word| known.contains(&word.as_str()));
    let starts = |known: &[&str]| words.first().is_some_and(|word| known.contains(&word.as_str()));
    (starts(&LOSING) && holds(&WHOLE)) || starts(&["pay"])
}

/// The fields that show a password, and the controls that an agent should leave to a person.
fn shown_and_final(tree: &Tree<'_>) -> Vec<LineFinding> {
    let told = elements(tree).filter_map(|one| {
        if let Some(name) = one.field() {
            let is_guarded = one.is_secret() || one.word("agent") == Some("hidden");
            return (!is_guarded && takes_password(&one, name)).then(|| {
                LineFinding::doubt(
                    one.line(),
                    format!(
                        "the field `{name}` shows the password that is typed, on the screen and to an agent: should it have `secret: true`?"
                    ),
                )
            });
        }
        let label = one.text("label").filter(|label| is_final(label))?;
        one.property("agent").is_none().then(|| {
            LineFinding::doubt(
                one.line(),
                format!("an agent can press `{label}`: should it have `agent: no`, which leaves it to a person?"),
            )
        })
    });
    told.collect()
}

/// Whether a scene declares the fact `name`, and whether one writes something else than `true` in it, or
/// turns it over.
fn declared_and_released(tree: &Tree<'_>, name: &str) -> (bool, bool) {
    let mut state = (false, false);
    for (at, word) in tree.words.iter().enumerate() {
        if name_of(Some(word)) != Some(name) {
            continue;
        }
        match at.checked_sub(1).and_then(|before| name_of(tree.words.get(before))) {
            Some("fact") => state.0 = true,
            Some("toggle") => state.1 = true,
            _ if is_mark(tree.words.get(at + 1), "=") && name_of(tree.words.get(at + 2)) != Some("true") => {
                state.1 = true;
            }
            _ => {}
        }
    }
    state
}

/// Whether the logic may write something else than `true` in the fact `name`: it names it anywhere but in
/// `fact.name = true`, or it writes facts whose name is built.
fn may_release(code: &LuauCode<'_>, name: &str) -> bool {
    let is_built = |written: &Written<'_>| !matches!(written, Written::Name(_));
    if code.writes(&["fact"]).iter().any(|(_, _, written)| is_built(written)) {
        return true;
    }
    (0..code.count()).any(|index| {
        let text = code.text(index);
        let is_named = text == name || content(text) == Some(name);
        // `fact.name = true`, `fact["name"] = true`
        let after = if code.before(index) == "[" { index + 2 } else { index + 1 };
        let is_locking =
            index >= 2 && code.text(index - 2) == "fact" && code.text(after) == "=" && code.text(after + 1) == "true";
        is_named && !is_locking
    })
}

/// The surfaces of `tree` that lock the session and that nothing in the project opens again.
fn locks(tree: &Tree<'_>, scenes: &[&Tree<'_>], codes: &[&LuauCode<'_>]) -> Vec<LineFinding> {
    let locking = elements(tree)
        .filter(|one| one.words().next() == Some("surface") && one.word("kind") == Some("lock"))
        .filter_map(|one| Some((one.line(), one.word("open")?)));
    let told = locking.filter_map(|(line, fact)| {
        let states = scenes.iter().map(|scene| declared_and_released(scene, fact));
        let (is_declared, is_released) = states.fold((false, false), |all, one| (all.0 || one.0, all.1 || one.1));
        if !is_declared || is_released || codes.iter().any(|code| may_release(code, fact)) {
            return None;
        }
        let message = format!(
            "the session is locked while `{fact}` is true, and nothing in the project makes it false again: how does a person get back in?"
        );
        Some(LineFinding::doubt(line, message))
    });
    told.collect()
}

/// What the logic does with the answers that only a person may give.
struct Answers {
    /// The fields whose text is given to polkit.
    fields: BTreeSet<String>,
    /// The events that make the logic give it.
    events: BTreeSet<String>,
}

/// The answers that the logic gives to polkit.
fn answers(project: &Project<'_, '_>, calls: &[Called]) -> Answers {
    let handlers = handlers(project, calls);
    let mut found = Answers { fields: BTreeSet::new(), events: BTreeSet::new() };
    for call in calls.iter().filter(|call| call.function == "sys.call") {
        let [name, given @ ..] = call.items.as_slice() else { continue };
        if only_text(project, *name).as_deref() != Some("polkit.answer") {
            continue;
        }
        found.fields.extend(given.iter().flat_map(|&place| typed_in(project, &handlers, place)));
        let is_around = |place: &Place| place.file == name.file && place.from < name.from && name.to <= place.to;
        found.events.extend(handlers.iter().filter(|(_, place)| is_around(place)).map(|(event, _)| event.clone()));
    }
    found
}

/// The buttons of the mouse that a rule can name before the zone (`docs/11-language-reference.md:123`).
const BUTTONS: [&str; 4] = ["right", "middle", "back", "forward"];

/// The zones that `tree` makes emit one of `events` when they are pressed.
fn pressed<'tree>(tree: &'tree Tree<'_>, events: &BTreeSet<String>) -> BTreeSet<&'tree str> {
    let emits = |rule: &Marked<'tree, '_>| {
        let words = rule.inside();
        words.windows(2).any(|pair| {
            name_of(pair.first()) == Some("emit") && name_of(pair.get(1)).is_some_and(|event| events.contains(event))
        })
    };
    let rules = elements(tree).filter_map(|one| {
        let mut words = one.words();
        let is_press = words.next() == Some("on") && words.next() == Some("press");
        // `on press right zone`: the button of the mouse comes first.
        words.find(|word| !BUTTONS.contains(word)).filter(|_| is_press && emits(&one))
    });
    rules.collect()
}

/// The field and the buttons of `tree` that let a program through and that an agent can use.
fn let_through(tree: &Tree<'_>, answers: &Answers) -> Vec<LineFinding> {
    if answers.fields.is_empty() && answers.events.is_empty() {
        return Vec::new();
    }
    let zones = pressed(tree, &answers.events);
    let told = elements(tree).filter(|one| one.property("agent").is_none()).filter_map(|one| {
        let what = if let Some(name) = one.field() {
            answers.fields.contains(name).then(|| format!("fill the field `{name}`"))
        } else {
            let is_rule = one.words().next() == Some("on");
            let name = one.words().last().filter(|name| !is_rule && zones.contains(name));
            name.map(|name| format!("press `{name}`"))
        }?;
        let message = format!(
            "an agent can {what}, whose answer lets a program act as the administrator: should it have `agent: no`, which leaves it to a person?"
        );
        Some(LineFinding::doubt(one.line(), message))
    });
    told.collect()
}

/// The answers to a pairing that do not say which question they answer.
fn unnamed_answers(project: &Project<'_, '_>, calls: &[Called]) -> Vec<(usize, LineFinding)> {
    let told = calls.iter().filter(|call| call.function == "sys.call").filter_map(|call| {
        let [name, given @ ..] = call.items.as_slice() else { return None };
        let name = only_text(project, *name)?;
        let (_, wanted) = PAIRING.iter().find(|(known, _)| *known == name)?;
        if given.len() >= *wanted || given.last().is_some_and(|&last| project.is_several(last)) {
            return None;
        }
        let message = format!(
            "`{name}` does not say which question it answers: the engine refuses it without the `pairing_id` first. Which one is meant?"
        );
        Some((call.file, LineFinding::doubt(call.line, message)))
    });
    told.collect()
}

impl Rule for UnguardedControl {
    fn level(&self) -> Level {
        Level::High
    }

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

impl ReadingRule for UnguardedControl {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let is_scene = |(_, read): &(usize, &Arc<ReadFile<'files>>)| extension(read.source().path) == Some("plm");
        let scenes: Vec<(usize, &Tree<'_>)> =
            reads.iter().enumerate().filter(is_scene).map(|(file, read)| (file, read.scene())).collect();
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let calls = engine_calls(&project);
        let answers = answers(&project, &calls);
        let trees: Vec<&Tree<'_>> = scenes.iter().map(|(_, tree)| *tree).collect();
        let codes: Vec<&LuauCode<'_>> = logic.iter().map(|(_, file)| file.code()).collect();
        let mut findings: Vec<(usize, LineFinding)> = Vec::new();
        for (file, tree) in scenes {
            let told = [shown_and_final(tree), locks(tree, &trees, &codes), let_through(tree, &answers)];
            findings.extend(told.into_iter().flatten().map(|finding| (file, finding)));
        }
        let unnamed = unnamed_answers(&project, &calls).into_iter();
        findings.extend(unnamed.filter_map(|(file, finding)| Some((logic.get(file)?.0, finding))));
        findings
    }
}
