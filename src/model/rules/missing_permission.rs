//! `missing-permission`: a program, a service, another scene, a machine or a variable that the logic
//! uses and that the `permissions` of its scene do not allow. The engine compiles the scene, then
//! refuses the call while it runs. What is allowed too widely is asked about (CWE-250).

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::guarded::{Needed, needed};
use crate::model::facts::links::Links;
use crate::model::facts::luau_project::Project;
use crate::model::facts::permissions::{Answer, Need, too_wide};
use crate::model::facts::said::Allowed;
use crate::model::facts::scope::Scope;
use crate::model::finding::LineFinding;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "missing-permission";

/// A scene or a library, and what its logic may do.
struct Owner<'run> {
    file: usize,
    /// The library's name, when it is one.
    library: Option<&'run str>,
    is_scene: bool,
    allowed: Vec<&'run Allowed>,
    /// A file that it includes and that is not found: it may allow more.
    missing: Option<&'run str>,
    logics: BTreeSet<usize>,
}

/// The rule on the files of one run.
struct Asked<'run, 'files> {
    reads: &'run [Arc<ReadFile<'files>>],
    links: &'run Links<'files>,
    scope: Scope<'run, 'files>,
}

impl<'run> Asked<'run, '_> {
    /// Those whose logic runs with permissions of their own.
    fn owners(&self) -> Vec<Owner<'run>> {
        let owners = (0..self.reads.len()).filter(|&file| self.scope.is_owner(file));
        owners.filter_map(|file| self.owner(file)).collect()
    }

    fn owner(&self, file: usize) -> Option<Owner<'run>> {
        let said = self.scope.said(file)?;
        let texts = self.scope.texts(file);
        let is_own = |one: usize| one == file || self.scope.said(one).is_some_and(|said| said.library.is_none());
        let saids = texts.iter().filter(|&&one| is_own(one)).filter_map(|&one| self.scope.said(one));
        Some(Owner {
            file,
            library: said.library.as_deref(),
            is_scene: said.is_scene,
            allowed: saids.flat_map(|said| said.permissions.iter().flatten()).collect(),
            missing: self.scope.missing(&texts),
            logics: self.scope.logics(file),
        })
    }

    /// What `owner` lacks for one of `needs`, told where its name is written.
    fn lacks(&self, owner: &Owner<'_>, owners: &[Owner<'_>], one: &Needed) -> Option<(usize, LineFinding)> {
        if !owner.logics.contains(&one.caller) || !owner.logics.contains(&one.file) {
            return None;
        }
        if one.is_free_in_own_folder && !owner.is_scene {
            return None;
        }
        let answer = one.need.answer(&owner.allowed, owner.library.is_some());
        if answer == Answer::Allowed {
            return None;
        }
        let name = self.scope.path(owner.file);
        let line = one.need.line();
        let what = describe(&one.need);
        let doubt = if answer == Answer::Unsure {
            Some("its arguments are not written here: are they those that are allowed?".to_owned())
        } else if let Some(path) = owner.missing {
            Some(format!("`{path}` is not found: does it allow this?"))
        } else if !one.is_sure {
            Some("this name may come from elsewhere: is it used here?".to_owned())
        } else if one.is_tried {
            Some("the logic catches the refusal: does it only ask whether this is allowed?".to_owned())
        } else {
            let other = owners.iter().find(|other| {
                other.file != owner.file
                    && other.logics.contains(&one.caller)
                    && one.need.answer(&other.allowed, other.library.is_some()) == Answer::Allowed
            });
            other.map(|other| {
                format!("`{}` allows it and shares this logic: does `{name}` get here?", self.scope.path(other.file))
            })
        };
        let finding = if let Some(doubt) = doubt {
            LineFinding::doubt(one.line, format!("{what}, which `{name}` does not allow; {doubt}"))
        } else {
            let advice = declared_otherwise(&one.need, &owner.allowed).map_or_else(
                || format!("add `{line}` to the `permissions` of `{name}`"),
                |other| format!("`{name}` allows only `{other}`: call it so, or allow this too"),
            );
            LineFinding::new(one.line, format!("{what} without permission, and the engine refuses it: {advice}"))
        };
        Some((one.file, finding))
    }

    /// The `service` of the scene `owner`, and of what it brings, that it does not allow.
    fn services(&self, owner: &Owner<'_>) -> Vec<(usize, LineFinding)> {
        if owner.library.is_some() {
            return Vec::new();
        }
        let name = self.scope.path(owner.file);
        let mut found = Vec::new();
        for file in self.scope.texts(owner.file) {
            let Some(said) = self.scope.said(file) else { continue };
            for (service, line) in &said.services {
                let need = Need::Service(service.clone());
                if need.answer(&owner.allowed, false) == Answer::Allowed {
                    continue;
                }
                let written = need.line();
                let advice = format!("add `{written}` to the `permissions` of `{name}`");
                if let Some(library) = &said.library {
                    let message = format!(
                        "the library `{library}` listens to `{service}`, which `{name}` does not allow, and the engine leaves it silent: is it needed? If so, {advice}"
                    );
                    found.push((owner.file, LineFinding::doubt(self.import_line(owner.file, file), message)));
                } else if let Some(path) = owner.missing {
                    let message = format!(
                        "`service {service}` is not allowed by `{name}`; `{path}` is not found: does it allow this?"
                    );
                    found.push((file, LineFinding::doubt(*line, message)));
                } else {
                    let message = format!("`service {service}` stays silent without permission: {advice}");
                    found.push((file, LineFinding::new(*line, message)));
                }
            }
        }
        found
    }

    /// The line of `owner` that brings the file `brought`, itself or through others.
    fn import_line(&self, owner: usize, brought: usize) -> usize {
        let joins = self.scope.said(owner).into_iter().flat_map(|said| &said.joins);
        let mut bringing = joins.filter(|join| {
            self.links.found(owner, &join.path).into_iter().any(|file| self.scope.texts(file).contains(&brought))
        });
        bringing.next().map_or(1, |join| join.line)
    }

    /// What the blocks of permissions allow too widely.
    fn wide(&self) -> Vec<(usize, LineFinding)> {
        let saids = (0..self.reads.len()).filter_map(|file| Some((file, self.scope.said(file)?)));
        let allowed = saids.flat_map(|(file, said)| said.permissions.iter().flatten().map(move |one| (file, one)));
        let wide = allowed.filter_map(|(file, one)| {
            let message = format!("`{}: \"{}\"` {}", one.kind, one.name, too_wide(one)?);
            Some((file, LineFinding::doubt(one.line, message)))
        });
        wide.collect()
    }
}

