//! What every rule provides.

use crate::model::ReadFile;
use crate::model::finding::LineFinding;
use crate::model::fix::Fixer;
use crate::model::level::Level;
use crate::model::maps::Maps;
use crate::model::source::Source;
use crate::model::tool::ToolRule;
use serde::de::DeserializeOwned;

/// A check applied to the text of one file, or to several files read together.
pub trait Rule: Send + Sync {
    /// How serious the findings of the rule are, unless its `level` setting says otherwise.
    fn level(&self) -> Level {
        Level::Medium
    }

    /// Whether the rule compares several files: it then reads all of them as soon as one is in
    /// the scope, its results come from [`Rule::check_files`] and are cached only if it declares its
    /// inputs ([`Rule::cache_inputs`]).
    fn several_files(&self) -> bool {
        false
    }

    /// What the rule reads besides the files it is given and its references (the content of an
    /// external program, the value of a variable), one text per input, written into the key of
    /// its cached result. By default `None`: nothing is declared. A rule comparing several files
    /// is then never cached, since it might read anything; a rule checking one file is, as it
    /// judges nothing but its file. `Some(Vec::new())` declares that the rule reads nothing else.
    fn cache_inputs(&self) -> Option<Vec<String>> {
        None
    }

    /// What `--fix` may correct of the faults of the rule.
    fn fixer(&self) -> Option<Fixer> {
        None
    }

    /// The external program the rule runs: its findings then come from the service that runs it
    /// (`several_files` must be true) and not from [`Rule::check`]. By default none.
    fn tool(&self) -> Option<&dyn ToolRule> {
        None
    }

    /// Whether the rule judges files against its `references`: without them it would be silent.
    fn needs_references(&self) -> bool {
        false
    }

    /// Findings of `text`, the whole content of one file.
    fn check(&self, text: &str) -> Vec<LineFinding>;

    /// Findings of `text` judged against the `references` of the rule (its `references`
    /// setting). By default the references are not needed.
    fn check_with(&self, text: &str, references: &[Source<'_>]) -> Vec<LineFinding> {
        let _ = references;
        self.check(text)
    }

    /// [`Rule::check_with`] for a rule whose findings depend on the language of the file, which
    /// its path tells. By default the path is not needed.
    fn check_source(&self, source: Source<'_>, references: &[Source<'_>]) -> Vec<LineFinding> {
        self.check_with(source.text, references)
    }

    /// Findings of the `files` read together, each with the index of its file in `files`.
    /// Only for a rule whose [`Rule::several_files`] is true; by default none.
    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        let _ = files;
        Vec::new()
    }
}

/// A finding that an exception allows, between two stages of a written order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Allowed<'run> {
    /// The two stages.
    pub stages: (String, String),
    /// The file of the exception.
    pub path: &'run str,
    /// The line of the exception.
    pub line: usize,
    /// Its reason.
    pub reason: String,
}

/// A rule of the program that judges files as the run read them, to share their trees and maps
/// with the other rules. A rule implements the method that matches [`Rule::several_files`]; the
/// other one judges as the rule does alone.
pub(crate) trait ReadingRule: Rule {
    /// [`Rule::check`] on a file already read.
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        self.check_source(file.source(), &[])
    }

    /// [`Rule::check_files`] with the maps of the run.
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let _ = maps;
        self.check_files(files)
    }

    /// What the rule asks about its own settings, given what exceptions `allowed`: the stage each
    /// question is about, then the question. By default nothing.
    fn asked(&self, allowed: &[Allowed<'_>]) -> Vec<(String, String)> {
        let _ = allowed;
        Vec::new()
    }
}

/// A rule the configuration can build.
pub trait Configurable: Rule + Sized + 'static {
    /// Content of its `[rules.<name>.options]` table.
    type Options: Default + DeserializeOwned;

    /// The rule with these options.
    ///
    /// # Errors
    ///
    /// Options that would leave the rule silent (a required option missing), in a few words.
    fn configured(options: Self::Options) -> Result<Self, String>;
}
