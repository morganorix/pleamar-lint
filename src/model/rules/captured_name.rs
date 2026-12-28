//! `captured-name`: in `.plm`, a component that is not `strict` reads the names of those that call it
//! before the names of the scene, and `pleamar --check` says nothing.
//!
//! From pleamar 0.9.0-exp.13, a name read in a component is looked up in its parameters, `let`s and
//! `repeat` and `for` variables; then in its `prop`s, `fact`s and zones; then in what its library
//! declares and imports; then, unless the library is `strict`, in the callers, in that same order; last
//! in the scene. A finding is a read that gets a caller's name while the scene has one too. What the
//! component declares below the read is not there yet (but for `size:`, read after the body), and the
//! default value of a parameter sees the parameters before it only.
//!
//! With `caller_first`, the order of the older engines: the parameters and the `let`s of the callers
//! come before the `prop`s of the component and the names of the scene, a default value is read with
//! the names of the caller, and a `library … strict` does not protect its components.
//!
//! The caller is a component, or a `repeat` of the scene itself. The files are read as the engine
//! joins them, one scene at a time, through `import` and `include` (`world`); a name only captures the
//! reads of its kind, which the calls say for a parameter without a type.
//!
//! Option: `caller_first`.

mod world;

use crate::core::parallel::map_all;
use crate::model::facts::links::Links;
use crate::model::facts::scenes::read_scenes;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "captured-name";

/// Options of `captured-name`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapturedNameOptions {
    /// Whether a component reads its caller's names before its own: true for an engine before
    /// 0.9.0-exp.13. Default: false.
    #[serde(default)]
    pub caller_first: bool,
}

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct CapturedName {
    caller_first: bool,
}

impl Configurable for CapturedName {
    type Options = CapturedNameOptions;

    fn configured(options: CapturedNameOptions) -> Result<Self, String> {
        Ok(Self { caller_first: options.caller_first })
    }
}

impl Rule for CapturedName {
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

impl ReadingRule for CapturedName {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let scenes = read_scenes(&maps.read(files));
        let mut seen = BTreeSet::new();
        let mut findings = Vec::new();
        let worlds = Links::new(files, maps.installed()).worlds(&scenes);
        for captures in map_all(&worlds, |world| world.captures(self.caller_first)) {
            for (read, binder) in captures {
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
