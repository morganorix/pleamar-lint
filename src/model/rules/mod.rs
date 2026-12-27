//! The rules of the program and how the configuration turns them on.

pub mod abbreviation;
pub mod accessible_control;
pub mod body_shape_property;
pub mod captured_name;
pub mod comment_language;
pub mod declared_names;
pub mod duplicate;
pub mod file_dependency;
pub mod forbidden_pattern;
pub mod function_length;
pub mod header_comment;
pub mod idle_property;
pub mod injected_command;
pub mod layer_call;
pub mod literal_outside_let;
pub mod luau_global;
pub mod luau_types;
pub mod missing_keyboard;
pub mod missing_permission;
pub mod name_style;
pub mod nesting_depth;
pub mod redrawn_motion;
pub mod redrawn_shape;
pub mod refused_argument;
pub mod same_value;
pub mod scene_check;
pub mod shell_check;
pub mod similar_code;
pub mod suspicious_code;
pub mod undeclared_write;
pub mod unguarded_control;
pub mod unknown_name;
pub mod unsafe_script;
pub mod unsent_event;
pub mod unused_name;
pub mod unused_permission;
pub mod whitespace;
pub mod written_secret;

pub(in crate::model) mod common;
mod identifier;
pub mod redrawn;

use crate::core::pattern::{Pattern, is_matched};
use crate::model::ReadFile;
use crate::model::configuration::{Configuration, ConfiguredRule, Load, ParseError};
use crate::model::exception::{self, Exceptions};
use crate::model::facts::file::hidden_in;
use crate::model::facts::language;
use crate::model::facts::secrets::without_keys;
use crate::model::finding::{Finding, LineFinding};
use crate::model::maps::Maps;
use crate::model::rule::{Allowed, Configurable, ReadingRule, Rule};
use crate::model::source::{Source, numbered_lines};
use crate::model::syntax;
pub use common::ConfiguredPattern;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Every kind of rule of the program: its name (the `kind` setting) and how to build it.
pub(crate) const TABLE: &[(&str, Load)] = &[
    (accessible_control::NAME, ConfiguredRule::load_reading::<accessible_control::AccessibleControl>),
    (abbreviation::NAME, ConfiguredRule::load::<abbreviation::Abbreviation>),
    (body_shape_property::NAME, ConfiguredRule::load_reading::<body_shape_property::BodyShapeProperty>),
    (captured_name::NAME, ConfiguredRule::load_reading::<captured_name::CapturedName>),
    (comment_language::NAME, ConfiguredRule::load::<comment_language::CommentLanguage>),
    (declared_names::NAME, ConfiguredRule::load::<declared_names::DeclaredNames>),
    (duplicate::NAME, ConfiguredRule::load::<duplicate::Duplicate>),
    (file_dependency::NAME, ConfiguredRule::load_reading::<file_dependency::FileDependency>),
    (forbidden_pattern::NAME, ConfiguredRule::load::<forbidden_pattern::ForbiddenPattern>),
    (function_length::NAME, ConfiguredRule::load_reading::<function_length::FunctionLength>),
    (header_comment::NAME, ConfiguredRule::load::<header_comment::HeaderComment>),
    (idle_property::NAME, ConfiguredRule::load_reading::<idle_property::IdleProperty>),
    (injected_command::NAME, ConfiguredRule::load_reading::<injected_command::InjectedCommand>),
    (layer_call::NAME, ConfiguredRule::load_reading::<layer_call::LayerCall>),
    (literal_outside_let::NAME, ConfiguredRule::load_reading::<literal_outside_let::LiteralOutsideLet>),
    (luau_global::NAME, ConfiguredRule::load_reading::<luau_global::LuauGlobal>),
    (luau_types::NAME, ConfiguredRule::load::<luau_types::LuauTypes>),
    (missing_keyboard::NAME, ConfiguredRule::load_reading::<missing_keyboard::MissingKeyboard>),
    (missing_permission::NAME, ConfiguredRule::load_reading::<missing_permission::MissingPermission>),
    (refused_argument::NAME, ConfiguredRule::load_reading::<refused_argument::RefusedArgument>),
    (name_style::NAME, ConfiguredRule::load::<name_style::NameStyle>),
    (nesting_depth::NAME, ConfiguredRule::load_reading::<nesting_depth::NestingDepth>),
    (redrawn_motion::NAME, ConfiguredRule::load_reading::<redrawn_motion::RedrawnMotion>),
    (redrawn_shape::NAME, ConfiguredRule::load_reading::<redrawn_shape::RedrawnShape>),
    (same_value::NAME, ConfiguredRule::load::<same_value::SameValue>),
    (scene_check::NAME, ConfiguredRule::load::<scene_check::SceneCheck>),
    (shell_check::NAME, ConfiguredRule::load::<shell_check::ShellCheck>),
    (similar_code::NAME, ConfiguredRule::load::<similar_code::SimilarCode>),
    (suspicious_code::NAME, ConfiguredRule::load_reading::<suspicious_code::SuspiciousCode>),
    (undeclared_write::NAME, ConfiguredRule::load_reading::<undeclared_write::UndeclaredWrite>),
    (unguarded_control::NAME, ConfiguredRule::load_reading::<unguarded_control::UnguardedControl>),
    (unknown_name::NAME, ConfiguredRule::load_reading::<unknown_name::UnknownName>),
    (unsafe_script::NAME, ConfiguredRule::load_reading::<unsafe_script::UnsafeScript>),
    (unsent_event::NAME, ConfiguredRule::load_reading::<unsent_event::UnsentEvent>),
    (unused_name::NAME, ConfiguredRule::load_reading::<unused_name::UnusedName>),
    (unused_permission::NAME, ConfiguredRule::load_reading::<unused_permission::UnusedPermission>),
    (whitespace::NAME, ConfiguredRule::load::<whitespace::Whitespace>),
    (written_secret::NAME, ConfiguredRule::load_reading::<written_secret::WrittenSecret>),
];

