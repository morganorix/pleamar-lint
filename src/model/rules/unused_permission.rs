//! `unused-permission`: a `permissions` block allows a program, a service or a variable that neither
//! the logic nor the scene names: whoever takes over that logic may still use it (CWE-250). The
//! opposite, a permission that is missing, is `missing-permission`.
//!
//! Only questions, one by block. A name counts as used as soon as a text or a name of the logic holds
//! it, whatever function receives it: the functions of the project need not be declared here. The
//! `hosts` are not checked. A program that a script of `sh -c` starts needs no permission: only `sh` does.

use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::links::Links;
use crate::model::facts::luau_code::{LuauCode, content, is_name};
use crate::model::facts::said::{Allowed, Said};
use crate::model::facts::scope::{Reached, Scope, service_of};
use crate::model::finding::LineFinding;
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "unused-permission";

/// The functions of the engine that start a program.
const RUNNERS: [&str; 2] = ["run", "spawn"];

/// The services that a scene uses by a name of the engine, without a `service`.
const SHOWN: [(&str, &str); 2] = [("camera.on", "camera"), ("screen.on", "screen")];

/// The tables of the engine that use a service of another name.
const TABLES: [(&str, &str); 1] = [("canvas", "files")];

/// What the logic at `index` of `code` names: a text, without its quotes, or a name that is no field.
fn named<'text>(code: &LuauCode<'text>, index: usize) -> Option<&'text str> {
    let word = code.text(index);
    content(word)
        .or_else(|| word.strip_prefix('`').map(|rest| rest.trim_end_matches('`')))
        .or_else(|| (is_name(word) && !code.is_field(index)).then_some(word))
}

/// Whether `word`, that the logic names, uses `allowed`.
fn is_use(word: &str, allowed: &Allowed) -> bool {
    match allowed.kind.as_str() {
        "run" => {
            // `run: "node tools/usage.js"` allows one script of `node`.
            let program = allowed.name.split_whitespace().next().unwrap_or_default();
            word.strip_prefix(program).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
                || word.strip_suffix(program).is_some_and(|folder| folder.ends_with('/'))
        }
        "services" => {
            let service = service_of(&allowed.name);
            service_of(word) == service || TABLES.contains(&(word, service))
        }
        "env" => word == allowed.name,
        _ => true,
    }
}

/// Whether the call of `code` at `index` gives the engine a name that is not written there, for a
/// permission of the kind `kind`.
fn is_computed(code: &LuauCode<'_>, index: usize, kind: &str) -> bool {
    let word = code.text(index);
    let called = match kind {
        "run" if RUNNERS.contains(&word) && !code.is_field(index) && code.before(index) != "function" => index,
        "services" if word == "sys" && code.text(index + 1) == "." => index + 2,
        _ => return false,
    };
    code.text(called + 1) == "(" && code.text(called + 2) != ")" && content(code.text(called + 2)).is_none()
}

/// The rule on the files of one run.
struct Asked<'run, 'files> {
    reads: &'run [Arc<ReadFile<'files>>],
    scope: Scope<'run, 'files>,
}

impl Asked<'_, '_> {
    fn is_used(&self, allowed: &Allowed, reached: &Reached<'_>) -> bool {
        let is_shown = |said: &Said| {
            let service = service_of(&allowed.name);
            said.services.iter().any(|(one, _)| service_of(one) == service)
                || said.cited.iter().any(|(word, _)| SHOWN.contains(&(word.as_str(), service)))
        };
        let in_scene = |&file: &usize| self.scope.said(file).is_some_and(is_shown);
        let in_logic = |&file: &usize| {
            let Some(code) = self.reads.get(file).map(|read| read.code()) else { return false };
            (0..code.count()).filter_map(|index| named(code, index)).any(|word| is_use(word, allowed))
        };
        (allowed.kind == "services" && reached.scenes.iter().any(in_scene)) || reached.logics.iter().any(in_logic)
    }

    /// The first line that gives the engine a name computed by the logic, for one of `kinds`.
    fn computed(&self, kinds: &BTreeSet<&str>, reached: &Reached<'_>) -> Option<String> {
        reached.logics.iter().find_map(|&file| {
            let code = self.reads.get(file)?.code();
            let index = (0..code.count()).find(|&index| kinds.iter().any(|kind| is_computed(code, index, kind)))?;
            Some(format!("{}:{}", self.scope.path(file), code.line(index)))
        })
    }

    /// The question about the permissions of `block`, in the file `scene`, that nothing names.
    fn question(&self, scene: usize, block: &[Allowed]) -> Option<LineFinding> {
        let reached = self.scope.reached(scene);
        let unused: Vec<&Allowed> = block.iter().filter(|allowed| !self.is_used(allowed, &reached)).collect();
        let first = unused.first()?;
        let names: Vec<String> = unused.iter().map(|one| format!("`{}: \"{}\"`", one.kind, one.name)).collect();
        let kinds = unused.iter().map(|one| one.kind.as_str()).collect();
        let names = names.join(", ");
        let head = format!("nothing seems to use what is allowed here: {names}");
        let message = if let Some(place) = self.computed(&kinds, &reached) {
            format!("{head}; `{place}` computes a name, which cannot be read: is it one of these?")
        } else if let Some(path) = reached.unread {
            format!("{head}; `{path}` could not be read whole: does it use them?")
        } else {
            format!("{head}: what is it for? Allow only what is used")
        };
        Some(LineFinding::doubt(first.line, message))
    }
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnusedPermission;

impl Configurable for UnusedPermission {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for UnusedPermission {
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

impl ReadingRule for UnusedPermission {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let links = Links::new(files, maps.installed());
        let asked = Asked { reads: &reads, scope: Scope::new(&links, &reads, maps) };
        let scenes = (0..reads.len()).filter_map(|file| Some((file, asked.scope.said(file)?)));
        let blocks = scenes.flat_map(|(file, said)| said.permissions.iter().map(move |block| (file, block)));
        blocks.filter_map(|(file, block)| Some((file, asked.question(file, block)?))).collect()
    }
}
