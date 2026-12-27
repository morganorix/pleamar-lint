//! Command line `pleamar-lint [--config FILE] [--all] [--scope] [--write-baseline] [--plan] [--format FORMAT] [--each] [ROOT]`,
//! `--help`, `--version`, `--init`, `--trust`, `--rename MAP [--dry-run]`,
//! `--fix [--dry-run] [FILE]...`, `--structure`,
//! `--same-names|--same-logic|--same-code BASE[..AFTER]`, and the `LINT*` variables.

use crate::model::error::Error;
use crate::model::format::Format;
use crate::model::proof::Proof;
use crate::service::files::is_folder;
use std::ffi::OsString;
use std::path::PathBuf;

/// What is told about the program itself, without reading any project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Information {
    /// `--help`, `-h`.
    Help,
    /// `--version`, `-V`.
    Version,
}

/// Whether the arguments ask about the program, which wins over everything else they say; the help
/// wins over the version.
pub fn information(arguments: impl IntoIterator<Item = OsString>) -> Option<Information> {
    let mut version = None;
    for argument in arguments {
        if argument == "-h" || argument == "--help" {
            return Some(Information::Help);
        }
        if argument == "-V" || argument == "--version" {
            version = Some(Information::Version);
        }
    }
    version
}

/// `--fix [--dry-run] [FILE]...`: correct what can be proven, then check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// Only show the changes.
    pub dry_run: bool,
    /// The files named; none for the usual scope.
    pub files: Vec<PathBuf>,
}

/// What is asked instead of checking the rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `--init`: write the starting configuration.
    Start,
    /// `--trust`: ask the user for the agreement to run the rules of the project.
    Trust,
    /// `--structure`: show how the project is built.
    Structure,
    /// `--rename MAP [--dry-run]`.
    Rename {
        /// The map file.
        map: PathBuf,
        /// Nothing is written.
        dry_run: bool,
    },
    /// `--same-names`, `--same-logic`, `--same-code`.
    Prove {
        /// Which one.
        proof: Proof,
        /// Git reference of the old version.
        base: String,
        /// Git reference of the new one; the working copy when absent.
        after: Option<String>,
    },
}

/// Which files a run reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// Every file of every active rule.
    All,
    /// Only these files, relative to the root (`/` separators): the entry for a list computed
    /// outside the runner (targeted scope, next lot).
    Files(Vec<String>),
}

/// Which part of the selection is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// Everything, as asked (`--all`, `LINT=all`).
    All,
    /// What changed since a git reference, and what depends on it.
    Changed,
}

/// What a run must do.
#[allow(clippy::struct_excessive_bools, reason = "independent switches of the command line and of the variables")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Project root.
    pub root: PathBuf,
    /// Configuration file; default `<root>/.pleamar-lint/config.toml`.
    pub configuration: PathBuf,
    /// Files to read.
    pub selection: Selection,
    /// Part of them that is checked.
    pub reach: Reach,
    /// Git reference the changes are counted from (`LINT_BASE`).
    pub base: String,
    /// Files added to the scope by hand (`LINT_ADD`).
    pub added: Vec<String>,
    /// Only write the files of the scope (`--scope`).
    pub list_only: bool,
    /// Whether results are remembered (off with `LINT_CACHE=0`).
    pub cache: bool,
    /// Only run the rules that failed last time (`LINT_FAILURES=1`).
    pub failures_only: bool,
    /// Run the rules of the project without the agreement of the user (`LINT_TRUST=1`, for a CI).
    pub is_trusted: bool,
    /// Write the baseline from the whole project instead of checking it (`--write-baseline`).
    pub write_baseline: bool,
    /// Write the plan of the rules in report mode instead of checking (`--plan`).
    pub plan: bool,
    /// Rename or prove instead of checking.
    pub action: Option<Action>,
    /// Form of the output of a check (`--format`).
    pub format: Format,
    /// One line per finding, without grouping (`--each`).
    pub each: bool,
    /// Correct before checking (`--fix`).
    pub fix: Option<Fix>,
}

