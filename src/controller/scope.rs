//! Decides what a run checks: everything, with the reason, or the changed files and their
//! dependents.

use crate::controller::arguments::{Reach, Request};
use crate::controller::reading::read_present;
use crate::core::parallel::map_all;
use crate::model::configuration::{Configuration, Link};
use crate::model::error::Error;
use crate::model::scope::{Scope, Sought, Summary, linked};
use crate::service::cache::LastRun;
use crate::service::git::Repository;
use std::collections::{BTreeMap, BTreeSet};

/// Folder of the configuration of a project: a change there changes what the rules say.
const CONFIGURATION_FOLDER: &str = ".pleamar-lint/";

/// The scope of a run (`None`: everything) and what to tell of it.
pub(super) struct Decision {
    pub scope: Option<Scope>,
    pub summary: Summary,
}

fn all(reason: String) -> Decision {
    Decision { scope: None, summary: Summary::All(reason) }
}

/// Decides the scope of `request`. `current` is what this run would record, `last` what the
/// previous one recorded; `project` the files of the project. The files read to decide are added to `texts`.
///
/// # Errors
///
/// A link of the configuration leading nowhere.
pub(super) fn decide(
    request: &Request,
    repository: Result<&Repository, &String>,
    current: &LastRun,
    last: Option<&LastRun>,
    configuration: &Configuration,
    project: &[String],
    texts: &mut BTreeMap<String, String>,
) -> Result<Decision, Error> {
    if request.reach == Reach::All {
        return Ok(Decision { scope: None, summary: Summary::Asked });
    }
    let repository = match repository {
        Ok(repository) => repository,
        Err(reason) => return Ok(all(reason.clone())),
    };
    let base = &request.base;
    match repository.is_on(base) {
        Ok(false) => {}
        Ok(true) => return Ok(all(format!("on the base branch `{base}`"))),
        Err(reason) => return Ok(all(reason)),
    }
    if let Some(last) = last {
        if last.binary != current.binary {
            return Ok(all("binary changed since the last run, cache ignored".to_owned()));
        }
        if last.configuration != current.configuration {
            return Ok(all("configuration changed since the last run, cache ignored".to_owned()));
        }
    }
    let (mut changed, mut files) = match repository.changed(base).and_then(|changed| Ok((changed, repository.files()?)))
    {
        Ok(found) => found,
        Err(reason) => return Ok(all(reason)),
    };
    if changed.iter().any(|path| path.starts_with(CONFIGURATION_FOLDER)) {
        return Ok(all(format!("{CONFIGURATION_FOLDER} changed since {base}")));
    }
    changed.retain(|path| !configuration.ignored().contains(path));
    files.retain(|path| !configuration.ignored().contains(path));
    match targeted(request, repository, &changed, &files, configuration.links(), project, texts) {
        Ok(found) => found,
        Err(reason) => Ok(all(reason)),
    }
}

/// The changed files and their dependents. The outer error is a git failure.
fn targeted(
    request: &Request,
    repository: &Repository,
    changed: &BTreeSet<String>,
    files: &BTreeSet<String>,
    links: &[Link],
    project: &[String],
    texts: &mut BTreeMap<String, String>,
) -> Result<Result<Decision, Error>, String> {
    let mut sought = Sought::default();
    let mut hunks = repository.changed_lines(&request.base)?;
    read_present(&request.root, changed.iter().map(String::as_str), texts);
    for path in changed {
        let numbered = hunks.remove(path);
        if let Some(text) = repository.content_in(&request.base, path)? {
            let old = numbered.as_ref().map_or_else(|| every_line(&text), |(old, _)| old.clone());
            sought.add(path, &text, &old);
        }
        if let Some(text) = texts.get(path) {
            let new = numbered.map_or_else(|| every_line(text), |(_, new)| new);
            sought.add(path, text, &new);
        }
    }
    let exists: BTreeSet<&str> = project.iter().map(String::as_str).collect();
    let present: BTreeSet<&str> = changed.iter().map(String::as_str).filter(|path| exists.contains(path)).collect();
    let mut dependents: BTreeSet<&str> = match linked(links, changed, project) {
        Ok(found) => found,
        Err(message) => {
            let path = request.configuration.display().to_string();
            return Ok(Err(Error::Configuration { path, line: None, message }));
        }
    };
    if !sought.is_empty() {
        let present: Vec<&str> = files.iter().map(String::as_str).filter(|path| exists.contains(path)).collect();
        // A file that cannot be read cites nothing; if a rule reads it, the run will say so.
        read_present(&request.root, present.iter().copied(), texts);
        let concerned = map_all(&present, |path| texts.get(*path).is_some_and(|text| sought.concerns(path, text)));
        dependents
            .extend(present.iter().zip(concerned).filter_map(|(&path, is_concerned)| is_concerned.then_some(path)));
    }
    dependents.retain(|path| !present.contains(path));
    let mut selected: BTreeSet<String> = present.iter().chain(&dependents).map(|&path| path.to_owned()).collect();
    let counted = selected.len();
    selected.extend(request.added.iter().cloned());
    let summary =
        Summary::Targeted { changed: present.len(), dependents: dependents.len(), added: selected.len() - counted };
    let mut touched = selected.clone();
    touched.extend(changed.iter().cloned());
    Ok(Ok(Decision { scope: Some(Scope { files: selected, touched }), summary }))
}

fn every_line(text: &str) -> BTreeSet<usize> {
    (1..=text.lines().count()).collect()
}
