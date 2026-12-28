//! Configuration of a project (`<project>/.pleamar-lint/config.toml`), described in `docs/config.md`.
//!
//! Every table refuses unknown keys: a typo must stop the run, not silence a rule.

use crate::core::fingerprint::{fingerprint, joined};
use crate::core::pattern::Pattern;
use crate::model::baseline;
use crate::model::exception;
use crate::model::installed::Installed;
use crate::model::level::{Level, Levels};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::line_of;
use crate::model::syntax;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use toml::de::{DeTable, DeValue, ValueDeserializer};

/// Builds the rule named by its first argument from its `[rules.<name>]` table.
pub type Load = fn(&'static str, ValueDeserializer<'_>) -> Result<ConfiguredRule, toml::de::Error>;

/// Whole configuration file: the rules of its `[rules]` table (a rule absent from it does not run)
/// and the `[scope]` of the project.
#[derive(Clone, Default)]
pub struct Configuration {
    rules: BTreeMap<&'static str, ConfiguredRule>,
    links: Vec<Link>,
    levels: Levels,
    project: ProjectTable,
}

/// One `[rules.<name>]` table, with its rule built from its options.
#[derive(Clone)]
pub struct ConfiguredRule {
    /// Name of the rule: the key of its table, written in findings and exceptions.
    pub name: &'static str,
    /// Whether the rule runs.
    pub enabled: bool,
    /// Whether its findings are only reported (`report = true`): they never fail a run.
    pub report: bool,
    /// Patterns of the files the rule reads.
    pub files: Vec<String>,
    /// Patterns of files left out.
    pub exclude: Vec<String>,
    /// Patterns of the files the rule reads to judge the others.
    pub references: Vec<String>,
    /// The rule itself.
    pub rule: Arc<dyn Rule>,
    /// The same rule, when it judges files as the run read them.
    pub(crate) reading: Option<Arc<dyn ReadingRule>>,
    /// Fingerprint of its whole table, `kind` included, whatever its layout and its comments.
    pub(crate) settings: String,
}

impl ConfiguredRule {
    /// Reads the settings of one rule, and builds it.
    ///
    /// # Errors
    ///
    /// A wrong type or an unknown key.
    pub fn load<R: Configurable>(name: &'static str, value: ValueDeserializer<'_>) -> Result<Self, toml::de::Error> {
        Self::built::<R>(name, value, |rule| (rule, None))
    }

    /// [`ConfiguredRule::load`] for a rule that judges files as the run read them.
    pub(crate) fn load_reading<R: Configurable + ReadingRule>(
        name: &'static str,
        value: ValueDeserializer<'_>,
    ) -> Result<Self, toml::de::Error> {
        Self::built::<R>(name, value, |rule| (Arc::clone(&rule) as Arc<dyn Rule>, Some(rule)))
    }

    /// The settings of one rule, with the rule as `shared` gives it to those that run it.
    fn built<R: Configurable>(
        name: &'static str,
        value: ValueDeserializer<'_>,
        shared: impl FnOnce(Arc<R>) -> (Arc<dyn Rule>, Option<Arc<dyn ReadingRule>>),
    ) -> Result<Self, toml::de::Error> {
        let settings = RuleSettings::<R::Options>::deserialize(value)?;
        let rule = R::configured(settings.options)
            .map_err(|message| <toml::de::Error as serde::de::Error>::custom(format!("rule `{name}`: {message}")))?;
        let (rule, reading) = shared(Arc::new(rule));
        Ok(Self {
            name,
            enabled: settings.enabled,
            report: settings.report,
            files: settings.files,
            exclude: settings.exclude,
            references: settings.references,
            rule,
            reading,
            settings: String::new(),
        })
    }
}

/// The `[project]` table.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectSettings {
    #[serde(default)]
    ignore: Vec<String>,
    #[serde(default)]
    installed: Vec<InstalledFolder>,
}

/// One `[[project.installed]]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstalledFolder {
    from: String,
    to: String,
}

/// What the `[project]` table says of the files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectTable {
    /// Those never read.
    pub ignored: Ignored,
    /// Those that take another place once installed.
    pub installed: Installed,
}

/// The folders and files never read (`[project] ignore`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ignored(Vec<Pattern>);

