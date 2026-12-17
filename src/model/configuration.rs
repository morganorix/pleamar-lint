//! Configuration of a project (`<project>/.pleamar-lint/config.toml`), described in `docs/config.md`.
//!
//! Every table refuses unknown keys: a typo must stop the run, not silence a rule.

use crate::core::pattern::Pattern;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::{TABLE, known_names};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::rc::Rc;
use toml::de::{DeTable, DeValue, ValueDeserializer};

/// Whole configuration file: the rules of its `[rules]` table; a rule absent from it does not run.
#[derive(Clone, Default)]
pub struct Configuration {
    rules: BTreeMap<&'static str, ConfiguredRule>,
}

/// One `[rules.<name>]` table, with its rule built from its options.
#[derive(Clone)]
pub struct ConfiguredRule {
    /// Whether the rule runs.
    pub enabled: bool,
    /// Patterns of the files the rule reads.
    pub files: Vec<String>,
    /// Patterns of files left out.
    pub exclude: Vec<String>,
    /// The rule itself.
    pub rule: Rc<dyn Rule>,
}

impl ConfiguredRule {
    /// Reads the settings of one rule, and builds it.
    ///
    /// # Errors
    ///
    /// A wrong type or an unknown key.
    pub fn load<R: Configurable>(value: ValueDeserializer<'_>) -> Result<Self, toml::de::Error> {
        let settings = RuleSettings::<R::Options>::deserialize(value)?;
        Ok(Self {
            enabled: settings.enabled,
            files: settings.files,
            exclude: settings.exclude,
            rule: Rc::new(R::configured(settings.options)),
        })
    }
}

/// Settings shared by every rule, with the options `T` of the rule in a sub-table `options`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSettings<T> {
    /// Whether the rule runs (default: yes).
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    /// Patterns of the files the rule reads (`*`, `**`), relative to the project root. Never empty.
    pub files: Vec<String>,
    /// Patterns of files left out, among those of `files`.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Options of the rule.
    #[serde(default)]
    pub options: T,
}

fn enabled_by_default() -> bool {
    true
}

/// Options of a rule that has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoOptions {}

/// Options of `literal-outside-let`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiteralOptions {
    /// Numbers allowed anywhere, written as in the source (`"0.5"`). Default: none.
    #[serde(default)]
    pub allowed: Vec<String>,
}

/// Why a configuration text was refused: the line (when known) and a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Line of the error, from 1.
    pub line: Option<usize>,
    /// What is wrong.
    pub message: String,
}

impl Configuration {
    /// Reads a configuration from its TOML `text`.
    ///
    /// # Errors
    ///
    /// Malformed TOML, a wrong type, an unknown key, a rule with an empty `files` list or a
    /// pattern that [`Pattern::fault`] refuses.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let refused = |error: toml::de::Error| ParseError {
            line: error.span().map(|span| line_of(text, span.start)),
            message: error.message().to_owned(),
        };
        let mut configuration = Self::default();
        for (key, value) in DeTable::parse(text).map_err(refused)?.into_inner() {
            if key.get_ref() != "rules" {
                return Err(unknown_field(line_of(text, key.span().start), key.get_ref(), &["rules"]));
            }
            let line = line_of(text, value.span().start);
            let DeValue::Table(rules) = value.into_inner() else {
                return Err(ParseError { line: Some(line), message: "`rules` must be a table".to_owned() });
            };
            for (key, value) in rules {
                let Some(&(name, load)) = TABLE.iter().find(|&&(name, _)| name == key.get_ref()) else {
                    return Err(unknown_field(line_of(text, key.span().start), key.get_ref(), &known_names()));
                };
                let configured = load(ValueDeserializer::from(value)).map_err(refused)?;
                validate(name, &configured)?;
                configuration.rules.insert(name, configured);
            }
        }
        Ok(configuration)
    }

    /// The configured rule `name`, enabled or not.
    #[must_use]
    pub fn rule(&self, name: &str) -> Option<&ConfiguredRule> {
        self.rules.get(name)
    }
}

fn unknown_field(line: usize, found: &str, expected: &[&str]) -> ParseError {
    let expected = expected.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    ParseError { line: Some(line), message: format!("unknown field `{found}`, expected one of {expected}") }
}

/// Refuses settings that would leave the rule `name` silent.
fn validate(name: &str, configured: &ConfiguredRule) -> Result<(), ParseError> {
    let refused = |what: String| ParseError { line: None, message: format!("rule `{name}`: {what}") };
    if configured.files.is_empty() {
        return Err(refused("`files` is empty".to_owned()));
    }
    let mut patterns = configured.files.iter().chain(&configured.exclude);
    match patterns.find_map(|text| Pattern::fault(text).map(|fault| (text, fault))) {
        Some((text, fault)) => Err(refused(format!("pattern `{text}`: {fault}"))),
        None => Ok(()),
    }
}

/// Line (from 1) of the byte `offset` in `text`.
fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes().iter().take(offset).filter(|&&byte| byte == b'\n').count() + 1
}

#[cfg(test)]
mod tests {
    use super::*;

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
