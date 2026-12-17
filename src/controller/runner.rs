//! One run: configuration, files, rules; each file is read once and every rule that reads it runs on it.

use crate::controller::arguments::{Request, Selection};
use crate::controller::scope::decide;
use crate::core::fingerprint::fingerprint;
use crate::model::configuration::Configuration;
use crate::model::error::Error;
use crate::model::exception;
use crate::model::finding::Report;
use crate::model::rule::Source;
use crate::model::rules::{ActiveRule, Context, Kind, active_rules, check_file, check_together};
use crate::model::scope::{Scope, Summary, files_of_rule};
use crate::service::cache::{Cache, LastRun};
use crate::service::files::{is_folder, project_files, read_text, running_program};
use crate::service::git::Repository;
use std::collections::{BTreeMap, BTreeSet};

/// What a run gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The files were checked.
    Checked {
        /// Findings and counts.
        report: Report,
        /// What was checked.
        summary: Summary,
    },
    /// `--scope`: the files of the scope, nothing checked.
    Listed {
        /// One path each, sorted.
        files: Vec<String>,
        /// Why they are all there, when not asked for.
        reason: Option<String>,
    },
}

/// Runs `request`.
///
/// # Errors
///
/// [`Error::Read`] when the root, the configuration or a file cannot be read;
/// [`Error::Configuration`] when the configuration is refused; [`Error::Usage`] when `LINT_ADD`
/// names a file that is not in the project.
pub fn run(request: &Request) -> Result<Outcome, Error> {
    run_with(request, &[])
}

/// Runs `request` with the kinds of rules of the `project` besides those of the program.
///
/// # Errors
///
/// Those of [`run`].
pub fn run_with(request: &Request, project: &[Kind]) -> Result<Outcome, Error> {
    if !is_folder(&request.root) {
        return Err(Error::Read { path: request.root.display().to_string(), message: "not a folder".to_owned() });
    }
    let configuration_path = request.configuration.display().to_string();
    let text = read_text(&request.configuration).map_err(|error| Error::Configuration {
        path: configuration_path.clone(),
        line: None,
        message: no_path(&error),
    })?;
    let configuration = Configuration::parse_with_project(&text, project).map_err(|error| Error::Configuration {
        path: configuration_path,
        line: error.line,
        message: error.message,
    })?;
    let project = match &request.selection {
        Selection::All => project_files(&request.root)?,
        Selection::Files(files) => files.clone(),
    };
    if let Some(path) = request.added.iter().find(|path| project.binary_search(path).is_err()) {
        return Err(Error::Usage(format!("`LINT_ADD`: no file `{path}` in the project")));
    }
    let repository = Repository::open(&request.root);
    let cache = repository.as_ref().ok().map(|repository| Cache::new(&repository.data_folder));
    let last = cache.as_ref().and_then(Cache::last_run);
    // Without the content of the program, a changed rule could not be told: no cache then.
    let program = cache.as_ref().and_then(|_| running_program()).map(|content| fingerprint(&content));
    let mut current = LastRun {
        binary: program.clone().unwrap_or_default(),
        configuration: fingerprint(text.as_bytes()),
        failures: Vec::new(),
    };
    let mut decision = decide(request, repository.as_ref(), &current, last.as_ref(), configuration.links(), &project)?;
    if request.list_only {
        return Ok(listed(decision.scope, decision.summary, project));
    }

    let mut rules = active_rules(&configuration);
    // After a green run nothing is recorded as failed: every rule then runs.
    let retried = last.as_ref().filter(|last| request.failures_only && !last.failures.is_empty());
    if let Some(last) = retried {
        let failed: BTreeSet<&str> = last.failures.iter().map(|(rule, _)| rule.as_str()).collect();
        // A malformed exception is found by reading with any rule: keep them all then.
        if !failed.contains(exception::RULE) {
            rules.retain(|rule| failed.contains(rule.name()));
        }
        // The files that failed are checked again, even outside the scope.
        if let (Some(scope), Summary::Targeted { added, .. }) = (&mut decision.scope, &mut decision.summary) {
            for (_, path) in last.failures.iter().filter(|(_, path)| project.binary_search(path).is_ok()) {
                *added += usize::from(scope.files.insert(path.clone()));
                scope.touched.insert(path.clone());
            }
        }
    }

    let usable = cache.as_ref().filter(|_| request.cache && program.is_some());
    let report = check(
        request,
        &project,
        &rules,
        &configuration.names(),
        decision.scope.as_ref(),
        usable.map(|cache| (cache, &current)),
        retried.is_none(),
    )?;
    if let Some(cache) = &cache {
        current.failures =
            report.findings.iter().map(|finding| (finding.rule.to_owned(), finding.path.clone())).collect();
        current.failures.dedup();
        cache.record(&current);
    }
    Ok(Outcome::Checked { report, summary: decision.summary })
}

