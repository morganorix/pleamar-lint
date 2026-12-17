//! The rules of the program and how the configuration turns them on.

pub mod literal_outside_let;
pub mod luau_global;
pub mod whitespace;

use crate::core::pattern::Pattern;
use crate::model::configuration::{Configuration, ConfiguredRule};
use crate::model::exception::{self, Exceptions};
use crate::model::finding::Finding;
use crate::model::rule::Rule;
use regex::Regex;
use std::rc::Rc;
use toml::de::ValueDeserializer;

/// Builds a rule from its `[rules.<name>]` table.
pub(crate) type Load = fn(ValueDeserializer<'_>) -> Result<ConfiguredRule, toml::de::Error>;

/// Every rule of the program, in the order they run: its name and how to build it.
pub(crate) const TABLE: &[(&str, Load)] = &[
    (literal_outside_let::NAME, ConfiguredRule::load::<literal_outside_let::LiteralOutsideLet>),
    (luau_global::NAME, ConfiguredRule::load::<luau_global::LuauGlobal>),
    (whitespace::NAME, ConfiguredRule::load::<whitespace::Whitespace>),
];

/// Names of every rule of the program.
#[must_use]
pub fn known_names() -> Vec<&'static str> {
    TABLE.iter().map(|&(name, _)| name).collect()
}

/// Compiles a pattern written in the source of a rule.
fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("constant pattern {pattern}: {error}"))
}

/// A rule turned on by the configuration, with the files it reads.
pub struct ActiveRule {
    rule: Rc<dyn Rule>,
    files: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl ActiveRule {
    fn new(configured: &ConfiguredRule) -> Self {
        let patterns = |texts: &[String]| texts.iter().map(|text| Pattern::new(text)).collect();
        Self {
            rule: Rc::clone(&configured.rule),
            files: patterns(&configured.files),
            exclude: patterns(&configured.exclude),
        }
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

/// The rules the configuration turns on, in the order of the table of rules.
#[must_use]
pub fn active_rules(configuration: &Configuration) -> Vec<ActiveRule> {
    TABLE
        .iter()
        .filter_map(|&(name, _)| configuration.rule(name))
        .filter(|configured| configured.enabled)
        .map(ActiveRule::new)
        .collect()
}

/// Findings of the file `relative_path`, whose content is `text`: every rule of `rules` that reads
/// it, minus the lines its exceptions allow, plus its malformed exceptions. Not sorted.
#[must_use]
pub fn check_file(relative_path: &str, text: &str, rules: &[ActiveRule]) -> Vec<Finding> {
    let (exceptions, malformed) = match exception::comment_token_of(relative_path, text) {
        Some(comment) => Exceptions::scan(text, comment, &known_names()),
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
