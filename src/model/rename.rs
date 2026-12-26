//! `--rename`: the map of names, and what it changes in the texts of a project.

use crate::model::rules::common::compiled;
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// A name, the one that replaces it, and the files concerned.
#[derive(Debug, Clone)]
struct Local {
    old: String,
    new: String,
    files: Regex,
}

/// The names to replace.
#[derive(Debug, Clone, Default)]
pub struct RenameMap {
    everywhere: Vec<(String, String)>,
    local: Vec<Local>,
}

impl RenameMap {
    /// The paths of those of `files`, each a `(path, text)`, that hold a name the map replaces.
    #[must_use]
    pub fn holders(&self, files: &[(String, String)]) -> Vec<String> {
        let held = |(path, text): &&(String, String)| {
            let everywhere = self.everywhere.iter().map(|(old, new)| (old, new));
            let local = self.local.iter().filter(|local| local.files.is_match(path));
            let olds: BTreeSet<&str> = everywhere
                .chain(local.map(|local| (&local.old, &local.new)))
                .filter(|(old, new)| old != new)
                .map(|(old, _)| old.as_str())
                .collect();
            spans(text).any(|(is_word, piece)| is_word && olds.contains(piece))
        };
        files.iter().filter(held).map(|(path, _)| path.clone()).collect()
    }

    fn chained(&self) -> usize {
        let pairs = || {
            let everywhere = self.everywhere.iter().map(|(old, new)| (old.as_str(), new.as_str()));
            everywhere.chain(self.local.iter().map(|local| (local.old.as_str(), local.new.as_str())))
        };
        let olds: BTreeSet<&str> = pairs().filter(|(old, new)| old != new).map(|(old, _)| old).collect();
        pairs().map(|(_, new)| new).filter(|new| olds.contains(new)).collect::<BTreeSet<_>>().len()
    }
}

/// What a map does to a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renaming {
    /// Why nothing may be written, one line each; empty when the map is accepted.
    pub refusals: Vec<String>,
    /// `(path, new text)` of each file that changes.
    pub changed: Vec<(String, String)>,
    /// Names replaced.
    pub replacements: usize,
    /// New names of the map that are also old ones: run again, the map would replace them too.
    pub chained: usize,
    /// Text files that hold an old name but are not of a kind renamed: left as they are.
    pub unread: Vec<String>,
}

/// Reads a map, one `old new [glob]` per line, `#` starting a comment. Returns it with one line
/// per refused line, naming the map `shown`.
#[must_use]
pub fn read_map(shown: &str, text: &str) -> (RenameMap, Vec<String>) {
    let mut map = RenameMap::default();
    let mut refusals = Vec::new();
    for (number, line) in (1..).zip(text.lines()) {
        let words: Vec<&str> = line.split('#').next().unwrap_or_default().split_whitespace().collect();
        let unreadable = || format!("{shown}:{number}: refused: unreadable line");
        match words.as_slice() {
            [] => {}
            [old, new] if is_name(old) && is_name(new) => match map.everywhere.iter().find(|(known, _)| known == old) {
                Some((_, chosen)) if chosen != new => {
                    refusals.push(format!("{shown}:{number}: refused: `{old}` has two new names"));
                }
                Some(_) => {}
                None => map.everywhere.push(((*old).to_owned(), (*new).to_owned())),
            },
            [old, new, glob] if is_name(old) && is_name(new) => match file_pattern(glob) {
                Some(files) => map.local.push(Local { old: (*old).to_owned(), new: (*new).to_owned(), files }),
                None => refusals.push(unreadable()),
            },
            _ => refusals.push(unreadable()),
        }
    }
    (map, refusals)
}

