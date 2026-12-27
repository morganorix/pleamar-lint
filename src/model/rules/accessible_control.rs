//! `accessible-control`: a control that a screen reader, or an agent, cannot tell a person about: nothing
//! says what it is, its `role:` promises a state that is never given, or its value is written in words. The
//! engine names the first in its log, when it is asked, and says nothing of the others. Where a text falls is
//! only known once drawn, and each may be wanted: they are all asked about.

use crate::core::path::extension;
use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token, is_mark};
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::typed_fields::{Marked, elements};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "accessible-control";

/// The shapes that a rule can be about, by their name (`docs/11-language-reference.md:790`).
const SHAPES: [&str; 9] = ["box", "ellipse", "arc", "line", "path", "image", "figure", "row", "column"];

/// What a person sees and that says nothing by itself.
const DRAWN: [&str; 11] =
    ["box", "ellipse", "arc", "line", "path", "image", "figure", "body", "shader", "particles", "lens"];

/// What gives a place of its own to what it holds.
const PLACES: [&str; 5] = ["group", "component", "row", "column", "grid"];

/// What may write words that this file does not show.
const FOREIGN: [&str; 7] = ["children", "include", "mount", "window", "windows", "terminal", "live"];

/// What a person does to a zone that makes it a control (`src/agent.rs:157`).
const GESTURES: [&str; 10] =
    ["press", "double", "release", "drop", "carry", "hold", "drag", "scroll", "scroll_up", "scroll_down"];

/// The gestures by which a screen reader changes a slider (`docs/13-screen-readers.md:34`).
const MOVES: [&str; 4] = ["drag", "scroll", "scroll_up", "scroll_down"];

/// The roles that have a state, and the property that gives it (`docs/13-screen-readers.md:12`).
const STATES: [(&str, &str, &str); 2] =
    [("toggle", "checked", "whether it is on"), ("tab", "selected", "whether it is the one shown")];

/// How many components are followed from one to the next.
const DEEPEST: usize = 4;

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct AccessibleControl;