/// The names of every kind of rule of the program.
#[must_use]
pub fn kind_names() -> BTreeSet<&'static str> {
    TABLE.iter().map(|(name, _)| *name).collect()
}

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

/// A rule turned on by the configuration, with the files it reads.
#[derive(Clone)]
pub struct ActiveRule {
    name: &'static str,
    report: bool,
    rule: Arc<dyn Rule>,
    reading: Option<Arc<dyn ReadingRule>>,
    references: Vec<Pattern>,
    files: Vec<Pattern>,
    exclude: Vec<Pattern>,
    settings: String,
}

impl ActiveRule {
    pub(crate) fn new(configured: &ConfiguredRule) -> Self {
        let patterns = |texts: &[String]| texts.iter().map(|text| Pattern::new(text)).collect();
        Self {
            name: configured.name,
            report: configured.report,
            rule: Arc::clone(&configured.rule),
            reading: configured.reading.clone(),
            files: patterns(&configured.files),
            exclude: patterns(&configured.exclude),
            references: patterns(&configured.references),
            settings: configured.settings.clone(),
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

    /// Fingerprint of the whole table of the rule in the configuration.
    pub(crate) fn settings(&self) -> &str {
        &self.settings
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

/// The rules of `kind` that the configuration `text` turns on, built alone: `--structure` does not know
/// the kinds of the project, and does not judge the other rules. None when their settings are refused.
#[must_use]
pub fn rules_of_kind(text: &str, kind: &str) -> Vec<ActiveRule> {
    let is_of_kind =
        |name: &str, rule: &toml::Value| rule.get("kind").and_then(toml::Value::as_str).unwrap_or(name) == kind;
    let Some(toml::Value::Table(mut rules)) = text.parse::<toml::Table>().ok().and_then(|mut all| all.remove("rules"))
    else {
        return Vec::new();
    };
    rules.retain(|name, rule| is_of_kind(name, rule));
    let alone = toml::Table::from_iter([("rules".to_owned(), toml::Value::Table(rules))]);
    Configuration::parse(&alone.to_string()).map_or_else(|_| Vec::new(), |configuration| active_rules(&configuration))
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

/// A finding of the file `path`, whose trimmed `lines` are given; `hidden` takes the secrets out of
/// what it quotes.
fn located<'file>(
    path: &'file str,
    lines: &'file [&str],
    hidden: impl Fn(String) -> String + 'file,
) -> impl Fn(usize, &'static str, String) -> Finding + 'file {
    let hidden = move |text| without_keys(hidden(text));
    move |line, rule, message| Finding {
        path: path.to_owned(),
        line,
        rule,
        message: hidden(message),
        source: hidden(source_of(lines, line)),
        doubt: false,
        options: Vec::new(),
    }
}

/// The findings of the rule `name` made of `kept`, doubts marked as such, in a file whose comments start
/// with `comment`.
fn placed(
    finding: &impl Fn(usize, &'static str, String) -> Finding,
    name: &'static str,
    comment: Option<&'static str>,
    kept: Vec<LineFinding>,
) -> impl Iterator<Item = Finding> {
    kept.into_iter().map(move |mut one| {
        let doubt = one.is_doubt();
        let own_source = one.take_source();
        let allowing = comment.filter(|_| one.is_allowable()).map(|comment| {
            let written = exception::comment_allowing(comment, name);
            format!("keep it, with this comment above it and your reason at the end: `{written}`")
        });
        // Hidden like the message.
        let options = one.options().iter().cloned().chain(allowing);
        let options = options.map(|option| finding(one.line, name, option).message).collect();
        let found = finding(one.line, name, one.message);
        Finding { doubt, source: own_source.unwrap_or(found.source), options, ..found }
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
/// it, minus the lines its exceptions allow, plus what is badly written in it ([`syntax`]), its malformed exceptions
/// and those that allow nothing from a rule that read the file. Rules comparing several files give theirs through
/// [`check_together`]. Not sorted.
#[must_use]
pub fn check_file(relative_path: &str, text: &str, rules: &[ActiveRule], context: Context<'_>) -> Vec<Finding> {
    check_read_file(&ReadFile::new(relative_path, text), rules, context)
}

/// [`check_file`] on a file already read, whose trees the rules share. Not sorted.
#[must_use]
pub fn check_read_file(file: &ReadFile<'_>, rules: &[ActiveRule], context: Context<'_>) -> Vec<Finding> {
    let Source { path: relative_path, text } = file.source();
    let (exceptions, malformed) = exceptions_of(relative_path, text, context.known_rules);
    let lines = trimmed_lines(text);
    let finding = located(relative_path, &lines, |quoted| file.secrets().hide(quoted));
    let mut findings: Vec<Finding> =
        malformed.into_iter().map(|found| finding(found.line, exception::RULE, found.message)).collect();
    let mut used = BTreeSet::new();
    let comment = exception::comment_token_of(relative_path, text);
    let mut badly_written = unsilenced(&exceptions, syntax::RULE, syntax::check(file), &mut used);
    // One place is enough, chosen after the exceptions: the one they allow must not hide the next.
    badly_written.truncate(1);
    findings.extend(placed(&finding, syntax::RULE, comment, badly_written));
    let judging: Vec<&ActiveRule> =
        rules.iter().filter(|active| active.reads(relative_path) && !active.rule().several_files()).collect();
    for active in &judging {
        let references: Vec<Source<'_>> =
            context.references.iter().filter(|source| active.refers_to(source.path)).copied().collect();
        let found = match &active.reading {
            Some(rule) => rule.check_read(file),
            None => active.rule().check_source(file.source(), &references),
        };
        let found = unsilenced(&exceptions, active.name(), found, &mut used);
        findings.extend(placed(&finding, active.name(), comment, found));
    }
    findings.extend(
        exceptions
            .unused(&used, |name| name == syntax::RULE || judging.iter().any(|active| active.name() == name))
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
    check_read_together(active, files, known_rules, &Maps::default())
}

/// [`check_together`] in a run: the maps built from the same files are shared with the other rules.
#[must_use]
pub fn check_read_together<'files>(
    active: &ActiveRule,
    files: &[Source<'files>],
    known_rules: &[&str],
    maps: &Maps<'files>,
) -> Vec<Finding> {
    let found = match &active.reading {
        Some(rule) => rule.check_read_files(files, maps),
        None => active.rule().check_files(files),
    };
    found_together(active, files, &found, known_rules, maps)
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
    found_together(active, files, found, known_rules, &Maps::default())
}

/// [`check_found`], the files being those that `maps` read. What a finding quotes may come from any
/// of them.
fn found_together<'files>(
    active: &ActiveRule,
    files: &[Source<'files>],
    found: &[(usize, LineFinding)],
    known_rules: &[&str],
    maps: &Maps<'files>,
) -> Vec<Finding> {
    let reads = maps.read(files);
    let hidden = |quoted| hidden_in(&reads, quoted);
    let mut findings = Vec::new();
    let mut allowed = Vec::new();
    for (index, source) in files.iter().enumerate() {
        let (exceptions, _) = exceptions_of(source.path, source.text, known_rules);
        let lines = trimmed_lines(source.text);
        let finding = located(source.path, &lines, hidden);
        let mut used = BTreeSet::new();
        let own = found.iter().filter(|(found_index, _)| *found_index == index).map(|(_, one)| one.clone());
        let (settings, own): (Vec<LineFinding>, Vec<LineFinding>) = own.partition(|one| one.setting().is_some());
        findings.extend(settings.into_iter().filter_map(|one| {
            let stage = one.setting()?.to_owned();
            Some(Finding::of_setting(active.name(), stage, one.message, false))
        }));
        allowed.extend(own.iter().filter_map(|one| {
            let line = *exceptions.markers_covering(one.line, active.name()).first()?;
            let reason = exceptions.reason(line, active.name())?.to_owned();
            Some(Allowed { stages: one.stages()?.clone(), path: source.path, line, reason })
        }));
        let kept = unsilenced(&exceptions, active.name(), own, &mut used);
        findings.extend(placed(&finding, active.name(), exception::comment_token_of(source.path, source.text), kept));
        findings.extend(
            exceptions
                .unused(&used, |name| name == active.name())
                .into_iter()
                .map(|unused| finding(unused.line, exception::RULE, unused.message)),
        );
    }
    let asked = active.reading.iter().flat_map(|rule| rule.asked(&allowed));
    // Hidden like any message: it quotes the reasons.
    let finding = located("", &[], hidden);
    findings.extend(asked.map(|(stage, question)| {
        let message = finding(0, active.name(), question).message;
        Finding::of_setting(active.name(), stage, message, true)
    }));
    findings
}

#[cfg(test)]
mod tests {
    use super::*;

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