/// What `map` does to `files`, each a `(path, text)`.
#[must_use]
pub fn rename(map: &RenameMap, files: &[(String, String)]) -> Renaming {
    let mut renaming = Renaming {
        refusals: Vec::new(),
        changed: Vec::new(),
        replacements: 0,
        chained: map.chained(),
        unread: Vec::new(),
    };
    for (path, text) in files {
        let mut names: BTreeMap<&str, &str> =
            map.everywhere.iter().map(|(old, new)| (old.as_str(), new.as_str())).collect();
        for local in map.local.iter().filter(|local| local.files.is_match(path)) {
            names.insert(&local.old, &local.new);
        }
        let present: BTreeSet<&str> = spans(text).filter(|(is_word, _)| *is_word).map(|(_, piece)| piece).collect();
        let mut taken: BTreeMap<&str, &str> = BTreeMap::new();
        for (&old, &new) in names.iter().filter(|(old, _)| present.contains(*old)) {
            if present.contains(new) && !names.contains_key(new) {
                renaming.refusals.push(format!("{path}: refused: `{old}` -> `{new}`, but `{new}` is already there"));
            }
            let first = *taken.entry(new).or_insert(old);
            if first != old {
                renaming.refusals.push(format!("{path}: refused: `{old}` and `{first}` would both become `{new}`"));
            }
        }
        let mut replaced = 0;
        let after: String = spans(text)
            .map(|(is_word, piece)| match names.get(piece) {
                Some(&new) if is_word => {
                    replaced += 1;
                    new
                }
                _ => piece,
            })
            .collect();
        if replaced > 0 {
            renaming.replacements += replaced;
            renaming.changed.push((path.clone(), after));
        }
    }
    renaming
}

/// A character of a word in any alphabet, combining marks included.
static WORD: LazyLock<Regex> = LazyLock::new(|| compiled(r"\A\w\z"));

fn starts_name(letter: char) -> bool {
    letter.is_alphabetic() || letter == '_'
}

fn continues_name(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_' || WORD.is_match(letter.encode_utf8(&mut [0; 4]))
}

fn is_name(word: &str) -> bool {
    word.starts_with(starts_name) && word.chars().all(continues_name)
}

/// `text` cut into names (`true`) and the rest (`false`).
fn spans(text: &str) -> impl Iterator<Item = (bool, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let is_word = rest.starts_with(starts_name);
        let end = if is_word { rest.find(|letter| !continues_name(letter)) } else { rest.find(starts_name) };
        let (piece, after) = rest.split_at_checked(end.unwrap_or(rest.len())).unwrap_or((rest, ""));
        rest = after;
        Some((is_word, piece))
    })
}

/// The pattern of a file of the map, read as Python's `fnmatch`: `*` (which crosses `/`), `?`
/// and `[...]`, `[!...]`. `None` when it cannot be read.
fn file_pattern(glob: &str) -> Option<Regex> {
    let mut pattern = String::from(r"(?s)\A");
    let mut letters = glob.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '*' => pattern.push_str(".*"),
            '?' => pattern.push('.'),
            '[' => {
                pattern.push('[');
                let mut first = true;
                for inside in letters.by_ref() {
                    match inside {
                        ']' if !first => break,
                        '!' if first => pattern.push('^'),
                        '-' => pattern.push('-'),
                        _ => pattern.push_str(&regex::escape(inside.encode_utf8(&mut [0; 4]))),
                    }
                    first = false;
                }
                pattern.push(']');
            }
            _ => pattern.push_str(&regex::escape(letter.encode_utf8(&mut [0; 4]))),
        }
    }
    pattern.push_str(r"\z");
    Regex::new(&pattern).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_names_only_and_local_lines_only_in_their_files() {
        let (map, refusals) = read_map("map", "ab cd # note\nef gh src/*.plm\n");
        assert_eq!(refusals, Vec::<String>::new());
        let files = [("src/a/b.plm".to_owned(), "ab abc 2ab ef".to_owned()), ("c.luau".to_owned(), "ef".to_owned())];
        let renaming = rename(&map, &files);
        assert_eq!(renaming.changed, [("src/a/b.plm".to_owned(), "cd abc 2cd gh".to_owned())]);
        assert_eq!(renaming.replacements, 3);
    }
}