impl Ignored {
    /// Whether the relative `path`, or a folder holding it, matches a pattern.
    #[must_use]
    pub fn contains(&self, path: &str) -> bool {
        let ends = path.match_indices('/').map(|(end, _)| end).chain([path.len()]);
        ends.filter_map(|end| path.get(..end)).any(|start| self.0.iter().any(|pattern| pattern.matches(start)))
    }
}

impl ProjectTable {
    /// Reads the `[project]` table of a configuration `text`, and no other: renaming and proofs
    /// do not build the rules.
    ///
    /// # Errors
    ///
    /// Malformed TOML, an unknown key, a pattern that [`Pattern::fault`] refuses or a folder that
    /// [`Installed::add`] does.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        for (key, value) in DeTable::parse(text).map_err(|error| refused(text, &error))?.into_inner() {
            if key.get_ref() == "project" {
                return Self::read(text, value);
            }
        }
        Ok(Self::default())
    }

    fn read(text: &str, value: toml::Spanned<DeValue<'_>>) -> Result<Self, ParseError> {
        let settings =
            ProjectSettings::deserialize(ValueDeserializer::from(value)).map_err(|error| refused(text, &error))?;
        let wrong = |message: String| ParseError { line: None, message };
        if let Some((one, fault)) = settings.ignore.iter().find_map(|one| Some((one, Pattern::fault(one)?))) {
            return Err(wrong(format!("project: pattern `{one}`: {fault}")));
        }
        let mut installed = Installed::default();
        for InstalledFolder { from, to } in &settings.installed {
            installed.add(from, to).map_err(|fault| wrong(format!("project.installed: {fault}")))?;
        }
        Ok(Self { ignored: Ignored(settings.ignore.iter().map(|one| Pattern::new(one)).collect()), installed })
    }
}

/// The configuration as written, with its lines: what `--structure` judges. No rule is built, so
/// that the kinds of a project, unknown here, are read like the others.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    /// The lines of the file, for the comments.
    pub lines: Vec<String>,
    /// The line of `[project] ignore`.
    pub ignore_line: Option<usize>,
    /// The `[rules.<name>]` tables, in the order of their names.
    pub rules: Vec<WrittenRule>,
}

/// One `[rules.<name>]` table as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WrittenRule {
    /// The key of the table.
    pub name: String,
    /// Its kind: `kind`, or the name.
    pub kind: String,
    /// The line of its header.
    pub header: usize,
    /// The line of `enabled = false`.
    pub disabled: Option<usize>,
    /// The patterns of `files`, and their line.
    pub files: (usize, Vec<String>),
    /// The patterns of `exclude`, and their line.
    pub exclude: (usize, Vec<String>),
    /// The options.
    pub options: Vec<Setting>,
}

/// One option of a rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setting {
    /// Its key.
    pub key: String,
    /// Its line.
    pub line: usize,
    /// Its value, when it is a whole number.
    pub number: Option<i64>,
    /// The texts it holds, at any depth, with their lines.
    pub texts: Vec<(usize, String)>,
}

impl Written {
    /// Reads `text`; what has not the expected type is left out, as the check says it.
    ///
    /// # Errors
    ///
    /// Malformed TOML.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        let mut written = Self { lines: text.lines().map(str::to_owned).collect(), ..Self::default() };
        for (key, value) in DeTable::parse(text).map_err(|error| refused(text, &error))?.into_inner() {
            let DeValue::Table(table) = value.into_inner() else { continue };
            for (name, value) in table {
                let line = line_of(text, name.span().start);
                if key.get_ref() == "project" && name.get_ref() == "ignore" {
                    written.ignore_line = Some(line);
                } else if key.get_ref() == "rules" {
                    written.rules.push(written_rule(text, name.get_ref(), line, &value));
                }
            }
        }
        written.rules.sort_by(|first, second| first.name.cmp(&second.name));
        Ok(written)
    }
}

fn written_rule(text: &str, name: &str, header: usize, value: &toml::Spanned<DeValue<'_>>) -> WrittenRule {
    let mut rule = WrittenRule {
        name: name.to_owned(),
        kind: kind_of(value).unwrap_or(name).to_owned(),
        header,
        ..WrittenRule::default()
    };
    let DeValue::Table(table) = value.get_ref() else { return rule };
    for (key, value) in table {
        let line = line_of(text, key.span().start);
        let patterns = || texts_of(text, value).into_iter().map(|(_, one)| one).collect();
        match key.get_ref().as_ref() {
            "enabled" if matches!(value.get_ref(), DeValue::Boolean(false)) => rule.disabled = Some(line),
            "files" => rule.files = (line, patterns()),
            "exclude" => rule.exclude = (line, patterns()),
            "options" => {
                let DeValue::Table(options) = value.get_ref() else { continue };
                for (key, value) in options {
                    let number = match value.get_ref() {
                        DeValue::Integer(number) => number.as_str().parse().ok(),
                        _ => None,
                    };
                    rule.options.push(Setting {
                        key: key.get_ref().to_string(),
                        line: line_of(text, key.span().start),
                        number,
                        texts: texts_of(text, value),
                    });
                }
            }
            _ => {}
        }
    }
    rule
}