/// Configuration file of a project, relative to its root.
pub const DEFAULT_CONFIGURATION: &str = ".pleamar-lint/config.toml";

/// Default git reference of the changes.
const DEFAULT_BASE: &str = "main";

impl Request {
    /// Reads the `LINT*` variables through `variable`.
    pub fn read_environment(&mut self, variable: impl Fn(&str) -> Option<String>) {
        if variable("LINT").as_deref() == Some("all") {
            self.reach = Reach::All;
        }
        if let Some(base) = variable("LINT_BASE").filter(|base| !base.is_empty()) {
            self.base = base;
        }
        if let Some(added) = variable("LINT_ADD") {
            self.added = added.split_whitespace().map(str::to_owned).collect();
        }
        self.cache = variable("LINT_CACHE").as_deref() != Some("0");
        self.failures_only = variable("LINT_FAILURES").as_deref() == Some("1");
        self.is_trusted = variable("LINT_TRUST").as_deref() == Some("1");
    }
}

/// Reads the arguments (program name excluded).
///
/// # Errors
///
/// [`Error::Usage`] for an unknown option, a missing `--config` value, an unknown `--format`, options
/// that exclude each other or a second root.
#[allow(clippy::too_many_lines, reason = "one flat reading of the options, then what excludes what")]
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Request, Error> {
    let mut configuration: Option<PathBuf> = None;
    let mut reach = Reach::Changed;
    let mut list_only = false;
    let mut write_baseline = false;
    let mut plan = false;
    let mut dry_run = false;
    let mut format = Format::Text;
    let mut fix = false;
    let mut each = false;
    let mut positionals: Vec<String> = Vec::new();
    let mut actions: Vec<Action> = Vec::new();
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--all" => reach = Reach::All,
            "--fix" => fix = true,
            "--each" => each = true,
            "--scope" => list_only = true,
            "--write-baseline" => write_baseline = true,
            "--plan" => plan = true,
            "--dry-run" => dry_run = true,
            "--init" => actions.push(Action::Start),
            "--trust" => actions.push(Action::Trust),
            "--structure" => actions.push(Action::Structure),
            "--rename" => {
                let value = arguments.next().ok_or_else(|| Error::Usage("`--rename` needs a map file".to_owned()))?;
                actions.push(Action::Rename { map: PathBuf::from(value), dry_run: false });
            }
            "--same-names" => actions.push(prove(Proof::SameNames, arguments.next())?),
            "--same-logic" => actions.push(prove(Proof::SameLogic, arguments.next())?),
            "--same-code" => actions.push(prove(Proof::SameCode, arguments.next())?),
            "--format" => format = format_named(arguments.next().as_deref())?,
            "--config" => {
                let value = arguments.next().ok_or_else(|| Error::Usage("`--config` needs a file".to_owned()))?;
                configuration = Some(PathBuf::from(value));
            }
            option if option.starts_with('-') => return Err(Error::Usage(format!("unknown option `{option}`"))),
            _ => positionals.push(argument),
        }
    }
    let (root, files) = root_and_files(positionals, fix)?;
    let checking = reach == Reach::All || list_only || fix || write_baseline || plan || dry_run;
    structure_alone(&actions, checking || format == Format::Github)?;
    if fix && (write_baseline || plan || list_only || !actions.is_empty()) {
        return Err(Error::Usage(
            "`--fix` excludes `--write-baseline`, `--plan`, `--scope`, `--init`, `--trust`, `--rename` and the `--same-*` options"
                .to_owned(),
        ));
    }
    let shows_diff = fix && dry_run;
    let not_a_check = list_only || write_baseline || plan || shows_diff;
    if shows_diff && format != Format::Text {
        return Err(Error::Usage("`--fix --dry-run` shows a diff: it excludes `--format`".to_owned()));
    }
    // `--structure` has its JSON too.
    let has_action = actions.iter().any(|action| !matches!(action, Action::Structure) || format != Format::Json);
    if format != Format::Text && (not_a_check || has_action) {
        return Err(Error::Usage(
            "`--format json` and `--format github` only go with a check, not with `--init`, `--trust`, `--rename`, `--same-*`, `--scope`, `--plan` or `--write-baseline`"
                .to_owned(),
        ));
    }
    each_in_text(each, format != Format::Text || not_a_check || !actions.is_empty())?;
    if list_only && write_baseline {
        return Err(Error::Usage("`--scope` and `--write-baseline` exclude each other".to_owned()));
    }
    if plan && (list_only || write_baseline) {
        return Err(Error::Usage("`--plan` excludes `--scope` and `--write-baseline`".to_owned()));
    }
    if actions.len() > 1 || (!actions.is_empty() && (list_only || write_baseline || plan)) {
        return Err(Error::Usage(
            "`--init`, `--trust`, `--rename` and the `--same-*` options exclude each other, `--plan`, `--scope` and `--write-baseline`"
                .to_owned(),
        ));
    }
    let mut action = actions.pop();
    match &mut action {
        Some(Action::Rename { dry_run: chosen, .. }) => *chosen = dry_run,
        _ if dry_run && !fix => {
            return Err(Error::Usage("`--dry-run` goes with `--rename` or `--fix`".to_owned()));
        }
        _ => {}
    }
    // Named files are checked whole, whatever changed.
    if write_baseline || plan || !files.is_empty() {
        reach = Reach::All;
    }
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let configuration = configuration.unwrap_or_else(|| root.join(DEFAULT_CONFIGURATION));
    Ok(Request {
        root,
        configuration,
        selection: Selection::All,
        reach,
        base: DEFAULT_BASE.to_owned(),
        added: Vec::new(),
        list_only,
        cache: true,
        failures_only: false,
        is_trusted: false,
        write_baseline,
        plan,
        action,
        format,
        each,
        fix: fix.then_some(Fix { dry_run, files }),
    })
}

