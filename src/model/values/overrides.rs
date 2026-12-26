//! The local `let` and `spring` that take the name of one of a library visible from there: of the
//! same value, a duplicate; of another, an override that is kept.

use super::literals::{Declaration, Written};
use crate::model::files::Files;
use std::collections::BTreeSet;

/// A local declaration with the name of a common one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Local {
    /// The file of the local declaration.
    pub path: String,
    /// Its line.
    pub line: usize,
    /// The name both have.
    pub name: String,
    /// `spring` rather than `let`.
    pub is_spring: bool,
    /// The local value, as written.
    pub value: String,
    /// The library that declares the common one.
    pub common_path: String,
    /// Its line there.
    pub common_line: usize,
    /// The common value, as written there.
    pub common_value: String,
}

/// The duplicates and the overrides of some files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shadows {
    /// Same value: to delete.
    pub duplicates: Vec<Local>,
    /// Another value: kept.
    pub overrides: Vec<Local>,
}

impl Shadows {
    /// Those of several scenes, each place once. A place that overrides in one is never deleted.
    pub(super) fn merged<'of>(each: impl Iterator<Item = &'of Self>) -> Self {
        let mut duplicates = BTreeSet::new();
        let mut overrides = BTreeSet::new();
        for one in each {
            duplicates.extend(one.duplicates.iter().cloned());
            overrides.extend(one.overrides.iter().cloned());
        }
        duplicates.retain(|local: &Local| {
            !overrides.iter().any(|over: &Local| over.path == local.path && over.line == local.line)
        });
        Self { duplicates: duplicates.into_iter().collect(), overrides: overrides.into_iter().collect() }
    }
}

impl Files<'_> {
    /// The first library visible from the declaration that declares its name at its top level.
    fn common<'of>(
        &'of self,
        (path, file): (&'of str, &'of Written),
        local: &Declaration,
        scene_files: &'of [String],
    ) -> Option<(&'of str, &'of Declaration)> {
        // A `let` of a library outside components is its common name, not a local one.
        let visible = self.sees(path, scene_files).into_iter();
        visible.filter(|other| local.component.is_some() || !file.is_library || *other != path).find_map(|other| {
            let library = self.by_path.get(other).filter(|file| file.is_library)?;
            let found = library.declarations.iter().find(|common| {
                common.component.is_none() && common.name == local.name && common.is_spring == local.is_spring
            });
            found.map(|common| (other, common))
        })
    }

    /// The duplicates and overrides that the scene of file `scene` sees in `paths`.
    pub(super) fn shadows(&self, paths: &[String]) -> Shadows {
        let mut found = Shadows::default();
        for (path, file) in self.of(paths) {
            let locals = file.declarations.iter().filter(|local| local.component.is_some() || !file.is_library);
            for local in locals {
                let Some((common_path, common)) = self.common((path, file), local, paths) else { continue };
                let told = Local {
                    path: path.to_owned(),
                    line: local.line,
                    name: local.name.clone(),
                    is_spring: local.is_spring,
                    value: local.shown.clone(),
                    common_path: common_path.to_owned(),
                    common_line: common.line,
                    common_value: common.shown.clone(),
                };
                if local.canonical != common.canonical {
                    found.overrides.push(told);
                } else if local.is_literal && !file.is_generated {
                    found.duplicates.push(told);
                }
            }
        }
        found
    }
}
