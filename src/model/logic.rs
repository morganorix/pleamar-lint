//! `--same-logic`: compares the instructions that `luau-compile --text -O1 -g0` gives for two
//! versions of a file. Without debug information a local has no name, only a place.

use crate::core::alignment::align;
use crate::model::proof::{Deviation, Genre};
use regex::{Captures, Regex};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// A field, method, global or text of an instruction: `['name']`.
static NAMED: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\['(.*?)'(?:\.\.\.)?\](\s|$)").ok());
/// The place of a constant, which moves when two names become one.
static CONSTANT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\bK\d+\b|(CALLFB )(.*)\[\d+\]$").ok());
static IMPORT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"((?:GETIMPORT|DUPTABLE) R\d+) \d+").ok());

/// The names that replaced each old name, over every file.
#[derive(Debug, Clone, Default)]
pub struct Renamed {
    becomes: BTreeMap<String, BTreeSet<String>>,
    comes_from: BTreeMap<String, BTreeSet<String>>,
}

impl Renamed {
    /// The names that became several, or that several became: shown, without preventing the proof.
    #[must_use]
    pub fn deviations(&self) -> Vec<Deviation> {
        let listed = |names: &BTreeSet<String>| names.iter().map(String::as_str).collect::<Vec<_>>().join(", ");
        let shown = |genre, message| Deviation { path: String::new(), line: None, genre, message, fails: false };
        let split = self.becomes.iter().filter(|(_, names)| names.len() > 1);
        let merged = self.comes_from.iter().filter(|(_, names)| names.len() > 1);
        split
            .map(|(old, names)| shown(Genre::Split, format!("{old} -> {}", listed(names))))
            .chain(merged.map(|(new, names)| shown(Genre::Merged, format!("{new} <- {}", listed(names)))))
            .collect()
    }
}

/// The instruction without its names nor the places of its constants.
fn shape(line: &str) -> String {
    if line.starts_with("Function ") {
        return "Function".to_owned();
    }
    let mut shaped = Cow::Borrowed(line);
    if let Some(named) = NAMED.as_ref() {
        shaped = Cow::Owned(named.replace_all(&shaped, "[§]${2}").into_owned());
    }
    if let Some(import) = IMPORT.as_ref() {
        shaped = Cow::Owned(import.replace_all(&shaped, "${1}").into_owned());
    }
    if let Some(constant) = CONSTANT.as_ref() {
        let replaced = constant.replace_all(&shaped, |found: &Captures<'_>| {
            let part = |index| found.get(index).map_or("", |part| part.as_str());
            format!("{}K{}", part(1), part(2))
        });
        shaped = Cow::Owned(replaced.into_owned());
    }
    shaped.into_owned()
}

fn names(line: &str) -> impl Iterator<Item = &str> {
    NAMED
        .iter()
        .flat_map(move |named| named.captures_iter(line).filter_map(|found| found.get(1)).map(|one| one.as_str()))
}

/// The stretches of instructions that differ between two listings of the file `path`; the names
/// that changed in the others are added to `renamed`.
#[must_use]
pub fn compare(path: &str, before: &[String], after: &[String], renamed: &mut Renamed) -> Vec<Deviation> {
    let shapes = |lines: &[String]| lines.iter().map(|line| shape(line)).collect::<Vec<_>>();
    let shown = |lines: &[String]| lines.iter().take(6).map(|line| line.trim()).collect::<Vec<_>>().join(" | ");
    let mut found = Vec::new();
    for stretch in align(&shapes(before), &shapes(after)) {
        let left = before.get(stretch.first).unwrap_or_default();
        let right = after.get(stretch.second).unwrap_or_default();
        if !stretch.equal {
            found.push(Deviation::different(path, None, format!("{} -> {}", shown(left), shown(right))));
            continue;
        }
        for (line, other) in left.iter().zip(right).filter(|(line, _)| !line.starts_with("Function ")) {
            for (old, new) in names(line).zip(names(other)).filter(|(old, new)| old != new) {
                renamed.becomes.entry(old.to_owned()).or_default().insert(new.to_owned());
                renamed.comes_from.entry(new.to_owned()).or_default().insert(old.to_owned());
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renamed_field_is_the_same_logic_another_instruction_is_not() {
        let lines = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
        let before = lines("GETTABLEKS R1 R0 K0 ['one']\nCALLFB R1 1 1 [0]\nRETURN R1 1");
        let after = lines("GETTABLEKS R1 R0 K1 ['two']\nCALLFB R1 1 1 [3]\nRETURN R1 1");
        let mut renamed = Renamed::default();
        assert_eq!(compare("a.luau", &before, &after, &mut renamed), Vec::new());
        assert!(renamed.deviations().is_empty() && renamed.becomes.contains_key("one"));
        assert_eq!(compare("a.luau", &before, &lines("RETURN R0 0"), &mut renamed).len(), 1);
    }
}
