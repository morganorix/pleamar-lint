//! `unsent-event`: the logic listens to `on("x", …)` while the scene declares `event x` and never
//! `event x ->`: the engine only sends to the logic the events declared with `->`, and
//! `pleamar --check` says nothing. A name declared nowhere is left alone: the engine has events of
//! its own (`key_down`, `frame`…).
//!
//! Options: `listeners` (the names of the functions or methods that listen, `["on"]` by default).

use crate::core::path::extension;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::function_names;
use crate::model::rules::luau_code::LuauCode;
use crate::model::rules::scene_names::SceneNames;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "unsent-event";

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
        for (index, source) in files.iter().enumerate().filter(|(_, source)| extension(source.path) == Some("luau")) {
            for (line, name) in LuauCode::new(source.text).named_calls(&self.listeners) {
                if scene.is_unsent(name) {
                    let message = format!(
                        "event `{name}` is listened to, but the scene declares `event {name}` without `->`: it is never sent to the logic"
                    );
                    findings.push((index, LineFinding::new(line, message)));
                }
            }
        }
        findings
    }
}
