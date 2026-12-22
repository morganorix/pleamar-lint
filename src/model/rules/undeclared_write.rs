//! `undeclared-write`: the logic writes `text.x`, `fact["x"]` or `model.x` and no `.plm` declares
//! `x`: in a required module, the engine only says so when the line runs. A name is read from a text or from a constant
//! of the file; any doubt (built name, `fact` bound by the file, name the engine makes, library
//! that is not read) is silent. One finding by name and file, on its first write.
//!
//! Options: `setters` (functions or methods of the project whose first argument is the name
//! written; none by default).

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
pub const NAME: &str = "undeclared-write";

/// The tables of the engine through which the logic writes the scene.
const TABLES: &[&str] = &["text", "fact", "model"];

/// Options of `undeclared-write`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UndeclaredWriteOptions {
    /// Names of the functions or methods that write the name given first.
    #[serde(default)]
    pub setters: Vec<String>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UndeclaredWrite {
    setters: BTreeSet<String>,
}

impl Configurable for UndeclaredWrite {
    type Options = UndeclaredWriteOptions;

    fn configured(options: UndeclaredWriteOptions) -> Result<Self, String> {
        Ok(Self { setters: function_names(options.setters, "setters")? })
    }
}

impl Rule for UndeclaredWrite {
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
            let code = LuauCode::new(source.text);
            let mut writes = code.writes(TABLES);
            writes.extend(code.named_calls(&self.setters));
            writes.sort_unstable();
            let mut told = BTreeSet::new();
            for (line, name) in writes {
                if !scene.may_declare(name) && told.insert(name) {
                    let message = format!(
                        "`{name}` is written by the logic, but no scene file declares it as a fact, a text or a model"
                    );
                    findings.push((index, LineFinding::new(line, message)));
                }
            }
        }
        findings
    }
}
