//! One run: configuration, files, rules; each file is read once and every rule that reads it runs on it.

use crate::controller::arguments::{Request, Selection};
use crate::controller::reading::read_into;
use crate::controller::scope::decide;
use crate::controller::structure::shown;
use crate::core::fingerprint::fingerprint;
use crate::core::parallel::{map_all, map_longest_first};
use crate::model::ReadFile;
use crate::model::baseline::{self, Baseline};
use crate::model::configuration::Configuration;
use crate::model::error::Error;
use crate::model::exception;
use crate::model::finding::{Finding, Report};
use crate::model::level::Levels;
use crate::model::maps::Maps;
use crate::model::orders::{misplaced, placed, written_orders};
use crate::model::plan::{Occurrences, PlanEntry, entries_of};
use crate::model::rules::{
    ActiveRule, Context, Kind, active_rules, check_found, check_read_file, check_read_together, layer_call,
};
use crate::model::scope::{Scope, Summary, files_of_rule};
use crate::model::source::Source;
use crate::model::syntax;
use crate::model::tool::ToolRule;
use crate::service::cache::{Cache, KeptResult, LastRun};
use crate::service::cores::spare_a_core;
use crate::service::files::{
    is_folder, listed_files, read_text, read_text_if_present, running_program, write_text_atomically,
};
use crate::service::git::Repository;
use crate::service::project_rules;
use crate::service::tools::{self, Definitions, Environment};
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
        /// Level of each rule, for the output.
        levels: Levels,
    },
    /// `--write-baseline`: the baseline was written.
    Written {
        /// Entries that the file did not have.
        added: usize,
        /// Entries that the file no longer has.
        removed: usize,
        /// Entries now in the file.
        total: usize,
    },
    /// Some rule's program failed: the findings of the other rules, then why those did not run.
    /// Nothing was kept for the failed rules, and no baseline was written.
    Incomplete {
        /// Findings and counts, of the rules that ran.
        report: Report,
        /// What was checked.
        summary: Summary,
        /// Level of each rule, for the output.
        levels: Levels,
        /// One per rule that could not run.
        errors: Vec<Error>,
    },
    /// `--plan`: what the rules in report mode found, nothing else checked.
    Planned {
        /// One per fault, by file, then line.
        entries: Vec<PlanEntry>,
        /// The doubts, in the same order: nothing to rename there.
        doubts: Vec<Finding>,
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
/// [`Error::Configuration`] when the configuration or the baseline is refused; [`Error::Usage`] when `LINT_ADD`
/// names a file that is not in the project.
pub fn run(request: &Request) -> Result<Outcome, Error> {
    run_with(request, &[])
}

/// Keeps the rules that failed last time, and adds their failed files to the scope. A rule that failed on its
/// settings, in the file `configuration`, reads all of its files again.
fn retry_failures(
    last: &LastRun,
    rules: &mut Vec<ActiveRule>,
    scope: &mut Option<Scope>,
    summary: &mut Summary,
    project: &[String],
    configuration: &str,
) {
    let failed: BTreeSet<&str> = last.failures.iter().map(|(rule, _)| rule.as_str()).collect();
    // A malformed or unused exception, or a badly written file, is found by reading with any rule, a stale baseline
    // entry by any rule too: keep them all then.
    if [exception::RULE, baseline::RULE, syntax::RULE].iter().all(|own| !failed.contains(own)) {
        rules.retain(|rule| failed.contains(rule.name()));
    }
    // The files that failed are checked again, even outside the scope.
    if let (Some(scope), Summary::Targeted { added, .. }) = (scope, summary) {
        let files =
            last.failures.iter().filter(|(rule, path)| rule != baseline::RULE && project.binary_search(path).is_ok());
        for (_, path) in files {
            *added += usize::from(scope.files.insert(path.clone()));
            scope.touched.insert(path.clone());
        }
        let on_settings: BTreeSet<&str> =
            last.failures.iter().filter(|(_, path)| path == configuration).map(|(rule, _)| rule.as_str()).collect();
        for rule in rules.iter().filter(|rule| on_settings.contains(rule.name())) {
            // One file touched is enough for a rule that compares several.
            scope.touched.extend(project.iter().find(|path| rule.reads(path)).cloned());
        }
    }
}

/// The text of the configuration of `request`, and what it says.
pub(super) fn configuration_of(request: &Request, project: &[Kind]) -> Result<(String, Configuration), Error> {
    let path = request.configuration.display().to_string();
    let text = read_text(&request.configuration).map_err(|error| Error::Configuration {
        path: path.clone(),
        line: None,
        message: no_path(&error),
    })?;
    let configuration = Configuration::parse_with_project(&text, project).map_err(|error| Error::Configuration {
        path,
        line: error.line,
        message: error.message,
    })?;
    Ok((text, configuration))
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
    spare_a_core();
    let (text, configuration) = configuration_of(request, project)?;
    let baseline_path = request.root.join(baseline::FILE);
    let noted = if request.write_baseline { Baseline::default() } else { read_baseline(&baseline_path)? };
    let project = match &request.selection {
        Selection::All => listed_files(&request.root, configuration.ignored())?,
        Selection::Files(files) => {
            files.iter().filter(|path| !configuration.ignored().contains(path)).cloned().collect()
        }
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
    // Every file this run reads, so that none is read twice.
    let mut texts = BTreeMap::new();
    let mut decision =
        decide(request, repository.as_ref(), &current, last.as_ref(), &configuration, &project, &mut texts)?;
    if request.list_only {
        return Ok(listed(decision.scope, decision.summary, project));
    }

    let mut rules = active_rules(&configuration);
    if request.plan {
        rules.retain(ActiveRule::in_report);
    }
    // After a green run nothing is recorded as failed: every rule then runs.
    let failures_only = request.failures_only && !request.write_baseline && !request.plan;
    let retried = last.as_ref().filter(|last| failures_only && !last.failures.is_empty());
    if let Some(last) = retried {
        let settings = shown(&request.root, &request.configuration);
        retry_failures(last, &mut rules, &mut decision.scope, &mut decision.summary, &project, &settings);
    }

    let usable = cache.as_ref().filter(|_| request.cache && program.is_some() && !request.plan);
    // Definitions need a folder even without git; outputs are kept only where results are.
    let storage = match &cache {
        Some(cache) => cache.clone(),
        None => Cache::new(&project_rules::user_cache_folder()?),
    };
    let remembered = Remembered {
        results: usable.map(|cache| (cache, &current)),
        storage: &storage,
        outputs: request.cache && cache.is_some() && !request.plan,
        every_rule: retried.is_none() && !request.write_baseline,
    };
    let Checking { mut report, mut judged, errors } =
        check(request, &project, &rules, &configuration, decision.scope.as_ref(), &remembered, &mut texts)?;
    // Asked once, by a run that judges the whole project: a part of it has a part of the exceptions.
    let is_whole = request.selection == Selection::All && decision.scope.is_none();
    place_questions(&mut report, is_whole, request, &text);
    let unplaced = report.findings.extract_if(.., |finding| finding.is_unplaced()).collect();
    let unplaced = placed_in(unplaced, request, &text);
    if request.plan && errors.is_empty() {
        return planned(request, &project, &rules, report.reported, &mut texts);
    }
    let mut written = None;
    // The files of a rule that could not run were not judged: no baseline entry of theirs is stale.
    let unjudged = unjudged_pairs(&errors, &judged);
    judged.retain(|pair| !unjudged.contains(pair));
    if request.write_baseline {
        if let Some(first) = errors.first() {
            return Err(first.clone());
        }
        let entries = baseline::entries_of(&report.findings);
        let old = read_baseline(&baseline_path).map_or_else(|_| Vec::new(), |old| old.entries());
        let (added, removed) = baseline::changes(&old, &entries);
        write_text_atomically(&baseline_path, &baseline::render(&entries))?;
        written = Some(Outcome::Written { added, removed, total: entries.len() });
        report.findings.clear();
    } else {
        let applied = noted.apply(std::mem::take(&mut report.findings), &judged);
        report.findings = applied.findings;
        report.baselined = applied.muted;
        // After the baseline, which never takes them: they are told as long as they are true.
        for (is_reported, finding) in misplaced_stages(request, &text, &rules, &configuration)? {
            if is_reported { &mut report.reported } else { &mut report.findings }.push(finding);
        }
        report.findings.extend(unplaced);
        report.reported.sort();
        report.findings.sort();
    }
    let levels = configuration.levels().clone();
    if let Some(cache) = cache.as_ref().filter(|_| !request.plan) {
        current.failures = failures_of(&report, unjudged);
        cache.record(&current);
    }
    if !errors.is_empty() {
        return Ok(Outcome::Incomplete { report, summary: decision.summary, levels, errors });
    }
    Ok(written.unwrap_or(Outcome::Checked { report, summary: decision.summary, levels }))
}

/// `findings` about the settings, each at its line of the configuration `text`.
fn placed_in(findings: Vec<Finding>, request: &Request, text: &str) -> Vec<Finding> {
    if findings.is_empty() {
        return findings;
    }
    let written = written_orders(text, layer_call::NAME);
    let path = shown(&request.root, &request.configuration);
    findings.into_iter().map(|finding| placed(finding, &written, &path, text)).collect()
}

/// Gives what `report` asks or only reports of the settings its line of the configuration `text`. The
/// questions are dropped when the run `is_whole` not.
fn place_questions(report: &mut Report, is_whole: bool, request: &Request, text: &str) {
    for findings in [&mut report.doubts, &mut report.reported] {
        let (settings, mut others): (Vec<Finding>, Vec<Finding>) =
            std::mem::take(findings).into_iter().partition(Finding::is_unplaced);
        let told = settings.into_iter().filter(|finding| is_whole || !finding.doubt).collect();
        others.extend(placed_in(told, request, text));
        others.sort();
        *findings = others;
    }
}

/// The folders and stages that a written order of `layer-call` names and that are not as it says,
/// each a finding at its line of the configuration, with whether its rule is in report mode. Judged
/// on the list of all the files, whatever the scope; no comment silences them.
fn misplaced_stages(
    request: &Request,
    text: &str,
    rules: &[ActiveRule],
    configuration: &Configuration,
) -> Result<Vec<(bool, Finding)>, Error> {
    let mut written = written_orders(text, layer_call::NAME);
    written.retain(|one| !one.orders.is_empty() && rules.iter().any(|rule| rule.name() == one.name));
    if written.is_empty() {
        return Ok(Vec::new());
    }
    let files = listed_files(&request.root, configuration.ignored())?;
    let path = shown(&request.root, &request.configuration);
    let mut found = Vec::new();
    for one in &written {
        let Some(rule) = rules.iter().find(|rule| rule.name() == one.name) else { continue };
        for (line, message) in one.orders.iter().flat_map(|order| misplaced(order, &files)) {
            let source = text.lines().nth(line.saturating_sub(1)).unwrap_or_default().trim().to_owned();
            let finding = Finding {
                path: path.clone(),
                line,
                rule: rule.name(),
                message,
                source,
                doubt: false,
                options: Vec::new(),
            };
            found.push((rule.in_report(), finding));
        }
    }
    Ok(found)
}

/// The plan of the findings of the rules in report mode, with the number of files they read that
/// hold each name: those outside the scope are read here.
fn planned(
    request: &Request,
    project: &[String],
    rules: &[ActiveRule],
    reported: Vec<Finding>,
    texts: &mut BTreeMap<String, String>,
) -> Result<Outcome, Error> {
    let mut occurrences = Occurrences::default();
    let read: Vec<&str> =
        project.iter().map(String::as_str).filter(|path| rules.iter().any(|rule| rule.reads(path))).collect();
    read_into(&request.root, read.iter().copied(), texts)?;
    for text in read.iter().filter_map(|path| texts.get(*path)) {
        occurrences.add(text);
    }
    let (doubts, faults): (Vec<Finding>, Vec<Finding>) = reported.into_iter().partition(|finding| finding.doubt);
    Ok(Outcome::Planned { entries: entries_of(&faults, &occurrences), doubts })
}

/// `(rule, file)` of each finding, then of each file of a rule that could not run: `LINT_FAILURES=1` runs
/// those rules again on those files.
fn failures_of(report: &Report, unjudged: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut failures: Vec<(String, String)> =
        report.findings.iter().map(|finding| (finding.rule.to_owned(), finding.path.clone())).collect();
    failures.dedup();
    failures.extend(unjudged);
    failures
}

/// The `(rule, file)` pairs of `judged` that belong to a rule whose program failed (`errors`).
fn unjudged_pairs(errors: &[Error], judged: &BTreeSet<(String, String)>) -> Vec<(String, String)> {
    let failed: BTreeSet<&str> = errors
        .iter()
        .filter_map(|error| match error {
            Error::Tool { rule, .. } => Some(rule.as_str()),
            _ => None,
        })
        .collect();
    judged.iter().filter(|(rule, _)| failed.contains(rule.as_str())).cloned().collect()
}

/// The baseline of the project; empty when it has no file.
pub(super) fn read_baseline(path: &std::path::Path) -> Result<Baseline, Error> {
    let shown = path.display().to_string();
    match read_text_if_present(path)? {
        None => Ok(Baseline::default()),
        Some(text) => Baseline::parse(&text).map_err(|error| Error::Configuration {
            path: shown,
            line: error.line,
            message: error.message,
        }),
    }
}

fn listed(scope: Option<Scope>, summary: Summary, project: Vec<String>) -> Outcome {
    let files = scope.map_or(project, |scope| scope.files.into_iter().collect());
    let reason = match summary {
        Summary::All(reason) => Some(reason),
        _ => None,
    };
    Outcome::Listed { files, reason }
}

/// What earlier runs left that this one may use.
struct Remembered<'run> {
    /// The results of the rules, with the state of this run.
    results: Option<(&'run Cache, &'run LastRun)>,
    /// Where the outputs of tools and the definitions are kept.
    storage: &'run Cache,
    /// Whether the outputs kept may be used.
    outputs: bool,
    /// Whether every rule runs, so that what they find may be remembered.
    every_rule: bool,
}

/// `(rule, file)` of each file a rule read whole in this run, kept or not; every file read is judged by `syntax` too.
fn judged_pairs(files: &BTreeMap<&str, Vec<ActiveRule>>) -> BTreeSet<(String, String)> {
    let pairs = files.iter().flat_map(|(path, rules)| {
        let names = rules.iter().map(ActiveRule::name).chain([syntax::RULE]);
        names.map(|name| (name.to_owned(), (*path).to_owned()))
    });
    pairs.collect()
}

/// Checks each file with the rules that read it in this scope. What the rules comparing one file found on
/// the same contents comes from the cache.
fn check(
    request: &Request,
    project: &[String],
    rules: &[ActiveRule],
    configuration: &Configuration,
    scope: Option<&Scope>,
    remembered: &Remembered<'_>,
    texts: &mut BTreeMap<String, String>,
) -> Result<Checking, Error> {
    let Remembered { results: cache, every_rule, .. } = *remembered;
    let known_rules: &[&str] = &configuration.names();
    let mut files: BTreeMap<&str, Vec<ActiveRule>> = BTreeMap::new();
    for rule in rules {
        for path in files_of_rule(rule, project, scope) {
            files.entry(path).or_default().push(rule.clone());
        }
    }
    // Reference files, read once: their texts for the rules, their fingerprints for the cache.
    // Looked for in the whole project, even when only some files are checked.
    let whole_project = match request.selection {
        Selection::Files(_) if rules.iter().any(|rule| rule.has_references() || rule.rule().tool().is_some()) => {
            Some(listed_files(&request.root, configuration.ignored())?)
        }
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
    let reference_paths: Vec<&str> =
        candidates.iter().map(String::as_str).filter(|path| rules.iter().any(|rule| rule.refers_to(path))).collect();
    // The references first: an unreadable one is told before an unreadable judged file.
    read_into(&request.root, reference_paths.iter().copied(), texts)?;
    read_into(&request.root, files.keys().copied(), texts)?;
    let texts: &BTreeMap<String, String> = texts;
    let text_of = |path: &str| texts.get(path).map_or("", String::as_str);
    let sources: Vec<Source<'_>> = reference_paths.iter().map(|&path| Source { path, text: text_of(path) }).collect();
    let references: BTreeMap<&str, String> =
        sources.iter().map(|source| (source.path, fingerprint(source.text.as_bytes()))).collect();
    let context = Context { known_rules, references: &sources };
    // Texts of the files read by a rule comparing several files, checked together at the end.
    let mut together: BTreeMap<&str, &str> = BTreeMap::new();
    let mut report = Report { rule_count: rules.len(), ..Report::default() };
    let judged = judged_pairs(&files);
    let files: Vec<(&str, Vec<ActiveRule>)> = files.into_iter().collect();
    let length = |(path, _): &(&str, Vec<ActiveRule>)| text_of(path).len();
    let checked = map_longest_first(&files, length, |(relative_path, file_rules)| {
        let relative_path = *relative_path;
        let text = text_of(relative_path);
        let key = cache.map(|(cache, current)| {
            let mut parts = vec![current.binary.clone(), current.configuration.clone(), relative_path.to_owned()];
            parts.push(fingerprint(text.as_bytes()));
            // The result of the rules that judged it: in another scope, others may read it.
            for rule in file_rules.iter().filter(|rule| !rule.rule().several_files()) {
                parts.push(rule.name().to_owned());
                parts.extend(written_inputs(rule));
            }
            for (path, content) in &references {
                if file_rules.iter().any(|rule| rule.refers_to(path)) {
                    parts.extend([(*path).to_owned(), content.clone()]);
                }
            }
            (cache, fingerprint(parts.join("\n").as_bytes()))
        });
        let known = key.as_ref().and_then(|(cache, key)| {
            let names: Vec<&'static str> = file_rules.iter().map(ActiveRule::name).collect();
            cache.result(key, &names).map(|kept| kept.findings)
        });
        // `check_file` leaves the rules comparing several files out: their findings come later.
        let found = known.unwrap_or_else(|| {
            let findings = check_read_file(&ReadFile::new(relative_path, text), file_rules, context);
            let result = KeptResult { findings, ..KeptResult::default() };
            // A run of the failed rules only says nothing of the others.
            if let Some((cache, key)) = key.filter(|_| every_rule) {
                cache.remember(&key, &result);
            }
            result.findings
        });
        let kept = file_rules.iter().any(|rule| rule.rule().several_files()).then_some((relative_path, text));
        (found, kept)
    });
    for (found, kept) in checked {
        report.file_count += 1;
        report.findings.extend(found);
        together.extend(kept);
    }
    let comparison = Comparison {
        project,
        scope,
        environment: Environment {
            root: &request.root,
            project: whole_project.as_deref().unwrap_or(project),
            storage: remembered.storage,
            use_outputs: remembered.outputs,
        },
        texts: &together,
        maps: Maps::beside(|path| request.root.join(path).is_file()),
        references: &references,
        known_rules,
        results: cache,
        every_rule,
    };
    let (findings, errors) = comparison.findings(rules);
    report.findings.extend(findings);
    sort_out(&mut report, rules);
    Ok(Checking { report, judged, errors })
}

/// Sorts the findings of `report`, and puts apart those of the rules in report mode, then the doubts.
fn sort_out(report: &mut Report, rules: &[ActiveRule]) {
    report.findings.sort();
    let (reported, kept): (Vec<Finding>, Vec<Finding>) = std::mem::take(&mut report.findings)
        .into_iter()
        .partition(|finding| rules.iter().any(|rule| rule.in_report() && rule.name() == finding.rule));
    // A doubt of a rule in report mode stays counted with its faults.
    let (doubts, faults): (Vec<Finding>, Vec<Finding>) = kept.into_iter().partition(|finding| finding.doubt);
    report.findings = faults;
    report.doubts = doubts;
    report.reported = reported;
}

/// What `check` gives.
struct Checking {
    report: Report,
    /// `(rule, file)` of each file a rule read whole, kept or not.
    judged: BTreeSet<(String, String)>,
    /// The rules whose program failed.
    errors: Vec<Error>,
}

/// The part of a run that compares several files.
struct Comparison<'run> {
    /// The files that this run may check, and the part of them that it checks.
    project: &'run [String],
    scope: Option<&'run Scope>,
    environment: Environment<'run>,
    /// Text of each file read by a rule comparing several files.
    texts: &'run BTreeMap<&'run str, &'run str>,
    /// The maps the rules of the program build from them.
    maps: Maps<'run>,
    /// Fingerprint of each reference file.
    references: &'run BTreeMap<&'run str, String>,
    known_rules: &'run [&'run str],
    results: Option<(&'run Cache, &'run LastRun)>,
    every_rule: bool,
}

