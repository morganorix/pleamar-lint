//! Configuration of a project (`<project>/.pleamar-lint/config.toml`), described in `docs/config.md`.
//!
//! Every table refuses unknown keys: a typo must stop the run, not silence a rule.

use crate::core::pattern::Pattern;
use crate::model::rule::{Configurable, Rule};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::rc::Rc;
use toml::de::{DeTable, DeValue, ValueDeserializer};

/// Builds a rule from its `[rules.<name>]` table.
pub(crate) type Load = fn(ValueDeserializer<'_>) -> Result<ConfiguredRule, toml::de::Error>;

/// Whole configuration file: the rules of its `[rules]` table (a rule absent from it does not run)
/// and the `[scope]` of the project.
#[derive(Clone, Default)]
pub struct Configuration {
    rules: BTreeMap<&'static str, ConfiguredRule>,
    links: Vec<Link>,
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
    /// Patterns of the files the rule reads to judge the others.
    pub references: Vec<String>,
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
            references: settings.references,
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
    /// Patterns of the files the rule reads to judge the others: when one of them is in the
    /// scope, the rule reads all its files again.
    #[serde(default)]
    pub references: Vec<String>,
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

/// The `[scope]` table: links between files that names do not show.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopeSettings {
    #[serde(default)]
    links: Vec<Link>,
}

/// When a file matching `from` changes, the files matching `also` join the scope.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// Pattern of the changed files.
    pub from: String,
    /// Patterns of the files checked with them.
    pub also: Vec<String>,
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
    pub(crate) fn parse_with(text: &str, registry: &[(&'static str, Load)]) -> Result<Self, ParseError> {
        let refused = |error: toml::de::Error| ParseError {
            line: error.span().map(|span| line_of(text, span.start)),
            message: error.message().to_owned(),
        };
        let mut configuration = Self::default();
        for (key, value) in DeTable::parse(text).map_err(refused)?.into_inner() {
            if key.get_ref() == "scope" {
                let settings = ScopeSettings::deserialize(ValueDeserializer::from(value)).map_err(refused)?;
                configuration.links = validated_links(settings.links)?;
                continue;
            }
            if key.get_ref() != "rules" {
                return Err(unknown_field(line_of(text, key.span().start), key.get_ref(), &["rules", "scope"]));
            }
            let line = line_of(text, value.span().start);
            let DeValue::Table(rules) = value.into_inner() else {
                return Err(ParseError { line: Some(line), message: "`rules` must be a table".to_owned() });
            };
            for (key, value) in rules {
                let Some(&(name, load)) = registry.iter().find(|&&(name, _)| name == key.get_ref()) else {
                    return Err(unknown_field(line_of(text, key.span().start), key.get_ref(), &names(registry)));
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

    /// The links of the `[scope]` table.
    #[must_use]
    pub fn links(&self) -> &[Link] {
        &self.links
    }
}

fn names(registry: &[(&'static str, Load)]) -> Vec<&'static str> {
    registry.iter().map(|&(name, _)| name).collect()
}

/// Refuses a link pattern that would silently match nothing.
fn validated_links(links: Vec<Link>) -> Result<Vec<Link>, ParseError> {
    let mut patterns = links.iter().flat_map(|link| std::iter::once(&link.from).chain(&link.also));
    match patterns.find_map(|text| Pattern::fault(text).map(|fault| (text, fault))) {
        Some((text, fault)) => Err(ParseError { line: None, message: format!("scope: pattern `{text}`: {fault}") }),
        None => Ok(links),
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
    let mut patterns = configured.files.iter().chain(&configured.exclude).chain(&configured.references);
    match patterns.find_map(|text| Pattern::fault(text).map(|fault| (text, fault))) {
        Some((text, fault)) => Err(refused(format!("pattern `{text}`: {fault}"))),
        None => Ok(()),
    }
}

/// Line (from 1) of the byte `offset` in `text`.
fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes().iter().take(offset).filter(|&&byte| byte == b'\n').count() + 1
}
