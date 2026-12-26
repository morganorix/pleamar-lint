//! `declared-names`: every name a file uses must be declared in the reference files of the rule
//! (a spring defined in the theme, a translation key), or, with `declared = false`, must not be
//! (a field reserved by a parent class).
//!
//! Options: `uses` and `declarations` (required; the first group of each match is the name),
//! `message` (required), `allowed` (names always correct), `declared` (default `true`),
//! `comment` and `declaration_comment` (text from them to the end of the line is ignored, in the
//! checked files and in the references).

use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{ConfiguredPattern, code_of, optional_comment, readable, required_message};
use crate::model::source::{Source, numbered_lines};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "declared-names";

/// Options of `declared-names`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclaredOptions {
    /// Pattern of a use; its first group is the name.
    pub uses: Option<ConfiguredPattern>,
    /// Pattern of a declaration in the references; its first group is the name.
    pub declarations: Option<ConfiguredPattern>,
    /// Names correct without a declaration.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// Whether a used name must be declared (default) or must not be.
    pub declared: Option<bool>,
    /// Token that starts a comment in the checked files.
    pub comment: Option<String>,
    /// Token that starts a comment in the references.
    pub declaration_comment: Option<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct DeclaredNames {
    uses: Regex,
    declarations: Regex,
    allowed: Vec<String>,
    declared: bool,
    comment: Option<String>,
    declaration_comment: Option<String>,
    message: String,
}

impl DeclaredNames {
    fn declared_in(&self, references: &[Source<'_>]) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        for source in references {
            for (_, line) in numbered_lines(&readable(source.text, self.declaration_comment.as_deref())) {
                let code = code_of(line, self.declaration_comment.as_deref());
                names.extend(
                    self.declarations
                        .captures_iter(code)
                        .filter_map(|found| found.get(1))
                        .map(|name| name.as_str().to_owned()),
                );
            }
        }
        names
    }
}

impl Configurable for DeclaredNames {
    type Options = DeclaredOptions;

    fn configured(options: DeclaredOptions) -> Result<Self, String> {
        let uses = options.uses.ok_or("option `uses` is missing")?.0;
        let declarations = options.declarations.ok_or("option `declarations` is missing")?.0;
        if uses.capture_names().count() < 2 || declarations.capture_names().count() < 2 {
            return Err("options `uses` and `declarations` need a group: the name".to_owned());
        }
        let message = required_message(options.message)?;
        Ok(Self {
            uses,
            declarations,
            allowed: options.allowed,
            declared: options.declared.unwrap_or(true),
            comment: optional_comment(options.comment, "comment")?,
            declaration_comment: optional_comment(options.declaration_comment, "declaration_comment")?,
            message,
        })
    }
}

impl Rule for DeclaredNames {
    fn level(&self) -> Level {
        Level::High
    }

    fn needs_references(&self) -> bool {
        true
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_with(text, &[])
    }

    fn check_with(&self, text: &str, references: &[Source<'_>]) -> Vec<LineFinding> {
        let names = self.declared_in(references);
        let mut findings = Vec::new();
        for (number, line) in numbered_lines(&readable(text, self.comment.as_deref())) {
            let code = code_of(line, self.comment.as_deref());
            for name in self.uses.captures_iter(code).filter_map(|found| found.get(1)).map(|name| name.as_str()) {
                if !self.allowed.iter().any(|allowed| allowed == name) && names.contains(name) != self.declared {
                    findings.push(LineFinding::new(number, format!("{}: `{name}`", self.message)));
                }
            }
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPRINGS: &str = "uses = '~([A-Za-z0-9_(]+)'\ndeclarations = '\\bspring +([a-z_]+) +='\n\
                           allowed = ['0ms']\ncomment = '//'\ndeclaration_comment = '//'\nmessage = 'unknown spring'\n";

    fn rule(settings: &str) -> DeclaredNames {
        DeclaredNames::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    fn lines(rule: &DeclaredNames, text: &str, reference: &str) -> Vec<(usize, String)> {
        let references = [Source { path: "src/Motion.plm", text: reference }];
        rule.check_with(text, &references).into_iter().map(|finding| (finding.line, finding.message)).collect()
    }

    #[test]
    fn undeclared_names_are_found() {
        let found =
            lines(&rule(SPRINGS), "prop a = 0 ~glide\nprop b = 0 ~calm ~spring(1, 2)\n", "spring glide = 1, 2\n");
        assert_eq!(found, [(2, "unknown spring: `calm`".to_owned()), (2, "unknown spring: `spring(1`".to_owned())]);
    }

    #[test]
    fn declared_allowed_and_commented_names_are_silent() {
        let reference = "spring glide = 1, 2\n// spring calm = 1, 2\n";
        assert_eq!(lines(&rule(SPRINGS), "prop a = 0 ~glide ~0ms // ~calm\n", reference), []);
    }

    #[test]
    fn reserved_names_are_found_when_declared_is_false() {
        let fields = rule(
            "uses = 'self\\.(_[A-Za-z0-9_]+)'\ndeclarations = 'self\\.(_[A-Za-z0-9_]+)\\s*='\ndeclared = false\nmessage = 'field of the parent'\n",
        );
        assert_eq!(
            lines(&fields, "self._mine = 1\nself._timers = {}\n", "self._timers = {}\n"),
            [(2, "field of the parent: `_timers`".to_owned())]
        );
    }

    #[test]
    fn pattern_without_group_is_refused() {
        let settings = "uses = '~[a-z]+'\ndeclarations = 'spring ([a-z]+)'\nmessage = 'x'\n";
        assert!(DeclaredNames::configured(toml::from_str(settings).unwrap()).is_err());
    }
}
