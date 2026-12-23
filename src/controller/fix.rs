//! `--fix`: checks, corrects the files whose correction is proven, then checks again.

use crate::controller::arguments::{Fix, Request};
use crate::controller::proofs::Comparison;
use crate::controller::runner::{self, Outcome, no_path};
use crate::core::layout::Syntax;
use crate::core::path::{extension, relative};
use crate::core::script::is_shell;
use crate::model::error::Error;
use crate::model::exception::{self, MARKER};
use crate::model::finding::{Finding, Report};
use crate::model::fix::{Fixer, Wanted, fixed};
use crate::model::proof::Proof;
use crate::model::rules::{ActiveRule, Kind, active_rules};
use crate::service::files::{is_plain_file, is_present, read_bytes, write_text_atomically};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What `--fix` did, or would do.
#[derive(Debug, Clone)]
pub struct Correction {
    /// The check of what is left (of the files as they were with `--dry-run`).
    pub outcome: Outcome,
    /// Faults corrected.
    pub faults: usize,
    /// `(path, text before, text after)` of each corrected file.
    pub changes: Vec<(String, String, String)>,
    /// `(path, reason)` of each file that could have been corrected and was left.
    pub left: Vec<(String, String)>,
}

/// Corrects what `request` asks for, with the kinds of rules of the `project`.
///
/// # Errors
///
/// Those of a check, [`Error::Usage`] for a named file that is not there, [`Error::Read`] when a
/// named file cannot be looked at. A file that cannot be corrected is in [`Correction::left`].
pub fn run(request: &Request, fix: &Fix, project: &[Kind]) -> Result<Correction, Error> {
    let (named, links) = named_files(&request.root, &fix.files)?;
    let (_, configuration) = runner::configuration_of(request, project)?;
    let rules = active_rules(&configuration);
    let baseline = runner::read_baseline(&request.root.join(crate::model::baseline::FILE))?.entries();
    let outcome = only(runner::run_with(request, project)?, named.as_ref());
    let unread =
        named.iter().flatten().filter(|path| !links.contains(path) && !rules.iter().any(|rule| rule.reads(path)));
    let mut left: Vec<_> = unread.map(|path| (path.clone(), "no rule reads it".to_owned())).collect();
    left.extend(links.into_iter().map(|path| (path, "a symbolic link".to_owned())));
    let mut correction = Correction { outcome, faults: 0, changes: Vec::new(), left };
    let Some(report) = report_of(&correction.outcome) else { return Ok(correction) };
    // A rule in report mode is only corrected in a file named.
    let reported = report.reported.iter().filter(|_| named.is_some());
    let mut wanted: BTreeMap<String, BTreeMap<usize, Wanted>> = BTreeMap::new();
    for finding in report.findings.iter().chain(reported) {
        want(&mut wanted, finding, &rules);
    }
    for (path, lines) in &wanted {
        let noted = baseline.iter().filter(|entry| &entry.file == path).map(|entry| entry.line.as_str()).collect();
        match corrected(request, fix, path, lines, &noted) {
            Ok(Some((before, after, faults))) => {
                correction.faults += faults;
                correction.changes.push((path.clone(), before, after));
            }
            Ok(None) => {}
            Err(reason) => correction.left.push((path.clone(), reason)),
        }
    }
    if !fix.dry_run && !correction.changes.is_empty() {
        correction.outcome = only(runner::run_with(request, project)?, named.as_ref());
    }
    Ok(correction)
}

/// The named files as paths of the project (`None` when none is named), and those that are links.
fn named_files(root: &Path, files: &[PathBuf]) -> Result<(Option<BTreeSet<String>>, Vec<String>), Error> {
    let mut named = BTreeSet::new();
    let mut links = Vec::new();
    for file in files {
        let folder = file.parent().filter(|folder| folder.components().next().is_some()).unwrap_or(Path::new("."));
        let path = folder
            .canonicalize()
            .ok()
            .zip(root.canonicalize().ok())
            .zip(file.file_name())
            .and_then(|((folder, root), name)| relative(&root, &folder.join(name)));
        let Some(path) = path.filter(|_| is_present(file).unwrap_or(false)) else {
            return Err(Error::Usage(format!("`--fix`: no file `{}` in the project", file.display())));
        };
        if !is_plain_file(root, &path)? {
            links.push(path.clone());
        }
        named.insert(path);
    }
    Ok(((!files.is_empty()).then_some(named), links))
}