/// The texts a value holds, at any depth, with their lines.
fn texts_of(text: &str, value: &toml::Spanned<DeValue<'_>>) -> Vec<(usize, String)> {
    match value.get_ref() {
        DeValue::String(one) => vec![(line_of(text, value.span().start), one.to_string())],
        DeValue::Array(all) => all.iter().flat_map(|one| texts_of(text, one)).collect(),
        DeValue::Table(table) => table.iter().flat_map(|(_, one)| texts_of(text, one)).collect(),
        _ => Vec::new(),
    }
}

fn refused(text: &str, error: &toml::de::Error) -> ParseError {
    ParseError { line: error.span().map(|span| line_of(text, span.start)), message: error.message().to_owned() }
}

/// Settings shared by every rule, with the options `T` of the rule in a sub-table `options`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleSettings<T> {
    /// Kind of the rule (`forbidden-pattern`); default: the name of the rule. Read before the
    /// other settings, to choose how to build the rule.
    #[serde(default)]
    pub kind: Option<String>,
    /// Whether the rule runs (default: yes).
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    /// Whether the findings are only counted in one closing line and listed by `--plan`, never
    /// shown one by one and never changing the exit code (default: no).
    #[serde(default)]
    pub report: bool,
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
        let refused = |error: toml::de::Error| refused(text, &error);
        let mut configuration = Self::default();
        for (key, value) in DeTable::parse(text).map_err(refused)?.into_inner() {
            if key.get_ref() == "scope" {
                let settings = ScopeSettings::deserialize(ValueDeserializer::from(value)).map_err(refused)?;
                configuration.links = validated_links(settings.links)?;
                continue;
            }
            if key.get_ref() == "project" {
                configuration.project = ProjectTable::read(text, value)?;
                continue;
            }
            if key.get_ref() != "rules" {
                let line = line_of(text, key.span().start);
                return Err(unknown_field(line, key.get_ref(), &["project", "rules", "scope"]));
            }
            let line = line_of(text, value.span().start);
            let DeValue::Table(rules) = value.into_inner() else {
                return Err(ParseError { line: Some(line), message: "`rules` must be a table".to_owned() });
            };
            for (key, mut value) in rules {
                let key_line = line_of(text, key.span().start);
                let kind = kind_of(&value).unwrap_or(key.get_ref());
                let Some(&(kind_name, load)) = registry.iter().find(|&&(name, _)| name == kind) else {
                    let what = if kind == key.get_ref() { "field" } else { "kind" };
                    return Err(unknown(key_line, what, kind, &names(registry)));
                };
                let name = rule_name(key.get_ref(), kind_name)
                    .map_err(|message| ParseError { line: Some(key_line), message })?;
                let settings = fingerprint(settings_text(value.get_ref()).as_bytes());
                // `level` belongs to every rule: read here, then left out of the table of the rule.
                let level = match value.get_mut() {
                    DeValue::Table(table) => table.remove("level"),
                    _ => None,
                };
                let level = level.map(|level| Level::deserialize(ValueDeserializer::from(level))).transpose();
                let level = level.map_err(refused)?;
                let mut configured = load(name, ValueDeserializer::from(value)).map_err(refused)?;
                configured.settings = settings;
                validate(name, &configured)?;
                configuration.levels.set(name, level.unwrap_or_else(|| configured.rule.level()));
                configuration.rules.insert(name, configured);
            }
        }
        Ok(configuration)
    }

    /// Every configured rule, enabled or not, by name.
    pub fn rules(&self) -> impl Iterator<Item = &ConfiguredRule> {
        self.rules.values()
    }

    /// Names of every configured rule: the names an exception may give.
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        self.rules.keys().copied().collect()
    }

    /// The configured rule `name`, enabled or not.
    #[must_use]
    pub fn rule(&self, name: &str) -> Option<&ConfiguredRule> {
        self.rules.get(name)
    }

    /// The level of each configured rule: its `level` setting, or the one the rule gives.
    #[must_use]
    pub fn levels(&self) -> &Levels {
        &self.levels
    }

    /// What the `[project]` table leaves out.
    #[must_use]
    pub fn ignored(&self) -> &Ignored {
        &self.project.ignored
    }

    /// The folders that take another place once installed.
    #[must_use]
    pub fn installed(&self) -> &Installed {
        &self.project.installed
    }

    /// The links of the `[scope]` table.
    #[must_use]
    pub fn links(&self) -> &[Link] {
        &self.links
    }
}

