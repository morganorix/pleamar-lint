//! Whether the file of a new component sees the names that the fixed values of its drawing read.
//! Who sees what is answered by [`Placement::sees`] alone.

use super::project::Placement;
use crate::core::plm::{Kind, Token, tokens};
use crate::model::rule::Source;
use crate::model::rules::scenes::read_scenes;
use std::collections::{BTreeMap, BTreeSet};

/// The names that the components of each file declare for themselves.
pub(super) type Locals = BTreeMap<String, BTreeSet<String>>;

/// A name of a fixed value that the destination does not see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unseen {
    /// The name.
    pub name: String,
    /// The file that declares it for the places.
    pub path: String,
    /// Its line.
    pub line: usize,
}

pub(super) fn locals(sources: &[Source<'_>]) -> Locals {
    let mut found = Locals::new();
    for by_file in read_scenes(sources).components.values() {
        for (file, declared) in by_file {
            let Some(source) = sources.get(*file) else { continue };
            let names = found.entry(source.path.to_owned()).or_default();
            names.extend(declared.parameters.iter().map(|parameter| parameter.name.clone()));
            names.extend(declared.lets.iter().chain(declared.properties.keys()).chain(&declared.own).cloned());
        }
    }
    found
}

/// The names that a writing reads: neither a function nor a part of a dotted name.
fn names_of(writing: &str) -> Vec<String> {
    let found = tokens(writing);
    let is_mark =
        |token: Option<&Token>, mark: &str| matches!(token, Some(Token { kind: Kind::Mark(one), .. }) if *one == mark);
    let each = found.iter().enumerate().filter_map(|(at, token)| {
        let Kind::Name(name) = &token.kind else { return None };
        let before = at.checked_sub(1).and_then(|one| found.get(one));
        let after = found.get(at + 1);
        let is_other = is_mark(before, ".") || is_mark(after, ".") || is_mark(after, "(");
        (!is_other).then(|| name.clone())
    });
    each.collect()
}

impl Placement<'_> {
    /// The file and line of the `let` that `name` means at one of `places`: nothing when it is not
    /// resolved.
    fn declared_for(&self, name: &str, places: &BTreeSet<&str>) -> Option<(String, usize)> {
        places.iter().find_map(|place| {
            if self.locals.get(*place).is_some_and(|names| names.contains(name)) {
                return None;
            }
            let mut scenes = self.scenes_reading(place);
            // A file that no scene reads sees what it imports.
            scenes.push(place);
            scenes.into_iter().find_map(|scene| {
                self.files.sees(place, self.files_of(scene)).into_iter().find_map(|file| {
                    let mut lets = self.files.by_path.get(file)?.declarations.iter();
                    let found = lets.find(|one| one.component.is_none() && !one.is_spring && one.name == name)?;
                    Some((file.to_owned(), found.line))
                })
            })
        })
    }

    /// Whether `library` declares `name` or imports a file that does.
    fn sees_name(&self, library: &str, name: &str) -> bool {
        let mut declaring = self.files.by_path.iter().filter(|(_, file)| {
            file.declarations.iter().any(|one| one.component.is_none() && !one.is_spring && one.name == name)
        });
        declaring.any(|(path, _)| self.sees(library, path))
    }

    /// The names of the fixed values of which `library` sees no writing as a whole.
    pub(super) fn unseen(
        &self,
        library: &str,
        fixed: &[(String, Vec<String>)],
        places: &BTreeSet<&str>,
    ) -> Vec<Unseen> {
        let mut found: Vec<Unseen> = Vec::new();
        for (_, writings) in fixed {
            let each: Vec<Vec<Unseen>> = writings
                .iter()
                .map(|writing| {
                    let names = names_of(writing).into_iter();
                    let resolved = names.filter_map(|name| {
                        let (path, line) = self.declared_for(&name, places)?;
                        (!self.sees_name(library, &name)).then_some(Unseen { name, path, line })
                    });
                    resolved.collect()
                })
                .collect();
            // One writing seen as a whole is enough to write the value.
            if each.iter().all(|writing| !writing.is_empty()) {
                for one in each.into_iter().flatten() {
                    if !found.contains(&one) {
                        found.push(one);
                    }
                }
            }
        }
        found
    }
}