/// What a run of the rules comparing several files does side by side, each rule with its place in the answer.
enum Task<'run> {
    /// Making the definitions of this scene, then the rules that need them.
    Scene(&'run str, Vec<(usize, &'run ActiveRule)>),
    Rule(usize, &'run ActiveRule),
}

impl<'run> Comparison<'run> {
    /// The findings of those of `rules` that compare several files. A rule that needs the definitions of a scene
    /// starts as soon as they are made: another one may run a program for seconds. A rule whose program fails gives
    /// an error, and the others go on.
    fn findings(&self, rules: &[ActiveRule]) -> (Vec<Finding>, Vec<Error>) {
        let mut by_scene: BTreeMap<&str, Vec<(usize, &ActiveRule)>> = BTreeMap::new();
        let mut alone = Vec::new();
        for (place, rule) in rules.iter().enumerate().filter(|(_, rule)| rule.rule().several_files()) {
            match rule.rule().tool().and_then(ToolRule::scene) {
                // Told after the rules that need no scene.
                Some(scene) => by_scene.entry(scene).or_default().push((rules.len() + place, rule)),
                None => alone.push(Task::Rule(place, rule)),
            }
        }
        // The definitions first, being the longest.
        let scenes = by_scene.into_iter().map(|(scene, rules)| Task::Scene(scene, rules));
        let tasks: Vec<Task<'_>> = scenes.chain(alone).collect();
        let done = map_all(&tasks, |task| match task {
            Task::Rule(place, rule) => vec![(*place, self.findings_of(rule, None))],
            Task::Scene(scene, rules) => {
                let is_needed = rules.iter().any(|(_, rule)| !self.files_of(rule).is_empty());
                let definitions = is_needed.then(|| tools::prepare(scene, &self.environment));
                map_all(rules, |(place, rule)| (*place, self.findings_of(rule, definitions.as_ref())))
            }
        });
        let mut done: Vec<_> = done.into_iter().flatten().collect();
        done.sort_unstable_by_key(|&(place, _)| place);
        let mut findings = Vec::new();
        let mut errors = Vec::new();
        for (_, found) in done {
            match found {
                Ok(more) => findings.extend(more),
                Err(error) => errors.push(error),
            }
        }
        (findings, errors)
    }

