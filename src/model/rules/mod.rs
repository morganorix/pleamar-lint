//! The rules of the program and how the configuration turns them on.

pub mod abbreviation;
pub mod body_shape_property;
pub mod captured_name;
pub mod comment_language;
pub mod declared_names;
pub mod duplicate;
pub mod forbidden_pattern;
pub mod function_length;
pub mod header_comment;
pub mod layer_call;
pub mod literal_outside_let;
pub mod luau_global;
pub mod luau_types;
pub mod name_style;
pub mod nesting_depth;
pub mod redrawn_motion;
pub mod redrawn_shape;
pub mod same_value;
pub mod shell_check;
pub mod similar_code;
pub mod suspicious_code;
pub mod undeclared_write;
pub mod unsent_event;
pub mod unused_name;
pub mod whitespace;

mod identifier;
mod language;
pub(in crate::model) mod links;
mod luau_blocks;
mod luau_code;
mod luau_origins;
mod luau_project;
pub mod redrawn;
mod scene_names;
pub(in crate::model) mod scenes;

use crate::core::luau::without_long_texts;
use crate::core::pattern::{Pattern, is_matched};
use crate::model::configuration::{Configuration, ConfiguredRule, Load, ParseError};
use crate::model::exception::{self, Exceptions};
use crate::model::finding::{Finding, LineFinding};
use crate::model::rule::{Configurable, Rule, Source, numbered_lines};
use regex::Regex;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::LazyLock;

/// Every kind of rule of the program: its name (the `kind` setting) and how to build it.
pub(crate) const TABLE: &[(&str, Load)] = &[
    (abbreviation::NAME, ConfiguredRule::load::<abbreviation::Abbreviation>),
    (body_shape_property::NAME, ConfiguredRule::load::<body_shape_property::BodyShapeProperty>),
    (captured_name::NAME, ConfiguredRule::load::<captured_name::CapturedName>),
    (comment_language::NAME, ConfiguredRule::load::<comment_language::CommentLanguage>),
    (declared_names::NAME, ConfiguredRule::load::<declared_names::DeclaredNames>),
    (duplicate::NAME, ConfiguredRule::load::<duplicate::Duplicate>),
    (forbidden_pattern::NAME, ConfiguredRule::load::<forbidden_pattern::ForbiddenPattern>),
    (function_length::NAME, ConfiguredRule::load::<function_length::FunctionLength>),
    (header_comment::NAME, ConfiguredRule::load::<header_comment::HeaderComment>),
    (layer_call::NAME, ConfiguredRule::load::<layer_call::LayerCall>),
    (literal_outside_let::NAME, ConfiguredRule::load::<literal_outside_let::LiteralOutsideLet>),
    (luau_global::NAME, ConfiguredRule::load::<luau_global::LuauGlobal>),
    (luau_types::NAME, ConfiguredRule::load::<luau_types::LuauTypes>),
    (name_style::NAME, ConfiguredRule::load::<name_style::NameStyle>),
    (nesting_depth::NAME, ConfiguredRule::load::<nesting_depth::NestingDepth>),
    (redrawn_motion::NAME, ConfiguredRule::load::<redrawn_motion::RedrawnMotion>),
    (redrawn_shape::NAME, ConfiguredRule::load::<redrawn_shape::RedrawnShape>),
    (same_value::NAME, ConfiguredRule::load::<same_value::SameValue>),
    (shell_check::NAME, ConfiguredRule::load::<shell_check::ShellCheck>),
    (similar_code::NAME, ConfiguredRule::load::<similar_code::SimilarCode>),
    (suspicious_code::NAME, ConfiguredRule::load::<suspicious_code::SuspiciousCode>),
    (undeclared_write::NAME, ConfiguredRule::load::<undeclared_write::UndeclaredWrite>),
    (unsent_event::NAME, ConfiguredRule::load::<unsent_event::UnsentEvent>),
    (unused_name::NAME, ConfiguredRule::load::<unused_name::UnusedName>),
    (whitespace::NAME, ConfiguredRule::load::<whitespace::Whitespace>),
];

