//! Shared by the tests that read `src/` as text: its files and the paths they write.

use std::fs;
use std::path::{Path, PathBuf};

pub fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

pub fn rust_files(directory: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
}

pub fn is_ident(character: char) -> bool {
    character == '_' || character.is_alphanumeric()
}

/// Offsets of `word` in `text` where it is not glued to a preceding identifier or `$`
/// (`$crate::` and `other_crate::` are not `crate::`).
pub fn starts_of<'a>(text: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    text.match_indices(word).map(|(at, _)| at).filter(move |&at| {
        !text
            .get(..at)
            .and_then(|before| before.chars().next_back())
            .is_some_and(|character| character == '$' || is_ident(character))
    })
}

/// The paths written by the use tree at the start of `rest`, what follows `root::`: groups are
/// expanded, `self` in a group is the path before it.
pub fn use_tree(rest: &str) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    branch(rest, &[], &mut found);
    found
}

/// `text` from its first character that is neither a blank nor in a comment.
fn past_comments(text: &str) -> &str {
    let mut rest = text.trim_start();
    loop {
        let end = if rest.starts_with("//") {
            rest.find('\n')
        } else if rest.starts_with("/*") {
            rest.find("*/").map(|at| at + 2)
        } else {
            return rest;
        };
        rest = end.and_then(|end| rest.get(end..)).unwrap_or_default().trim_start();
    }
}

/// Reads one branch of a use tree after `prefix`; returns what follows it.
fn branch<'a>(rest: &'a str, prefix: &[String], found: &mut Vec<Vec<String>>) -> &'a str {
    let mut path = prefix.to_vec();
    let mut rest = rest.trim_start();
    loop {
        if let Some(mut group) = rest.strip_prefix('{') {
            loop {
                group = past_comments(group);
                if let Some(after) = group.strip_prefix('}') {
                    return after;
                }
                let after = past_comments(branch(group, &path, found));
                if let Some(next) = after.strip_prefix(',') {
                    group = next;
                } else if let Some(end) = after.strip_prefix('}') {
                    return end;
                } else {
                    return after;
                }
            }
        }
        let length = rest.find(|character| !is_ident(character)).unwrap_or(rest.len());
        let (name, after) = rest.split_at(length);
        if !name.is_empty() && name != "self" {
            path.push(name.to_owned());
        }
        if let Some(next) = after.strip_prefix("::") {
            rest = next.trim_start();
            continue;
        }
        if !path.is_empty() {
            found.push(path);
        }
        let renamed = after.trim_start().strip_prefix("as ");
        return renamed.map_or(after, |new| new.trim_start().trim_start_matches(is_ident));
    }
}