fn listed(scope: Option<Scope>, summary: Summary, project: Vec<String>) -> Outcome {
    let files = scope.map_or(project, |scope| scope.files.into_iter().collect());
    let reason = match summary {
        Summary::All(reason) => Some(reason),
        _ => None,
    };
    Outcome::Listed { files, reason }
}

/// Checks each file with the rules that read it in this scope. A file whose rules comparing one
/// file were clean on the same contents is not checked again by them.
fn check(
    request: &Request,
    project: &[String],
    rules: &[ActiveRule],
    known_rules: &[&str],
    scope: Option<&Scope>,
    cache: Option<(&Cache, &LastRun)>,
    every_rule: bool,
) -> Result<Report, Error> {
    let mut files: BTreeMap<&str, Vec<ActiveRule>> = BTreeMap::new();
    for rule in rules {
        for path in files_of_rule(rule, project, scope) {
            files.entry(path).or_default().push(rule.clone());
        }
    }
    // Reference files, read once: their texts for the rules, their fingerprints for the cache.
    // Looked for in the whole project, even when only some files are checked.
    let whole_project = match request.selection {
        Selection::Files(_) if rules.iter().any(ActiveRule::has_references) => Some(project_files(&request.root)?),
        _ => None,
    };
    let candidates = whole_project.as_deref().unwrap_or(project);
    if let Some((rule, pattern)) =
        rules.iter().find_map(|rule| rule.unmatched_reference(candidates).map(|pattern| (rule, pattern)))
    {
        return Err(Error::Configuration {
            path: request.configuration.display().to_string(),
            line: None,
            message: format!("rule `{}`: reference pattern `{pattern}` matches no file", rule.name()),
        });
    }
    let mut reference_texts: BTreeMap<&str, String> = BTreeMap::new();
    for path in candidates.iter().filter(|path| rules.iter().any(|rule| rule.refers_to(path))) {
        reference_texts.insert(path, read_text(&request.root.join(path))?);
    }
    let references: BTreeMap<&str, String> =
        reference_texts.iter().map(|(&path, text)| (path, fingerprint(text.as_bytes()))).collect();
    let sources: Vec<Source<'_>> = reference_texts.iter().map(|(&path, text)| Source { path, text }).collect();
    let context = Context { known_rules, references: &sources };
    // Texts of the files read by a rule comparing several files, checked together at the end.
    let mut together: BTreeMap<&str, String> = BTreeMap::new();
    let mut report = Report { rule_count: rules.len(), ..Report::default() };
    for (relative_path, mut file_rules) in files {
        let text = read_text(&request.root.join(relative_path))?;
        report.file_count += 1;
        let key = cache.map(|(cache, current)| {
            let mut parts = vec![current.binary.clone(), current.configuration.clone(), relative_path.to_owned()];
            parts.push(fingerprint(text.as_bytes()));
            // Clean only for the rules that judged it: in another scope, others may read it.
            parts.extend(
                file_rules.iter().filter(|rule| !rule.rule().several_files()).map(|rule| rule.name().to_owned()),
            );
            for (path, content) in &references {
                if file_rules.iter().any(|rule| rule.refers_to(path)) {
                    parts.extend([(*path).to_owned(), content.clone()]);
                }
            }
            (cache, fingerprint(parts.join("\n").as_bytes()))
        });
        let known_clean = key.as_ref().is_some_and(|(cache, key)| cache.is_clean(key));
        if known_clean {
            file_rules.retain(|rule| rule.rule().several_files());
            if file_rules.is_empty() {
                continue;
            }
        }
        let findings = check_file(relative_path, &text, &file_rules, context);
        // A run of the failed rules only says nothing of the others.
        if let Some((cache, key)) = key.filter(|_| every_rule && !known_clean) {
            // `check_file` leaves the rules comparing several files out: their findings come later.
            if findings.is_empty() {
                cache.remember_clean(&key);
            }
        }
        report.findings.extend(findings);
        if file_rules.iter().any(|rule| rule.rule().several_files()) {
            together.insert(relative_path, text);
        }
    }
    for rule in rules.iter().filter(|rule| rule.rule().several_files()) {
        let files: Vec<Source<'_>> =
            together.iter().filter(|(path, _)| rule.reads(path)).map(|(&path, text)| Source { path, text }).collect();
        report.findings.extend(check_together(rule, &files, known_rules));
    }
    report.findings.sort();
    Ok(report)
}

/// The message of a read error, without its path (already given by the caller).
fn no_path(error: &Error) -> String {
    match error {
        Error::Read { message, .. } => message.clone(),
        other => other.to_string(),
    }
}
