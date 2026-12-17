//! Configuration of a project (`<project>/.pleamar-lint/config.toml`), described in `docs/config.md`.
//!
//! Every table refuses unknown keys: a typo must stop the run, not silence a rule.

use serde::Deserialize;

/// Whole configuration file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    /// Settings of each rule; a rule absent from this table does not run.
    #[serde(default)]
    pub rules: Rules,
}

/// One optional entry per rule of the program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// `[rules.whitespace]`.
    pub whitespace: Option<RuleSettings<NoOptions>>,
    /// `[rules.literal-outside-let]`.
    #[serde(rename = "literal-outside-let")]
    pub literal_outside_let: Option<RuleSettings<LiteralOptions>>,
    /// `[rules.luau-global]`.
    #[serde(rename = "luau-global")]
    pub luau_global: Option<RuleSettings<NoOptions>>,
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
    /// Malformed TOML, a wrong type, an unknown key, or a rule with an empty `files` list.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let configuration: Self = toml::from_str(text).map_err(|error| ParseError {
            line: error.span().map(|span| line_of(text, span.start)),
            message: error.message().to_owned(),
        })?;
        configuration.validate()?;
        Ok(configuration)
    }

    fn validate(&self) -> Result<(), ParseError> {
        let rules = &self.rules;
        let empty = [
            ("whitespace", rules.whitespace.as_ref().map(|settings| settings.files.is_empty())),
            ("literal-outside-let", rules.literal_outside_let.as_ref().map(|settings| settings.files.is_empty())),
            ("luau-global", rules.luau_global.as_ref().map(|settings| settings.files.is_empty())),
        ];
        match empty.into_iter().find(|&(_, is_empty)| is_empty == Some(true)) {
            Some((name, _)) => Err(ParseError { line: None, message: format!("rule `{name}`: `files` is empty") }),
            None => Ok(()),
        }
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
        let settings = configuration.rules.literal_outside_let.unwrap();
        assert!(settings.enabled);
        assert_eq!(settings.files, ["src/**/*.plm"]);
        assert_eq!(settings.options.allowed, ["0"]);
        assert!(configuration.rules.whitespace.is_none());
    }

    #[test]
    fn unknown_key_is_an_error_with_its_line() {
        let error = Configuration::parse("[rules.whitespace]\nfiles = [\"*\"]\nfile = [\"x\"]\n").unwrap_err();
        assert_eq!(error.line, Some(3));
        assert!(error.message.contains("unknown field `file`"), "{}", error.message);
    }

    #[test]
    fn unknown_rule_is_an_error() {
        let error = Configuration::parse("[rules.whitespaces]\nfiles = [\"*\"]\n").unwrap_err();
        assert!(error.message.contains("unknown field `whitespaces`"), "{}", error.message);
    }

    #[test]
    fn empty_file_list_is_an_error() {
        let error = Configuration::parse("[rules.luau-global]\nfiles = []\n").unwrap_err();
        assert_eq!(error.message, "rule `luau-global`: `files` is empty");
    }
}