impl Configuration {
    /// Reads a configuration from its TOML `text`, with the rules of the program.
    ///
    /// # Errors
    ///
    /// Malformed TOML, a wrong type, an unknown key or kind, a malformed rule name, a rule with an
    /// empty `files` list, a pattern that [`Pattern::fault`] refuses or an option a rule refuses.
    pub fn parse(text: &str) -> Result<Self, ParseError> {
        Self::parse_with(text, TABLE)
    }
}

/// The name and the proposed name that a finding of `name-style` or `abbreviation` carries in its message.
#[must_use]
pub fn read_naming_message(message: &str) -> Option<(String, Option<String>)> {
    identifier::read_message(message)
}

/// Every word of the scene language that the rules know.
#[must_use]
pub fn vocabulary() -> BTreeSet<&'static str> {
    [language::SCENE_WORDS, language::CURSORS, language::UNITS].concat().into_iter().collect()
}

/// A kind of rule: its name (the `kind` setting) and how to build it.
pub type Kind = (&'static str, Load);

/// The kind `name`, whose rules are built by `R`: how a project adds its own kinds.
#[must_use]
pub fn kind<R: Configurable>(name: &'static str) -> Kind {
    (name, ConfiguredRule::load::<R>)
}

impl Configuration {
    /// Reads a configuration from its TOML `text`, with the rules of the program and the kinds
    /// of the `project`.
    ///
    /// # Errors
    ///
    /// Those of [`Configuration::parse`], and a project kind that has the name of a kind of the program.
    pub fn parse_with_project(text: &str, project: &[Kind]) -> Result<Self, ParseError> {
        if let Some((name, _)) = project.iter().find(|(name, _)| TABLE.iter().any(|(own, _)| own == name)) {
            return Err(ParseError { line: None, message: format!("project kind `{name}` is a kind of pleamar-lint") });
        }
        let registry: Vec<Kind> = TABLE.iter().chain(project).copied().collect();
        Self::parse_with(text, &registry)
    }
}

/// The `message` option of a rule, refused when empty.
pub(crate) fn required_message(message: String) -> Result<String, String> {
    if message.is_empty() { Err("option `message` is missing".to_owned()) } else { Ok(message) }
}

/// The function names of the option `name`, an empty one refused.
pub(crate) fn function_names(names: Vec<String>, name: &str) -> Result<BTreeSet<String>, String> {
    if names.iter().any(String::is_empty) {
        Err(format!("option `{name}` holds an empty function name"))
    } else {
        Ok(names.into_iter().collect())
    }
}

/// The `comment` option of a rule, refused when empty: an empty token would cut every line at
/// its start and leave the rule silent.
pub(crate) fn optional_comment(comment: Option<String>, option: &str) -> Result<Option<String>, String> {
    if comment.as_deref() == Some("") { Err(format!("option `{option}` is empty")) } else { Ok(comment) }
}

/// The limit set by the option `name`, `default` without it: an integer, 1 or more.
pub(crate) fn limit(value: Option<toml::Value>, name: &str, default: usize) -> Result<usize, String> {
    let Some(value) = value else { return Ok(default) };
    let number = value.as_integer().and_then(|number| usize::try_from(number).ok()).filter(|&number| number > 0);
    number.ok_or_else(|| format!("option `{name}` must be an integer, 1 or more, not `{value}`"))
}

/// Quoted text of a source line, escapes included.
pub(crate) static QUOTED: LazyLock<Regex> = LazyLock::new(|| compiled(r#""(?:[^"\\]|\\.)*""#));

/// Compiles a pattern written in the source of a rule.
pub(crate) fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("constant pattern {pattern}: {error}"))
}

/// A regular expression written in the configuration (syntax of the `regex` crate).
#[derive(Debug, Clone)]
pub struct ConfiguredPattern(pub Regex);

impl<'de> Deserialize<'de> for ConfiguredPattern {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Regex::new(&text).map(Self).map_err(|error| serde::de::Error::custom(format!("pattern `{text}`: {error}")))
    }
}

/// Token that starts a comment in Luau: the rules that get it read the long strings and the block comments too.
pub(crate) const LUAU_COMMENT: &str = "--";