    /// The findings of `rule`: those of the cache when it judged the same contents, and when what it asked of
    /// the disk still has the same answers.
    fn findings_of(&self, rule: &ActiveRule, definitions: Option<&Definitions>) -> Result<Vec<Finding>, Error> {
        let files = self.files_of(rule);
        let key = self.results.and_then(|(cache, current)| {
            several_key(rule, &files, current, self.references).map(|key| (cache, fingerprint(key.as_bytes())))
        });
        let holds = |kept: &KeptResult| kept.asked.iter().all(|(path, &is_there)| self.maps.is_file(path) == is_there);
        let kept = key.as_ref().and_then(|(cache, key)| cache.result(key, &[rule.name()]));
        if let Some(kept) = kept.filter(holds) {
            return Ok(kept.findings);
        }
        let maps = self.maps.for_one_rule();
        let findings = if let Some(tool) = rule.rule().tool() {
            let found = tools::run(rule.name(), tool, &self.environment, &files, definitions)?;
            check_found(rule, &files, &found, self.known_rules)
        } else {
            check_read_together(rule, &files, self.known_rules, &maps)
        };
        let result = KeptResult { findings, asked: maps.asked() };
        if let Some((cache, key)) = key.filter(|_| self.every_rule) {
            cache.remember(&key, &result);
        }
        Ok(result.findings)
    }