/// What the logic does, in the message.
fn describe(need: &Need) -> String {
    match need {
        Need::Program(program, _) => format!("the logic starts `{program}`"),
        Need::Service(name) => format!("the logic listens to `{name}`"),
        Need::Command(name) => format!("the logic commands `{name}`"),
        Need::Scene(scene) => format!("the logic talks to the scene `{scene}`"),
        Need::Host(host) => format!("the logic connects to `{host}`"),
        Need::Variable(name) => format!("the logic sets the variable `{name}` of a program"),
    }
}

/// What `allowed` says of the program of `need`, when it only allows other arguments.
fn declared_otherwise<'one>(need: &Need, allowed: &[&'one Allowed]) -> Option<&'one str> {
    let Need::Program(program, _) = need else { return None };
    let is_it = |one: &&&Allowed| one.kind == "run" && one.name.split_whitespace().next() == Some(program.as_str());
    allowed.iter().find(is_it).map(|one| one.name.as_str())
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct MissingPermission;

impl Configurable for MissingPermission {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for MissingPermission {
    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for MissingPermission {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let links = Links::new(files, maps.installed());
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let number = |rank: usize| logic.get(rank).map(|(file, _)| *file);
        let blocks = reads.iter().filter(|read| extension(read.source().path) == Some("plm"));
        let allowed = blocks.flat_map(|read| read.said().permissions.iter().flatten());
        let compared = allowed.filter(|one| one.kind == "run").filter_map(|one| {
            let (program, _) = one.name.trim().split_once(char::is_whitespace)?;
            Some(program)
        });
        let numbered = needed(&project, &compared.collect())
            .into_iter()
            .filter_map(|one| Some(Needed { caller: number(one.caller)?, file: number(one.file)?, ..one }));
        let needs: Vec<Needed> = numbered.collect();
        let asked = Asked { reads: &reads, links: &links, scope: Scope::new(&links, &reads, maps) };
        let owners = asked.owners();
        let mut findings = asked.wide();
        for owner in &owners {
            // Each permission is told once, at the first place that needs it, a fault before a question.
            let mut lacking: BTreeMap<String, (usize, LineFinding)> = BTreeMap::new();
            for one in &needs {
                let Some((file, finding)) = asked.lacks(owner, &owners, one) else { continue };
                let rank = |file: usize, finding: &LineFinding| (finding.is_doubt(), file, finding.line);
                let told = lacking.entry(one.need.line()).or_insert_with(|| (file, finding.clone()));
                if rank(file, &finding) < rank(told.0, &told.1) {
                    *told = (file, finding);
                }
            }
            findings.extend(lacking.into_values());
            findings.extend(asked.services(owner));
        }
        // Two scenes that share a file say the same of it.
        findings.sort_by(|(left, one), (right, other)| {
            (left, one.line, &one.message).cmp(&(right, other.line, &other.message))
        });
        findings.dedup();
        findings
    }
}
