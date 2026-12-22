//! `captured-name`: in `.plm`, a component reads the parameters and the `let`s of those that call it
//! before its own `prop`s and the names of the scene. The same name on both sides therefore gives the
//! value of the caller, and `pleamar --check` says nothing.
//!
//! A read of `n` in a component `C` is a finding when `n` is a `prop` or a text of `C`, or a name
//! written outside every component, and a body that calls `C`, directly or through others, has a `n`
//! visible at the call: a parameter, a `let`, a `repeat` variable, or a `prop` (which only hides the
//! names of the scene). The caller is a component, or a `repeat` of the scene itself. The default value
//! of a parameter is read before the names of `C` exist: none of them hides the caller's. A
//! `library … strict` does not protect its components.
//!
//! The files are read as the engine joins them, one scene at a time, through `import` and `include`
//! (`world`); a name only captures the reads of its kind, which the calls say for a parameter without
//! a type. No option of its own.

mod scenes;
mod world;

use crate::model::configuration::NoOptions;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, Source};
use crate::model::rules::links::Links;
use scenes::read_scenes;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "captured-name";

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapturedName;

impl Configurable for CapturedName {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for CapturedName {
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
        let scenes = read_scenes(files);
        let mut seen = BTreeSet::new();
        let mut findings = Vec::new();
        for world in Links::new(files).worlds(&scenes) {
            for (read, binder) in world.captures() {
                if !seen.insert((read.body.file, read.line, &read.name)) {
                    continue;
                }
                let component = read.body.component.as_deref().unwrap_or_default();
                let caller = match &binder.body.component {
                    Some(caller) => format!("`{caller}`"),
                    None => "the scene".to_owned(),
                };
                let path = files.get(binder.body.file).map_or("", |source| source.path);
                let message = format!(
                    "`{}` is read here from {caller}, which calls `{component}` and declares it at {path}:{}: rename one of the two, or pass the value as a parameter",
                    read.name, binder.line
                );
                findings.push((read.body.file, LineFinding::new(read.line, message)));
            }
        }
        findings
    }
}