/// The settings `value` in one text: two different ones never make the same, and neither the order of the keys
/// of a table nor the layout changes it.
fn settings_text(value: &DeValue<'_>) -> String {
    match value {
        DeValue::String(text) => format!("text {text}"),
        DeValue::Integer(number) => format!("integer {} {}", number.radix(), number.as_str()),
        DeValue::Float(number) => format!("float {}", number.as_str()),
        DeValue::Boolean(is_true) => format!("boolean {is_true}"),
        DeValue::Datetime(date) => format!("date {date}"),
        DeValue::Array(all) => {
            let parts: Vec<String> = all.iter().map(|one| settings_text(one.get_ref())).collect();
            format!("list {}", joined(&parts))
        }
        DeValue::Table(table) => {
            let sorted: BTreeMap<&str, String> =
                table.iter().map(|(key, one)| (key.get_ref().as_ref(), settings_text(one.get_ref()))).collect();
            let parts: Vec<String> = sorted.into_iter().flat_map(|(key, one)| [key.to_owned(), one]).collect();
            format!("table {}", joined(&parts))
        }
    }
}

/// The `kind` setting of a rule table, when it is a string.
fn kind_of<'text>(value: &'text toml::Spanned<DeValue<'_>>) -> Option<&'text str> {
    let DeValue::Table(table) = value.get_ref() else { return None };
    table.iter().find(|(key, _)| key.get_ref() == "kind").and_then(|(_, value)| match value.get_ref() {
        DeValue::String(kind) => Some(kind.as_ref()),
        _ => None,
    })
}