    /// The files that `rule` reads in this scope: all of its files, or those the scope gives it. A file
    /// of `texts` read for another rule only is left out: `rule` would judge a part of its files as the whole.
    fn files_of(&self, rule: &ActiveRule) -> Vec<Source<'run>> {
        files_of_rule(rule, self.project, self.scope)
            .into_iter()
            .filter_map(|path| self.texts.get(path).map(|&text| Source { path, text }))
            .collect()
    }
}

/// What the rule declares reading besides its files (`Rule::cache_inputs`), each text written with its
/// length so that two lists of inputs cannot make the same key.
fn written_inputs(rule: &ActiveRule) -> Vec<String> {
    let inputs = rule.rule().cache_inputs().unwrap_or_default();
    let mut written = vec![format!("inputs {}", inputs.len())];
    written.extend(inputs.iter().map(|input| format!("{}:{input}", input.len())));
    written
}

/// What the result of a rule comparing several files depends on: the program, the
/// configuration (so the options), the rule, what it declares reading besides its files, and the
/// path and fingerprint of each file it is given and of each reference. `None` when the rule does
/// not declare its inputs: it is not cached.
fn several_key(
    rule: &ActiveRule,
    files: &[Source<'_>],
    current: &LastRun,
    references: &BTreeMap<&str, String>,
) -> Option<String> {
    rule.rule().cache_inputs()?;
    let mut parts =
        vec!["several-files".to_owned(), current.binary.clone(), current.configuration.clone(), rule.name().to_owned()];
    parts.extend(written_inputs(rule));
    parts.push("files".to_owned());
    for source in files {
        parts.extend([source.path.to_owned(), fingerprint(source.text.as_bytes())]);
    }
    parts.push("references".to_owned());
    for (path, content) in references {
        if rule.refers_to(path) {
            parts.extend([(*path).to_owned(), content.clone()]);
        }
    }
    Some(parts.join("\n"))
}

/// The message of a read error, without its path (already given by the caller).
pub(super) fn no_path(error: &Error) -> String {
    match error {
        Error::Read { message, .. } => message.clone(),
        other => other.to_string(),
    }
}
