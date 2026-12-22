//! `unsent-event`: the logic listens to `on("x", …)` while the scene declares `event x` and never
//! `event x ->`: the engine only sends to the logic the events declared with `->`, and
//! `pleamar --check` says nothing. A name declared nowhere, that the engine does not send by itself
//! (`key_down`, `frame`…), is a doubt, with the closest declared name; one that a file not given to
//! the rule may declare is a doubt on its `import` or `include`, one by file.
//!
//! Options: `listeners` (the names of the functions or methods that listen, `["on"]` by default).

use crate::core::path::extension;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::function_names;
use crate::model::rules::luau_code::LuauCode;
use crate::model::rules::scene_names::{Declaration, SceneNames};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Name of the kind of rule.
pub const NAME: &str = "unsent-event";

/// The most letters that may differ between a name and the one it is likely meant to be.
const CLOSE: usize = 2;

/// How many letters must be added, removed or changed to make `other` from `name`.
fn distance(name: &str, other: &str) -> usize {
    let mut row: Vec<usize> = (0..=other.chars().count()).collect();
    for (number, letter) in name.chars().enumerate() {
        let mut next = vec![number + 1];
        for (other_letter, pair) in other.chars().zip(row.windows(2)) {
            let &[diagonal, above] = pair else { continue };
            let left = next.last().copied().unwrap_or_default();
            next.push((diagonal + usize::from(letter != other_letter)).min(above + 1).min(left + 1));
        }
        row = next;
    }
    row.last().copied().unwrap_or_default()
}

/// The question about an event that nothing declares.
fn unknown_question(scene: &SceneNames, name: &str) -> String {
    let head = format!(
        "`{name}` is listened to, but no scene file declares this event and the engine does not send it by itself"
    );
    let closest = scene
        .events()
        .map(|event| (distance(name, event), event))
        .filter(|&(steps, event)| steps <= CLOSE && steps < event.len())
        .min();
    match closest {
        Some((_, event)) => format!("{head}; closest declared: `{event}`: is that the one meant?"),
        None => format!("{head}: who sends it?"),
    }
}

/// Options of `unsent-event`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsentEventOptions {
    /// Names of the functions or methods that listen.
    pub listeners: Option<Vec<String>>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnsentEvent {
    listeners: BTreeSet<String>,
}

impl Configurable for UnsentEvent {
    type Options = UnsentEventOptions;

    fn configured(options: UnsentEventOptions) -> Result<Self, String> {
        let listeners = options.listeners.unwrap_or_else(|| vec!["on".to_owned()]);
        if listeners.is_empty() {
            return Err("option `listeners` is empty".to_owned());
        }
        Ok(Self { listeners: function_names(listeners, "listeners")? })
    }
}

impl Rule for UnsentEvent {
    fn level(&self) -> Level {
        Level::Critical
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
        let scene = SceneNames::read(files);
        let mut findings = Vec::new();
        let mut unread: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
        let codes: Vec<(usize, LuauCode<'_>)> = files
            .iter()
            .enumerate()
            .filter(|(_, source)| extension(source.path) == Some("luau"))
            .map(|(index, source)| (index, LuauCode::new(source.text)))
            .collect();
        for (index, code) in &codes {
            for (line, name) in code.named_calls(&self.listeners) {
                if scene.is_unsent(name) {
                    let message = format!(
                        "event `{name}` is listened to, but the scene declares `event {name}` without `->`: it is never sent to the logic"
                    );
                    findings.push((*index, LineFinding::new(line, message)));
                    continue;
                }
                match scene.find_event(name) {
                    Declaration::Known => {}
                    Declaration::MayBeIn(numbers) => {
                        for number in numbers {
                            unread.entry(number).or_default().insert(name);
                        }
                    }
                    Declaration::Unknown => {
                        findings.push((*index, LineFinding::doubt(line, unknown_question(&scene, name))));
                    }
                }
            }
        }
        findings.extend(scene.unread_doubts(&unread));
        findings
    }
}
