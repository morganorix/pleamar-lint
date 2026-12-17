//! The rules of the program and how the configuration turns them on.

pub mod literal_outside_let;
pub mod luau_global;
pub mod whitespace;

use crate::core::pattern::Pattern;
use crate::model::configuration::{Configuration, ConfiguredRule, Load, ParseError};
use crate::model::exception::{self, Exceptions};
use crate::model::finding::Finding;
use crate::model::rule::Rule;
use regex::Regex;
use std::rc::Rc;
use std::sync::LazyLock;

/// Every rule of the program, in the order they run: its name and how to build it.
pub(crate) const TABLE: &[(&str, Load)] = &[
    (literal_outside_let::NAME, ConfiguredRule::load::<literal_outside_let::LiteralOutsideLet>),
    (luau_global::NAME, ConfiguredRule::load::<luau_global::LuauGlobal>),
    (whitespace::NAME, ConfiguredRule::load::<whitespace::Whitespace>),
];

impl Configuration {
    /// Reads a configuration from its TOML `text`, with the rules of the program.
    ///
    /// # Errors
    ///
    /// Malformed TOML, a wrong type, an unknown key, a rule with an empty `files` list or a
    /// pattern that [`Pattern::fault`] refuses.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        Self::parse_with(text, TABLE)
    }
}

/// Names of every rule of the program.
#[must_use]
pub fn known_names() -> Vec<&'static str> {
    TABLE.iter().map(|&(name, _)| name).collect()
}

/// Quoted text of a source line, escapes included.
pub(crate) static QUOTED: LazyLock<Regex> = LazyLock::new(|| compiled(r#""(?:[^"\\]|\\.)*""#));

/// Compiles a pattern written in the source of a rule.
pub(crate) fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("constant pattern {pattern}: {error}"))
}

/// A rule turned on by the configuration, with the files it reads.
#[derive(Clone)]
pub struct ActiveRule {
    rule: Rc<dyn Rule>,
    references: Vec<Pattern>,
    files: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl ActiveRule {
    pub(crate) fn new(configured: &ConfiguredRule) -> Self {
        let patterns = |texts: &[String]| texts.iter().map(|text| Pattern::new(text)).collect();
        Self {
            rule: Rc::clone(&configured.rule),
            files: patterns(&configured.files),
            exclude: patterns(&configured.exclude),
            references: patterns(&configured.references),
        }
    }

    /// The rule itself.
    #[must_use]
    pub fn rule(&self) -> &dyn Rule {
        self.rule.as_ref()
    }

    /// Whether `relative_path` is one of the reference files of the rule.
    #[must_use]
    pub fn refers_to(&self, relative_path: &str) -> bool {
        self.references.iter().any(|pattern| pattern.matches(relative_path))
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

    #[test]
    fn rule_settings_are_read() {
        let text = "[rules.literal-outside-let]\nfiles = [\"src/**/*.plm\"]\noptions = { allowed = [\"0\"] }\n";
        let configuration = Configuration::parse(text).unwrap();
        let settings = configuration.rule("literal-outside-let").unwrap();
        assert!(settings.enabled);
        assert_eq!(settings.files, ["src/**/*.plm"]);
        assert_eq!(settings.rule.check("a: 0\n"), []);
        assert_eq!(settings.rule.check("a: 3\n").len(), 1);
        assert!(configuration.rule("whitespace").is_none());
    }

    #[test]
    fn unknown_key_is_an_error_with_its_line() {
        let error = Configuration::parse("[rules.whitespace]\nfiles = [\"*\"]\nfile = [\"x\"]\n").err().unwrap();
        assert_eq!(error.line, Some(3));
        assert!(error.message.contains("unknown field `file`"), "{}", error.message);
    }

    #[test]
    fn unknown_rule_is_an_error() {
        let error = Configuration::parse("[rules.whitespaces]\nfiles = [\"*\"]\n").err().unwrap();
        assert!(error.message.contains("unknown field `whitespaces`"), "{}", error.message);
    }

    #[test]
    fn empty_file_list_is_an_error() {
        let error = Configuration::parse("[rules.luau-global]\nfiles = []\n").err().unwrap();
        assert_eq!(error.message, "rule `luau-global`: `files` is empty");
    }

    #[test]
    fn dot_segment_or_glued_double_star_is_refused() {
        for pattern in ["./src/**/*.plm", "src/../a.plm", "src/**.plm", "src**/a.plm"] {
            for settings in [format!("files = [\"{pattern}\"]"), format!("files = [\"*\"]\nexclude = [\"{pattern}\"]")]
            {
                let error = Configuration::parse(&format!("[rules.whitespace]\n{settings}\n")).err().unwrap();
                assert!(
                    error.message.starts_with(&format!("rule `whitespace`: pattern `{pattern}`: ")),
                    "{}",
                    error.message
                );
            }
        }
    }

    #[test]
    fn well_formed_patterns_are_accepted() {
        let text = "[rules.whitespace]\nfiles = [\"src/**/*.plm\", \"**/.hidden\", \"a*/..b\", \"*\"]\n";
        assert!(Configuration::parse(text).is_ok());
    }
}