/// Refuses `--each`, a form of the text output of a check, when `other_output` is asked for.
fn each_in_text(each: bool, other_output: bool) -> Result<(), Error> {
    if each && other_output {
        return Err(Error::Usage(
            "`--each` only goes with a check in text: not with `--format json`, `--format github`, `--structure`, `--init`, `--trust`, `--rename`, `--same-*`, `--scope`, `--plan`, `--write-baseline` or `--fix --dry-run`"
                .to_owned(),
        ));
    }
    Ok(())
}

/// Refuses `--structure` with another action, or with `others`: an option of a check.
fn structure_alone(actions: &[Action], others: bool) -> Result<(), Error> {
    if actions.contains(&Action::Structure) && (actions.len() > 1 || others) {
        return Err(Error::Usage(
            "`--structure` goes alone: not with another action, `--all`, `--scope`, `--fix`, `--plan`, `--dry-run`, `--write-baseline` or `--format github`"
                .to_owned(),
        ));
    }
    Ok(())
}

/// The root of the project and, with `--fix`, the files to correct, among the arguments that are not options.
fn root_and_files(positionals: Vec<String>, fix: bool) -> Result<(Option<PathBuf>, Vec<PathBuf>), Error> {
    let mut root = None;
    let mut files = Vec::new();
    for argument in positionals {
        let path = PathBuf::from(&argument);
        if root.is_none() && (!fix || is_folder(&path)) {
            root = Some(path);
        } else if fix && !is_folder(&path) {
            files.push(path);
        } else {
            return Err(Error::Usage(format!("unexpected argument `{argument}`")));
        }
    }
    Ok((root, files))
}

/// The format of the value of `--format`.
fn format_named(value: Option<&str>) -> Result<Format, Error> {
    match value {
        Some("text") => Ok(Format::Text),
        Some("json") => Ok(Format::Json),
        Some("github") => Ok(Format::Github),
        other => {
            let given = other.map_or_else(String::new, |value| format!(", not `{value}`"));
            Err(Error::Usage(format!("`--format` takes text, json or github{given}")))
        }
    }
}

