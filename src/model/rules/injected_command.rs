//! `injected-command`: a script given to an interpreter (`sh -c`, `python3 -c`, `node -e`…) holds a
//! value that the code does not write: a parameter, a field, an answer. The interpreter runs whatever
//! the value contains (CWE-77). Given as an argument after the script, the same value is only data.
//!
//! A value made by a call, or that cannot be read, is a doubt. The `launch "…"` of a scene, which the
//! engine gives to `sh -c`, is checked the same way.
//!
//! Options: `runners` (the names of the functions that start a program, `["run", "spawn"]` by default).

use crate::core::path::extension;
use crate::model::facts::commands::{Interpreter, Script, ShownNames, Start, launched, starts};
use crate::model::facts::luau_project::Project;
use crate::model::facts::luau_reach::Reach;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::runner_names;
use crate::model::source::Source;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "injected-command";

/// How to give a value to a script without writing it there.
fn remedy(interpreter: Interpreter) -> &'static str {
    match interpreter.name {
        "python" => "give it after the script and read it with `sys.argv[1]`",
        "node" | "nodejs" => "give it after the script and read it with `process.argv[1]`",
        "perl" => "give it after the script and read it with `$ARGV[0]`",
        "lua" => "write the script in a file and read the value with `arg[1]`",
        "fish" => "give it after the script and read it with `$argv[1]`",
        _ => "give it after the script, as in `{ \"-c\", 'cat \"$1\"', \"sh\", value }`",
    }
}

/// What to say of `script`, that `one` gives to `interpreter`, when it is not only written in the code.
fn finding(project: &Project<'_, '_>, one: &Start, interpreter: Interpreter, script: &Script) -> Option<LineFinding> {
    let name = one.program.as_str();
    let remedy = remedy(interpreter);
    match script {
        Script::Unread(arguments) => Some(LineFinding::doubt(
            one.line,
            format!(
                "`{name}` receives its arguments from `{arguments}`, which cannot be read here: do they hold a script made of a value from outside?"
            ),
        )),
        Script::Given { place, option, is_sure } => match project.reach(*place) {
            Reach::Written => None,
            Reach::Outside(value) if *is_sure => Some(LineFinding::new(
                one.line,
                format!(
                    "`{value}` comes from outside and is part of the script of `{name} {option}`, which runs whatever it contains: {remedy}"
                ),
            )),
            Reach::Outside(value) | Reach::Unknown(value) => Some(LineFinding::doubt(
                one.line,
                format!(
                    "`{value}` is part of the script of `{name} {option}` and cannot be read here: can it hold a value from outside? If so, {remedy}"
                ),
            )),
        },
    }
}

/// Options of `injected-command`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InjectedCommandOptions {
    /// Names of the functions or methods that start a program.
    pub runners: Option<Vec<String>>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct InjectedCommand {
    runners: BTreeSet<String>,
}

impl Configurable for InjectedCommand {
    type Options = InjectedCommandOptions;

    fn configured(options: InjectedCommandOptions) -> Result<Self, String> {
        Ok(Self { runners: runner_names(options.runners)? })
    }
}

impl Rule for InjectedCommand {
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
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for InjectedCommand {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let mut findings = Vec::new();
        for start in starts(&project, &self.runners) {
            let (Some(interpreter), Some(&(index, _))) = (start.interpreter(), logic.get(start.file)) else { continue };
            let scripts = start.scripts(&project, interpreter);
            findings.extend(
                scripts.iter().filter_map(|script| Some((index, finding(&project, &start, interpreter, script)?))),
            );
        }
        let scenes = || reads.iter().enumerate().filter(|(_, file)| extension(file.source().path) == Some("plm"));
        let mut names = ShownNames::default();
        for (_, file) in scenes() {
            names.add(file.scene());
        }
        for (index, file) in scenes() {
            findings.extend(launched(file.scene(), &names).into_iter().map(|one| {
                let command = one.command;
                let found = if one.is_sure {
                    LineFinding::new(
                        one.line,
                        format!("`launch \"{command}\"` gives a text to `sh -c`, which runs whatever it contains: start the program from the logic, with the text as an argument"),
                    )
                } else {
                    LineFinding::doubt(
                        one.line,
                        format!("`launch \"{command}\"` gives to `sh -c` a command that is not written here: can it hold a value from outside?"),
                    )
                };
                (index, found)
            }));
        }
        findings
    }
}
