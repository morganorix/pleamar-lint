//! The rules of the program and how the configuration turns them on.

pub mod literal_outside_let;
pub mod luau_global;
pub mod whitespace;

use crate::core::pattern::Pattern;
use crate::model::configuration::{Configuration, RuleSettings};
use crate::model::exception::{self, Exceptions};
use crate::model::finding::Finding;
use crate::model::rule::Rule;

/// Names of every rule of the program, in the order they run.
pub const KNOWN: [&str; 3] = [literal_outside_let::NAME, luau_global::NAME, whitespace::NAME];

/// A rule turned on by the configuration, with the files it reads.
pub struct ActiveRule {
    rule: Box<dyn Rule>,
    files: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl ActiveRule {
    fn new<T>(rule: Box<dyn Rule>, settings: &RuleSettings<T>) -> Self {
        let patterns = |texts: &[String]| texts.iter().map(|text| Pattern::new(text)).collect();
        Self { rule, files: patterns(&settings.files), exclude: patterns(&settings.exclude) }
    }

    /// The rule itself.
    #[must_use]
    pub fn rule(&self) -> &dyn Rule {
        self.rule.as_ref()
    }

    /// Whether the rule reads the file `relative_path`.
    #[must_use]
    pub fn reads(&self, relative_path: &str) -> bool {
        self.files.iter().any(|pattern| pattern.matches(relative_path))
            && !self.exclude.iter().any(|pattern| pattern.matches(relative_path))
    }
}

/// The rules the configuration turns on, in the order of [`KNOWN`].
#[must_use]
pub fn active_rules(configuration: &Configuration) -> Vec<ActiveRule> {
    let rules = &configuration.rules;
    let mut active = Vec::new();
    if let Some(settings) = rules.literal_outside_let.as_ref().filter(|settings| settings.enabled) {
        let rule = literal_outside_let::LiteralOutsideLet::new(settings.options.allowed.clone());
        active.push(ActiveRule::new(Box::new(rule), settings));
    }
    if let Some(settings) = rules.luau_global.as_ref().filter(|settings| settings.enabled) {
        active.push(ActiveRule::new(Box::new(luau_global::LuauGlobal), settings));
    }
    if let Some(settings) = rules.whitespace.as_ref().filter(|settings| settings.enabled) {
        active.push(ActiveRule::new(Box::new(whitespace::Whitespace), settings));
    }
    active
}

/// Findings of the file `relative_path`, whose content is `text`: every rule of `rules` that reads
/// it, minus the lines its exceptions allow, plus its malformed exceptions. Not sorted.
#[must_use]
pub fn check_file(relative_path: &str, text: &str, rules: &[ActiveRule]) -> Vec<Finding> {
    let (exceptions, malformed) = match exception::comment_token(relative_path) {
        Some(comment) => Exceptions::scan(text, comment, &KNOWN),
        None => (Exceptions::default(), Vec::new()),
    };
    let mut findings: Vec<Finding> = malformed
        .into_iter()
        .map(|found| Finding {
            path: relative_path.to_owned(),
            line: found.line,
            rule: exception::RULE,
            message: found.message,
        })
        .collect();
    for active in rules.iter().filter(|active| active.reads(relative_path)) {
        let name = active.rule().name();
        findings.extend(
            active.rule().check(text).into_iter().filter(|found| !exceptions.covers(found.line, name)).map(|found| {
                Finding { path: relative_path.to_owned(), line: found.line, rule: name, message: found.message }
            }),
        );
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absent_or_disabled_rules_do_not_run() {
        let text = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\nexclude = [\"tests/x.sh\"]\n\
                    [rules.luau-global]\nenabled = false\nfiles = [\"*.luau\"]\n";
        let active = active_rules(&Configuration::parse(text).unwrap());
        let names: Vec<&str> = active.iter().map(|rule| rule.rule().name()).collect();
        assert_eq!(names, ["whitespace"]);
        assert!(active[0].reads("bin/a.sh"));
        assert!(!active[0].reads("tests/x.sh"));
    }
}