/// The proof of `versions`, written `BASE` or `BASE..AFTER`.
fn prove(proof: Proof, versions: Option<String>) -> Result<Action, Error> {
    let usage = || Error::Usage(format!("`--{}` needs `BASE` or `BASE..AFTER`", proof.name()));
    let versions = versions.ok_or_else(usage)?;
    let (base, after) = match versions.split_once("..") {
        Some((base, after)) => (base, Some(after)),
        None => (versions.as_str(), None),
    };
    if [Some(base), after].into_iter().flatten().any(|one| one.is_empty() || one.starts_with(['-', '.'])) {
        return Err(usage());
    }
    Ok(Action::Prove { proof, base: base.to_owned(), after: after.map(str::to_owned) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Result<Request, Error> {
        parse(arguments.iter().map(|&argument| argument.to_owned()))
    }

    #[test]
    fn defaults_to_the_current_folder_and_its_configuration() {
        let request = parsed(&[]).unwrap();
        assert_eq!(request.root, PathBuf::from("."));
        assert_eq!(request.configuration, PathBuf::from("./.pleamar-lint/config.toml"));
        assert_eq!(request.selection, Selection::All);
    }

    #[test]
    fn config_all_and_root_are_read() {
        let request = parsed(&["--config", "c.toml", "--all", "/project"]).unwrap();
        assert_eq!(request.root, PathBuf::from("/project"));
        assert_eq!(request.configuration, PathBuf::from("c.toml"));
    }

    #[test]
    fn variables_and_scope_option_are_read() {
        let mut request = parsed(&["--scope"]).unwrap();
        request.read_environment(|name| match name {
            "LINT" => Some("all".to_owned()),
            "LINT_BASE" => Some("topic".to_owned()),
            "LINT_ADD" => Some("a.plm  b.luau".to_owned()),
            "LINT_CACHE" => Some("0".to_owned()),
            "LINT_FAILURES" => Some("1".to_owned()),
            _ => None,
        });
        assert!(request.list_only && request.failures_only && !request.cache);
        assert_eq!((request.reach, request.base.as_str()), (Reach::All, "topic"));
        assert_eq!(request.added, ["a.plm", "b.luau"]);
    }

    #[test]
    fn writing_the_baseline_checks_everything_and_excludes_scope() {
        let request = parsed(&["--write-baseline"]).unwrap();
        assert!(request.write_baseline);
        assert_eq!(request.reach, Reach::All);
        assert!(matches!(parsed(&["--write-baseline", "--scope"]), Err(Error::Usage(_))));
    }

    #[test]
    fn plan_checks_everything_and_excludes_scope_and_baseline() {
        let request = parsed(&["--plan"]).unwrap();
        assert!(request.plan);
        assert_eq!(request.reach, Reach::All);
        assert!(matches!(parsed(&["--plan", "--scope"]), Err(Error::Usage(_))));
        assert!(matches!(parsed(&["--write-baseline", "--plan"]), Err(Error::Usage(_))));
    }

    #[test]
    fn starting_excludes_the_other_actions() {
        assert_eq!(parsed(&["--init", "/project"]).unwrap().action, Some(Action::Start));
        assert!(matches!(parsed(&["--init", "--plan"]), Err(Error::Usage(_))));
        assert_eq!(parsed(&["--trust", "/project"]).unwrap().action, Some(Action::Trust));
        assert!(matches!(parsed(&["--trust", "--fix"]), Err(Error::Usage(_))));
        assert!(matches!(parsed(&["--init", "--rename", "map"]), Err(Error::Usage(_))));
    }

    #[test]
    fn wrong_usage_is_an_error() {
        assert!(matches!(parsed(&["--fast"]), Err(Error::Usage(_))));
        assert!(matches!(parsed(&["--config"]), Err(Error::Usage(_))));
        assert!(matches!(parsed(&["a", "b"]), Err(Error::Usage(_))));
    }
}