/// Name of the rule of the table `key`, of the kind `kind_name`.
fn rule_name(key: &str, kind_name: &'static str) -> Result<&'static str, String> {
    if key == kind_name {
        return Ok(kind_name);
    }
    let well_formed = key.starts_with(|letter: char| letter.is_ascii_lowercase())
        && key.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-');
    let reserved = [exception::RULE, exception::REPEATED_SEQUENCE, baseline::RULE, syntax::RULE];
    if !well_formed || reserved.contains(&key) {
        return Err(format!(
            "rule name `{key}`: lower-case letters, digits and `-`, not `exception`, `baseline`, `syntax` or `repeated-sequence`"
        ));
    }
    // The configuration is read once per run and its rule names live until the end of it:
    // leaking them gives the `&'static str` that findings carry, without a copy per finding.
    Ok(String::leak(key.to_owned()))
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
    unknown(line, "field", found, expected)
}

fn unknown(line: usize, what: &str, found: &str, expected: &[&str]) -> ParseError {
    let expected = expected.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    ParseError { line: Some(line), message: format!("unknown {what} `{found}`, expected one of {expected}") }
}

/// Refuses settings that would leave the rule `name` silent.
fn validate(name: &str, configured: &ConfiguredRule) -> Result<(), ParseError> {
    let refused = |what: String| ParseError { line: None, message: format!("rule `{name}`: {what}") };
    if configured.files.is_empty() {
        return Err(refused("`files` is empty".to_owned()));
    }
    if configured.rule.needs_references() && configured.references.is_empty() {
        return Err(refused("`references` is empty".to_owned()));
    }
    let mut patterns = configured.files.iter().chain(&configured.exclude).chain(&configured.references);
    match patterns.find_map(|text| Pattern::fault(text).map(|fault| (text, fault))) {
        Some((text, fault)) => Err(refused(format!("pattern `{text}`: {fault}"))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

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
    fn each_setting_changes_the_fingerprint_of_its_rule_and_the_layout_does_not() {
        let settings = |table: &str| {
            let text = format!("[rules.mine]\n{table}");
            Configuration::parse(&text).unwrap().rule("mine").unwrap().settings.clone()
        };
        let start = "kind = \"function-length\"\nfiles = [\"*.plm\", \"*.sh\"]\n";
        let written = settings(&format!("{start}[rules.mine.options]\nmax_lines = 80\n"));
        assert_eq!(
            settings("files = [ '*.plm',\n '*.sh' ] # why\noptions = { max_lines = 80 }\nkind = \"function-length\"\n"),
            written
        );
        let mut seen = BTreeSet::from([written]);
        for other in [
            "",
            "enabled = false\n",
            "report = true\n",
            "level = \"low\"\n",
            "exclude = [\"a.sh\"]\n",
            "references = [\"a.sh\"]\n",
            "[rules.mine.options]\nmax_lines = 81\n",
        ] {
            assert!(seen.insert(settings(&format!("{start}{other}"))), "{other}");
        }
        assert!(seen.insert(settings("kind = \"function-length\"\nfiles = [\"*.plm*.sh\"]\n")));
        assert!(seen.insert(settings("kind = \"whitespace\"\nfiles = [\"*.plm\", \"*.sh\"]\n")));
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
    fn empty_references_are_an_error_for_a_rule_that_needs_them() {
        let text = "[rules.springs]\nkind = \"declared-names\"\nfiles = [\"*.plm\"]\n\
                    options = { uses = '~(\\w+)', declarations = 'spring (\\w+)', message = \"unknown\" }\n";
        let error = Configuration::parse(text).err().unwrap();
        assert_eq!(error.message, "rule `springs`: `references` is empty");
    }

    #[test]
    fn empty_comment_is_an_error() {
        for kind in ["forbidden-pattern", "duplicate"] {
            let text = format!(
                "[rules.x]\nkind = \"{kind}\"\nfiles = [\"*\"]\noptions = {{ pattern = 'a', comment = '', message = 'm' }}\n"
            );
            let error = Configuration::parse(&text).err().unwrap();
            assert!(error.message.contains("rule `x`: option `comment` is empty"), "{kind}: {}", error.message);
        }
        let text = "[rules.x]\nkind = \"declared-names\"\nfiles = [\"*\"]\nreferences = [\"r\"]\n\
                    options = { uses = '(a)', declarations = '(a)', declaration_comment = '', message = 'm' }\n";
        let error = Configuration::parse(text).err().unwrap();
        assert!(error.message.contains("option `declaration_comment` is empty"), "{}", error.message);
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

    #[test]
    fn kind_gives_a_free_name() {
        let text = "[rules.colors]\nkind = \"forbidden-pattern\"\nfiles = [\"*.plm\"]\noptions = { pattern = '#', message = \"m\" }\n";
        let configuration = Configuration::parse(text).unwrap();
        assert_eq!(configuration.names(), ["colors"]);
        assert_eq!(configuration.rule("colors").unwrap().name, "colors");
    }

    #[test]
    fn unknown_kind_is_an_error_with_its_line() {
        let error = Configuration::parse("\n[rules.colors]\nkind = \"forbiden\"\nfiles = [\"*\"]\n").err().unwrap();
        assert_eq!(error.line, Some(2));
        assert!(error.message.starts_with("unknown kind `forbiden`, expected one of"), "{}", error.message);
    }

    #[test]
    fn malformed_name_is_an_error() {
        for name in ["Colors", "\"my colors\"", "exception", "baseline", "syntax"] {
            let text = format!("[rules.{name}]\nkind = \"whitespace\"\nfiles = [\"*\"]\n");
            let error = Configuration::parse(&text).err().unwrap();
            assert!(error.message.starts_with("rule name `"), "{name}: {}", error.message);
        }
    }

    #[test]
    fn missing_required_option_is_an_error() {
        let text = "[rules.colors]\nkind = \"forbidden-pattern\"\nfiles = [\"*\"]\noptions = { message = \"m\" }\n";
        let error = Configuration::parse(text).err().unwrap();
        assert_eq!(error.message, "rule `colors`: option `pattern` is missing");
    }

    #[test]
    fn malformed_pattern_option_is_an_error() {
        let text = "[rules.colors]\nkind = \"forbidden-pattern\"\nfiles = [\"*\"]\noptions = { pattern = '(', message = \"m\" }\n";
        let error = Configuration::parse(text).err().unwrap();
        assert!(error.message.starts_with("pattern `(`: "), "{}", error.message);
    }
}