/// `text` as the rules read it line by line: for Luau (`comment` is [`LUAU_COMMENT`]), without its long
/// strings and its comments. Lines keep their numbers.
pub(crate) fn readable<'text>(text: &'text str, comment: Option<&str>) -> Cow<'text, str> {
    if comment == Some(LUAU_COMMENT) { Cow::Owned(without_long_texts(text)) } else { Cow::Borrowed(text) }
}

/// The code of `line`: the text before `comment`, or the whole line without `comment`.
pub(crate) fn code_of<'line>(line: &'line str, comment: Option<&str>) -> &'line str {
    comment.and_then(|comment| split_comment(line, comment)).map_or(line, |(code, _)| code)
}

/// The code and the comment of `line`, cut at the first `comment` that is not inside a text between
/// double quotes (`"https://..."`). A `#` only starts a comment where a word starts: `$#`, `${name#*/}`.
pub(crate) fn split_comment<'line>(line: &'line str, comment: &str) -> Option<(&'line str, &'line str)> {
    line.match_indices(comment).find_map(|(start, _)| {
        let (code, rest) = line.split_at_checked(start)?;
        let starts_word = comment != "#"
            || code.chars().next_back().is_none_or(|before| before.is_whitespace() || ";&|()<>".contains(before));
        (starts_word && !ends_inside_text(code, comment)).then(|| (code, rest.strip_prefix(comment).unwrap_or(rest)))
    })
}

/// Whether a text opened in `code` is still open at its end: between double quotes, and in Luau and
/// shell (their `comment` says which) between apostrophes or backquotes too.
fn ends_inside_text(code: &str, comment: &str) -> bool {
    let (is_shell, is_luau) = (comment == "#", comment == LUAU_COMMENT);
    let (mut open, mut escaped) = (None, false);
    for letter in code.chars() {
        match letter {
            _ if escaped => escaped = false,
            // Between apostrophes, the shell has no escape.
            '\\' if !(is_shell && open == Some('\'')) => escaped = true,
            _ if open == Some(letter) => open = None,
            '"' if open.is_none() => open = Some(letter),
            '\'' | '`' if open.is_none() && (is_shell || is_luau) => open = Some(letter),
            _ => {}
        }
    }
    open.is_some()
}

/// A rule turned on by the configuration, with the files it reads.
#[derive(Clone)]
pub struct ActiveRule {
    name: &'static str,
    report: bool,
    rule: Arc<dyn Rule>,
    references: Vec<Pattern>,
    files: Vec<Pattern>,
    exclude: Vec<Pattern>,
}

impl ActiveRule {
    pub(crate) fn new(configured: &ConfiguredRule) -> Self {
        let patterns = |texts: &[String]| texts.iter().map(|text| Pattern::new(text)).collect();
        Self {
            name: configured.name,
            report: configured.report,
            rule: Arc::clone(&configured.rule),
            files: patterns(&configured.files),
            exclude: patterns(&configured.exclude),
            references: patterns(&configured.references),
        }
    }

    /// Name of the rule, as written in the configuration, in findings and in exceptions.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// What `--fix` may correct of the faults of the rule.
    #[must_use]
    pub fn fixer(&self) -> Option<crate::model::fix::Fixer> {
        self.rule.fixer()
    }

    /// Whether the findings of the rule are only reported (`report = true`).
    #[must_use]
    pub fn in_report(&self) -> bool {
        self.report
    }

    /// The rule itself.
    #[must_use]
    pub fn rule(&self) -> &dyn Rule {
        self.rule.as_ref()
    }

    /// Whether `relative_path` is one of the reference files of the rule.
    #[must_use]
    pub fn refers_to(&self, relative_path: &str) -> bool {
        is_matched(relative_path, &self.references)
    }

    /// Whether the rule has reference files.
    #[must_use]
    pub fn has_references(&self) -> bool {
        !self.references.is_empty()
    }

    /// The first reference pattern of the rule that matches none of `paths`.
    #[must_use]
    pub fn unmatched_reference(&self, paths: &[String]) -> Option<&str> {
        self.references.iter().find(|pattern| !paths.iter().any(|path| pattern.matches(path))).map(Pattern::as_str)
    }