/// The outcome of a check, limited to the `named` files.
fn only(mut outcome: Outcome, named: Option<&BTreeSet<String>>) -> Outcome {
    if let Some(named) = named
        && let Outcome::Checked { report, .. } | Outcome::Incomplete { report, .. } = &mut outcome
    {
        for findings in [&mut report.findings, &mut report.doubts, &mut report.reported] {
            findings.retain(|finding| named.contains(&finding.path));
        }
    }
    outcome
}

fn report_of(outcome: &Outcome) -> Option<&Report> {
    match outcome {
        Outcome::Checked { report, .. } | Outcome::Incomplete { report, .. } => Some(report),
        _ => None,
    }
}

/// Adds `finding` to what may be corrected, when it is of a kind that can be.
fn want(wanted: &mut BTreeMap<String, BTreeMap<usize, Wanted>>, finding: &Finding, rules: &[ActiveRule]) {
    let useless = (finding.rule == exception::RULE).then(|| exception::useless_rule(&finding.message)).flatten();
    let fixer = rules.iter().find(|rule| rule.name() == finding.rule).and_then(ActiveRule::fixer);
    let split = fixer == Some(Fixer::SameLine) && finding.message.starts_with("SameLineStatement");
    if useless.is_none() && !split && fixer != Some(Fixer::TrailingSpace) {
        return;
    }
    let line = wanted.entry(finding.path.clone()).or_default().entry(finding.line).or_default();
    if let Some(rule) = useless {
        line.useless.insert(rule.to_owned());
    } else if split {
        line.split += 1;
    } else {
        line.trim.push(finding.message.starts_with("trailing"));
    }
}

/// The text before and after of the file `path` once corrected and written, with the number of
/// faults; `None` when nothing changes, the reason when it is left.
type Outcomes = Result<Option<(String, String, usize)>, String>;

fn corrected(
    request: &Request,
    fix: &Fix,
    path: &str,
    lines: &BTreeMap<usize, Wanted>,
    noted: &BTreeSet<&str>,
) -> Outcomes {
    let said = |error: Error| no_path(&error);
    if !is_plain_file(&request.root, path).map_err(said)? {
        return Err("not a plain file".to_owned());
    }
    let file = request.root.join(path);
    let Ok(before) = String::from_utf8(read_bytes(&file).map_err(said)?) else { return Err("not UTF-8".to_owned()) };
    let extension = extension(path).unwrap_or_default();
    let (syntax, proof) = match extension {
        "plm" => (Syntax::Scene, Proof::SameCode),
        "luau" => (Syntax::Luau, Proof::SameLogic),
        _ if is_shell(&before, extension) => (Syntax::Shell, Proof::SameCode),
        _ => return Err("no proof for this kind of file".to_owned()),
    };
    let after = fixed(syntax, &before, lines, noted);
    if after.text == before {
        return Ok(None);
    }
    proven(&request.root, proof, path, &before, &after.text)?;
    if !fix.dry_run {
        if read_bytes(&file).map_err(said)? != before.as_bytes() {
            return Err("changed since it was read".to_owned());
        }
        write_text_atomically(&file, &after.text).map_err(said)?;
    }
    Ok(Some((before, after.text, after.faults)))
}

/// Why the two texts are not proven the same, with the comparisons of `--same-code` and `--same-logic`.
fn proven(root: &Path, proof: Proof, path: &str, before: &str, after: &str) -> Result<(), String> {
    // The proofs count the exceptions; those removed here silenced nothing.
    let neutral = |text: &str| text.replace(MARKER, "pleamar-lint allow");
    let (before, after) = (neutral(before), neutral(after));
    let said = |error: Error| error.to_string();
    let mut comparison = Comparison::new(proof, root).map_err(said)?;
    let mut deviations = comparison.compare(path, &before, &after).map_err(said)?;
    deviations.extend(comparison.conclude());
    match deviations.iter().find(|deviation| deviation.fails) {
        None => Ok(()),
        Some(deviation) => Err(format!("`--{}` does not prove it: {}", proof.name(), deviation.message)),
    }
}