impl Configurable for AccessibleControl {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// The components of a project and what each writes on the screen.
struct Components<'tree, 'text> {
    trees: &'tree [&'tree Tree<'text>],
    /// Whether the component of each name writes words, or may.
    speaking: BTreeMap<&'tree str, bool>,
}

/// Whether `holder` has its own place on the screen: the copies of a `repeat` that says no size are drawn
/// among everything around them.
fn is_place(holder: &Marked<'_, '_>) -> bool {
    holder.words().next().is_some_and(|first| PLACES.contains(&first)) || holder.property("size").is_some()
}

/// The last part of a name: `Row` for `kit.Row`.
fn last_part(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// The name that every copy of a zone shares: `bar` for `bar.$k` as for `bar.0`.
fn shared_name(name: &str) -> &str {
    let is_copy = |part: &str| part.starts_with('$') || part.chars().all(|letter| letter.is_ascii_digit());
    let mut left = name;
    while let Some((before, _)) = left.rsplit_once('.').filter(|(_, last)| is_copy(last)) {
        left = before;
    }
    left
}

/// The component that `one` declares.
fn declared<'tree>(one: &Marked<'tree, '_>) -> Option<&'tree str> {
    let mut words = one.words();
    (words.next()? == "component").then(|| words.next())?
}

impl<'tree, 'text> Components<'tree, 'text> {
    fn new(trees: &'tree [&'tree Tree<'text>]) -> Self {
        let mut all = Self { trees, speaking: BTreeMap::new() };
        let bodies: Vec<(&str, Marked<'_, '_>)> =
            trees.iter().flat_map(|tree| elements(tree)).filter_map(|one| Some((declared(&one)?, one))).collect();
        all.speaking = bodies.iter().map(|(name, _)| (*name, false)).collect();
        // Each turn follows the calls one component further.
        for _ in 0..DEEPEST {
            let speaking: Vec<&str> =
                bodies.iter().filter(|(_, body)| all.may_speak(body)).map(|(name, _)| *name).collect();
            all.speaking.extend(speaking.into_iter().map(|name| (name, true)));
        }
        all
    }

    /// Whether `one` calls a component, its own or a library's.
    fn is_call(&self, first: &str) -> bool {
        self.speaking.contains_key(last_part(first)) || last_part(first).starts_with(char::is_uppercase)
    }

    /// Whether `one` writes words by itself, or may.
    fn writes(&self, one: &Marked<'_, '_>) -> bool {
        let Some(first) = one.words().next() else { return true };
        match first {
            // `text name = "…"` is only a name.
            "text" => !one.header().iter().any(|word| is_mark(Some(word), "=")),
            _ if FOREIGN.contains(&first) => true,
            _ if self.is_call(first) => self.speaking.get(last_part(first)).copied().unwrap_or(true),
            _ => false,
        }
    }

    /// Whether something that `holder` holds writes words, or may.
    fn may_speak(&self, holder: &Marked<'_, '_>) -> bool {
        holder.held().any(|one| self.writes(&one))
    }

    /// Whether words may fall in `zone`: what is nearest to it and shows something writes some.
    fn may_name(&self, zone: &Marked<'tree, 'text>, left: usize) -> bool {
        if self.may_speak(zone) {
            return true;
        }
        for holder in zone.around() {
            let is_beside = |one: &Marked<'_, '_>| !one.is(zone);
            if holder.held().filter(is_beside).any(|one| self.writes(&one) && !is_apart(zone, &one)) {
                return true;
            }
            let shows = |one: &Marked<'_, '_>| {
                one.words().next().is_some_and(|first| DRAWN.contains(&first) || self.is_call(first))
            };
            if is_place(&holder) && holder.held().filter(is_beside).any(|one| shows(&one)) {
                return false;
            }
            // What the parts of a scene draw falls on the zones of one another.
            if holder.words().next() == Some("part") {
                return true;
            }
            if let Some(name) = declared(&holder) {
                // Only a place to press: what it covers is written where it is called.
                let calls: Vec<Marked<'_, '_>> = self
                    .trees
                    .iter()
                    .flat_map(|tree| elements(tree))
                    .filter(|one| one.words().next().is_some_and(|first| last_part(first) == name))
                    .collect();
                return calls.is_empty() || left == 0 || calls.iter().any(|call| self.may_name(call, left - 1));
            }
        }
        false
    }
}

/// The two numbers that are the whole value of the property `name`, when they are written as numbers.
fn pair(one: &Marked<'_, '_>, name: &str) -> Option<(f64, f64)> {
    let number = |word: &Token| match &word.kind {
        Kind::Number(text) => text.parse::<f64>().ok(),
        _ => None,
    };
    let [first, comma, second] = one.value(name)? else { return None };
    is_mark(Some(comma), ",").then_some((number(first)?, number(second)?))
}

/// The number that is the whole value of the property `name`.
fn number(one: &Marked<'_, '_>, name: &str) -> Option<f64> {
    match one.value(name)? {
        [Token { kind: Kind::Number(text), .. }] => text.parse().ok(),
        _ => None,
    }
}

/// Where `zone` ends, on the right and below, when it is written in numbers.
fn ends(zone: &Marked<'_, '_>) -> Option<(f64, f64)> {
    if let (Some((left, top)), Some(radius)) = (pair(zone, "at"), number(zone, "radius")) {
        return Some((left + radius, top + radius));
    }
    let (width, height) = pair(zone, "size")?;
    match (pair(zone, "from"), pair(zone, "at")) {
        (Some((left, top)), _) => Some((left + width, top + height)),
        (_, Some((left, top))) => Some((left + width / 2.0, top + height / 2.0)),
        _ => None,
    }
}

/// Whether the text `one`, written beside `zone`, is surely outside it: on its right, or below.
fn is_apart(zone: &Marked<'_, '_>, one: &Marked<'_, '_>) -> bool {
    let is_beside = zone.around().next().zip(one.around().next()).is_some_and(|(first, second)| first.is(&second));
    if !is_beside || one.words().next() != Some("text") {
        return false;
    }
    let (Some((right, below)), Some((left, top))) = (ends(zone), pair(one, "at")) else { return false };
    let is_from_left = one.word("align").is_none_or(|side| side == "left");
    // `at` may be the line that the letters stand on: they go up from it by their size.
    (is_from_left && left >= right) || number(one, "size").is_some_and(|size| top - size >= below)
}

/// Whether nothing of `tree` is ever told: a screen that locks, what is kept out of captures or from agents
/// (`src/agent.rs:352`).
fn is_untold(tree: &Tree<'_>) -> bool {
    elements(tree).any(|one| {
        one.words().next() == Some("surface")
            && (one.word("kind") == Some("lock")
                || one.word("captures") == Some("hidden")
                || one.word("agent") == Some("hidden"))
    })
}

/// The names of the zones that a rule of `tree` is about, by gesture.
fn gestures<'tree>(tree: &'tree Tree<'_>) -> BTreeSet<(&'tree str, &'tree str)> {
    let rules = elements(tree).filter_map(|one| {
        let mut words = one.words();
        let gesture = words.next().filter(|first| *first == "on").and_then(|_| words.next())?;
        Some(words.map(|name| (gesture, shared_name(name))).collect::<Vec<_>>())
    });
    rules.flatten().collect()
}

/// The name of the zone, or of the shape, that `one` is.
fn control<'tree>(one: &Marked<'tree, '_>) -> Option<&'tree str> {
    let mut words = one.words();
    let first = words.next()?;
    let is_zone = first == "zone";
    (is_zone || SHAPES.contains(&first)).then(|| words.nth(usize::from(is_zone)))?
}

/// The property that says the state that the role of `one` promises, when it is not written.
fn missing_state(one: &Marked<'_, '_>, name: &str) -> Option<String> {
    let role = one.word("role")?;
    let (_, property, what) = STATES.iter().find(|(known, _, _)| *known == role)?;
    one.property(property).is_none().then(|| {
        format!("`{name}` is a `{role}`, and nothing says {what}: a screen reader cannot tell it. Should it have `{property}:`?")
    })
}

/// What is wrong with a slider: nothing moves it, or its value is not a number.
fn slider(one: &Marked<'_, '_>, name: &str, moved: &BTreeSet<&str>) -> Option<String> {
    if one.word("role") != Some("slider") {
        return None;
    }
    if !moved.contains(last_part(shared_name(name))) {
        return Some(format!(
            "`{name}` is a `slider`, and no `on drag` nor `on scroll` listens to it: a screen reader cannot turn it up or down. Is one missing?"
        ));
    }
    one.text("value").map(|_| {
        format!(
            "the value of `{name}` is a text: a screen reader reads it as words, not as the number of a slider. Should `value:` be the number itself?"
        )
    })
}

/// Whether `one` can be pressed: a rule, its cursor or what it carries says so (`src/agent.rs:266`).
fn is_pressed(one: &Marked<'_, '_>, name: &str, gestures: &BTreeSet<(&str, &str)>) -> bool {
    match one.word("role") {
        Some("region" | "list") => return false,
        Some(_) => return true,
        None => {}
    }
    one.property("view").is_none()
        && (GESTURES.iter().any(|gesture| gestures.contains(&(*gesture, shared_name(name))))
            || one.word("cursor") == Some("pointer")
            || one.property("carries").is_some())
}

/// What a screen reader cannot tell of `one`.
fn untold<'tree, 'text>(
    one: &Marked<'tree, 'text>,
    components: &Components<'tree, 'text>,
    gestures: &BTreeSet<(&str, &str)>,
    moved: &BTreeSet<&str>,
) -> Vec<String> {
    if one.word("agent") == Some("hidden") {
        return Vec::new();
    }
    if let Some(name) = one.field() {
        let is_named = ["label", "placeholder"].iter().any(|property| one.property(property).is_some());
        let message = format!(
            "nothing says what is typed in the field `{name}`: what should a screen reader say? `label:` gives it"
        );
        return if is_named { Vec::new() } else { vec![message] };
    }
    let Some(name) = control(one) else { return Vec::new() };
    let mut told: Vec<String> = missing_state(one, name).into_iter().chain(slider(one, name, moved)).collect();
    if one.property("label").is_none() && is_pressed(one, name, gestures) && !components.may_name(one, DEEPEST) {
        told.push(format!(
            "`{name}` can be pressed, and no word is written in it: what should a screen reader say? `label:` gives it"
        ));
    }
    told
}

impl Rule for AccessibleControl {
    fn level(&self) -> Level {
        Level::Medium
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

impl ReadingRule for AccessibleControl {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let is_scene = |(_, read): &(usize, &Arc<ReadFile<'files>>)| extension(read.source().path) == Some("plm");
        let scenes: Vec<(usize, &Tree<'_>)> =
            reads.iter().enumerate().filter(is_scene).map(|(file, read)| (file, read.scene())).collect();
        let trees: Vec<&Tree<'_>> = scenes.iter().map(|(_, tree)| *tree).collect();
        let components = Components::new(&trees);
        let by_tree: Vec<BTreeSet<(&str, &str)>> = trees.iter().map(|tree| gestures(tree)).collect();
        let moving = by_tree.iter().flatten().filter(|(gesture, _)| MOVES.contains(gesture));
        let moved: BTreeSet<&str> = moving.map(|(_, name)| last_part(name)).collect();
        let told =
            scenes.iter().zip(&by_tree).filter(|((_, tree), _)| !is_untold(tree)).flat_map(|((file, tree), own)| {
                let (components, moved) = (&components, &moved);
                elements(tree).flat_map(move |one| {
                    let line = one.line();
                    untold(&one, components, own, moved)
                        .into_iter()
                        .map(move |message| (*file, LineFinding::doubt(line, message)))
                })
            });
        told.collect()
    }
}