    /// Whether the rule reads the file `relative_path`.
    #[must_use]
    pub fn reads(&self, relative_path: &str) -> bool {
        is_matched(relative_path, &self.files) && !is_matched(relative_path, &self.exclude)
    }
}

/// The rules the configuration turns on, by name.
#[must_use]
pub fn active_rules(configuration: &Configuration) -> Vec<ActiveRule> {
    configuration.rules().filter(|configured| configured.enabled).map(ActiveRule::new).collect()
}

/// What a check needs besides the file: the names an exception may give and the reference
/// files of the rules, read once.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'run> {
    /// Names of every configured rule.
    pub known_rules: &'run [&'run str],
    /// Reference files of the rules.
    pub references: &'run [Source<'run>],
}

fn exceptions_of(relative_path: &str, text: &str, known_rules: &[&str]) -> (Exceptions, Vec<LineFinding>) {
    match exception::comment_token_of(relative_path, text) {
        Some(comment) => Exceptions::scan(text, comment, known_rules),
        None => (Exceptions::default(), Vec::new()),
    }
}

/// The text of each line of `text`, without its edge spaces; what the baseline recognises a fault by.
fn trimmed_lines(text: &str) -> Vec<&str> {
    numbered_lines(text).map(|(_, line)| line.trim()).collect()
}

fn source_of(lines: &[&str], line: usize) -> String {
    line.checked_sub(1).and_then(|index| lines.get(index)).copied().unwrap_or_default().to_owned()
}

/// Each finding of `findings`, given with the path of its file, with the index of that file in
/// `files` instead: what a rule that compares several files returns.
fn with_file_index(
    files: &[Source<'_>],
    findings: impl Iterator<Item = (String, LineFinding)>,
) -> Vec<(usize, LineFinding)> {
    findings
        .filter_map(|(path, finding)| Some((files.iter().position(|source| source.path == path)?, finding)))
        .collect()
}

/// A finding of the file `path`, whose trimmed `lines` are given.
fn located<'file>(path: &'file str, lines: &'file [&str]) -> impl Fn(usize, &'static str, String) -> Finding + 'file {
    move |line, rule, message| Finding {
        path: path.to_owned(),
        line,
        rule,
        message,
        source: source_of(lines, line),
        doubt: false,
    }
}

/// The findings of the rule `name` made of `kept`, doubts marked as such.
fn placed(
    finding: &impl Fn(usize, &'static str, String) -> Finding,
    name: &'static str,
    kept: Vec<LineFinding>,
) -> impl Iterator<Item = Finding> {
    kept.into_iter().map(move |one| {
        let doubt = one.is_doubt();
        Finding { doubt, ..finding(one.line, name, one.message) }
    })
}

/// Findings of the rule `name` that no exception allows; the exceptions that allowed one go to `used`.
fn unsilenced(
    exceptions: &Exceptions,
    name: &'static str,
    found: impl IntoIterator<Item = LineFinding>,
    used: &mut BTreeSet<(usize, String)>,
) -> Vec<LineFinding> {
    let mut kept = Vec::new();
    for one in found {
        let markers = exceptions.markers_covering(one.line, name);
        if markers.is_empty() {
            kept.push(one);
        }
        used.extend(markers.into_iter().map(|marker| (marker, name.to_owned())));
    }
    kept
}

/// Findings of the file `relative_path`, whose content is `text`: every rule of `rules` that reads
/// it, minus the lines its exceptions allow, plus its malformed exceptions and those that allow
/// nothing from a rule that read the file. Rules comparing several files give theirs through
/// [`check_together`]. Not sorted.
#[must_use]
pub fn check_file(relative_path: &str, text: &str, rules: &[ActiveRule], context: Context<'_>) -> Vec<Finding> {
    let (exceptions, malformed) = exceptions_of(relative_path, text, context.known_rules);
    let lines = trimmed_lines(text);
    let finding = located(relative_path, &lines);
    let mut findings: Vec<Finding> =
        malformed.into_iter().map(|found| finding(found.line, exception::RULE, found.message)).collect();
    let mut used = BTreeSet::new();
    let judging: Vec<&ActiveRule> =
        rules.iter().filter(|active| active.reads(relative_path) && !active.rule().several_files()).collect();
    for active in &judging {
        let references: Vec<Source<'_>> =
            context.references.iter().filter(|source| active.refers_to(source.path)).copied().collect();
        let found = unsilenced(
            &exceptions,
            active.name(),
            active.rule().check_source(Source { path: relative_path, text }, &references),
            &mut used,
        );
        findings.extend(placed(&finding, active.name(), found));
    }
    findings.extend(
        exceptions
            .unused(&used, |name| judging.iter().any(|active| active.name() == name))
            .into_iter()
            .map(|found| finding(found.line, exception::RULE, found.message)),
    );
    findings
}

/// Findings of the rule `active`, which compares several files, on its `files`, minus the lines
/// their exceptions allow, plus the exceptions for `active` that allow nothing. Malformed
/// exceptions are left to [`check_file`]. Not sorted.
#[must_use]
pub fn check_together(active: &ActiveRule, files: &[Source<'_>], known_rules: &[&str]) -> Vec<Finding> {
    check_found(active, files, &active.rule().check_files(files), known_rules)
}

/// Like [`check_together`], with the findings `found` already made (those of a rule that runs a
/// tool), each with the index of its file in `files`.
#[must_use]
pub fn check_found(
    active: &ActiveRule,
    files: &[Source<'_>],
    found: &[(usize, LineFinding)],
    known_rules: &[&str],
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for (index, source) in files.iter().enumerate() {
        let (exceptions, _) = exceptions_of(source.path, source.text, known_rules);
        let lines = trimmed_lines(source.text);
        let finding = located(source.path, &lines);
        let mut used = BTreeSet::new();
        let own = found.iter().filter(|(found_index, _)| *found_index == index).map(|(_, one)| one.clone());
        let kept = unsilenced(&exceptions, active.name(), own, &mut used);
        findings.extend(placed(&finding, active.name(), kept));
        findings.extend(
            exceptions
                .unused(&used, |name| name == active.name())
                .into_iter()
                .map(|unused| finding(unused.line, exception::RULE, unused.message)),
        );
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_token_inside_a_text_starts_no_comment() {
        assert_eq!(split_comment(r#"let a = "https://b" // note"#, "//"), Some((r#"let a = "https://b" "#, " note")));
        assert_eq!(split_comment(r#"local a = "x \" -- y""#, "--"), None);
        assert_eq!(code_of(r#"let a = "https://b""#, Some("//")), r#"let a = "https://b""#);
        assert_eq!(code_of("let a = 1 // it's \"b", Some("//")), "let a = 1 ");
    }

    #[test]
    fn in_a_shell_a_comment_starts_a_word() {
        for code in ["[ $# -le 5 ] || exit 2", "echo ${#name} ${path#*/} ${path##*/}", "echo $((16#ff)) a#b"] {
            assert_eq!(split_comment(code, "#"), None, "{code}");
        }
        assert_eq!(split_comment("[ $# -le 5 ] # note", "#"), Some(("[ $# -le 5 ] ", " note")));
        assert_eq!(split_comment("run;# note", "#"), Some(("run;", " note")));
        assert_eq!(split_comment("# note", "#"), Some(("", " note")));
        assert_eq!(split_comment("a=1// note", "//"), Some(("a=1", " note")));
    }

    #[test]
    fn project_kind_with_the_name_of_a_kind_of_the_program_is_refused() {
        let project = [kind::<whitespace::Whitespace>("whitespace")];
        let error = Configuration::parse_with_project("", &project).err().unwrap();
        assert_eq!(error.message, "project kind `whitespace` is a kind of pleamar-lint");
    }

    #[test]
    fn absent_or_disabled_rules_do_not_run() {
        let text = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\nexclude = [\"tests/x.sh\"]\n\
                    [rules.luau-global]\nenabled = false\nfiles = [\"*.luau\"]\n";
        let active = active_rules(&Configuration::parse(text).unwrap());
        let names: Vec<&str> = active.iter().map(ActiveRule::name).collect();
        assert_eq!(names, ["whitespace"]);
        assert!(active[0].reads("bin/a.sh"));
        assert!(!active[0].reads("tests/x.sh"));
    }
}
