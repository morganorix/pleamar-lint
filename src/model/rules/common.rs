//! What the rules and the other readers of a source line share: options, patterns, comments.

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::facts::links::Links;
use crate::model::facts::luau_text::code_lines;
use crate::model::facts::requires::Requires;
use crate::model::finding::LineFinding;
use crate::model::layers::FileLink;
use crate::model::source::Source;
use crate::model::structure::{Construction, UnitKind};
use regex::Regex;
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

/// The `message` option of a rule, refused when empty.
pub(crate) fn required_message(message: String) -> Result<String, String> {
    if message.is_empty() { Err("option `message` is missing".to_owned()) } else { Ok(message) }
}

/// The function names of the option `name`, an empty one refused.
pub(crate) fn function_names(names: Vec<String>, name: &str) -> Result<BTreeSet<String>, String> {
    if names.iter().any(String::is_empty) {
        Err(format!("option `{name}` holds an empty function name"))
    } else {
        Ok(names.into_iter().collect())
    }
}

/// The option `runners`: the names of the functions that start a program, those of the engine without it.
pub(crate) fn runner_names(given: Option<Vec<String>>) -> Result<BTreeSet<String>, String> {
    let names = given.unwrap_or_else(|| vec!["run".to_owned(), "spawn".to_owned()]);
    if names.is_empty() { Err("option `runners` is empty".to_owned()) } else { function_names(names, "runners") }
}

/// The `comment` option of a rule, refused when empty: an empty token would cut every line at
/// its start and leave the rule silent.
pub(crate) fn optional_comment(comment: Option<String>, option: &str) -> Result<Option<String>, String> {
    if comment.as_deref() == Some("") { Err(format!("option `{option}` is empty")) } else { Ok(comment) }
}

/// The limit set by the option `name`, `default` without it: an integer, 1 or more.
pub(crate) fn limit(value: Option<toml::Value>, name: &str, default: usize) -> Result<usize, String> {
    let Some(value) = value else { return Ok(default) };
    let number = value.as_integer().and_then(|number| usize::try_from(number).ok()).filter(|&number| number > 0);
    number.ok_or_else(|| format!("option `{name}` must be an integer, 1 or more, not `{value}`"))
}

/// Quoted text of a source line, escapes included.
pub(crate) static QUOTED: LazyLock<Regex> = LazyLock::new(|| compiled(r#""(?:[^"\\]|\\.)*""#));

/// Compiles a pattern written in the source of a rule.
pub(crate) fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|error| unreachable!("constant pattern {pattern}: {error}"))
}

/// A regular expression written in the configuration (syntax of the `regex` crate).
#[derive(Debug, Clone)]
pub struct ConfiguredPattern(pub Regex);

impl<'de> Deserialize<'de> for ConfiguredPattern {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Regex::new(&text).map(Self).map_err(|error| serde::de::Error::custom(format!("pattern `{text}`: {error}")))
    }
}

/// Token that starts a comment in Luau: the rules that get it read the long strings and the block comments too.
pub(crate) const LUAU_COMMENT: &str = "--";

/// `text` as the rules read it line by line: for Luau (`comment` is [`LUAU_COMMENT`]), without its long
/// strings and its comments. Lines keep their numbers.
pub(crate) fn readable<'text>(text: &'text str, comment: Option<&str>) -> Cow<'text, str> {
    if comment == Some(LUAU_COMMENT) { Cow::Owned(code_lines(text)) } else { Cow::Borrowed(text) }
}

/// The code of `line`: the text before `comment`, or the whole line without `comment`.
pub(crate) fn code_of<'line>(line: &'line str, comment: Option<&str>) -> &'line str {
    comment.and_then(|comment| split_comment(line, comment)).map_or(line, |(code, _)| code)
}

/// The code and the comment of `line`, cut at the first `comment` that is not inside a text between
/// double quotes (`"https://..."`). A `#` only starts a comment where a word starts: `$#`, `${name#*/}`.
pub(crate) fn split_comment<'line>(line: &'line str, comment: &str) -> Option<(&'line str, &'line str)> {
    line.match_indices(comment).find_map(|(start, _)| {
        let (code, rest) = line.split_at_checked(start)?;
        let starts_word = comment != "#"
            || code.chars().next_back().is_none_or(|before| before.is_whitespace() || ";&|()<>".contains(before));
        (starts_word && !ends_inside_text(code, comment)).then(|| (code, rest.strip_prefix(comment).unwrap_or(rest)))
    })
}

/// Whether a text opened in `code` is still open at its end: between double quotes, and in Luau and
/// shell (their `comment` says which) between apostrophes or backquotes too.
fn ends_inside_text(code: &str, comment: &str) -> bool {
    let (is_shell, is_luau) = (comment == "#", comment == LUAU_COMMENT);
    let (mut open, mut escaped) = (None, false);
    for letter in code.chars() {
        match letter {
            _ if escaped => escaped = false,
            // Between apostrophes, the shell has no escape.
            '\\' if !(is_shell && open == Some('\'')) => escaped = true,
            _ if open == Some(letter) => open = None,
            '"' if open.is_none() => open = Some(letter),
            '\'' | '`' if open.is_none() && (is_shell || is_luau) => open = Some(letter),
            _ => {}
        }
    }
    open.is_some()
}

/// `number` links.
pub(super) fn links_of(number: usize) -> String {
    if number == 1 { "1 link".to_owned() } else { format!("{number} links") }
}

/// Each finding of `findings`, given with the path of its file, with the index of that file in
/// `files` instead: what a rule that compares several files returns.
pub(super) fn with_file_index(
    files: &[Source<'_>],
    findings: impl Iterator<Item = (String, LineFinding)>,
) -> Vec<(usize, LineFinding)> {
    findings
        .filter_map(|(path, finding)| Some((files.iter().position(|source| source.path == path)?, finding)))
        .collect()
}

/// The line `line` of the file `from` that needs the file `to`, both by number.
pub(in crate::model) fn file_link<'files>(
    links: &Links<'files>,
    from: usize,
    line: usize,
    to: usize,
) -> FileLink<'files> {
    let path = |file: usize| links.files.get(file).map_or("", |source| source.path);
    FileLink { from: path(from), line, to: path(to), caller: None, called: to }
}

/// The files that hold a scene.
pub(in crate::model) fn scene_files(links: &Links<'_>, map: &Construction) -> impl Iterator<Item = usize> {
    let scenes = map.units.iter().filter(|unit| unit.kind == UnitKind::Scene);
    scenes.filter_map(|unit| links.number(&unit.path))
}

/// What the `require` of the Luau files find, from the logics that a scene or a library starts, and
/// the links that they make.
pub(in crate::model) fn require_links<'files>(
    links: &Links<'files>,
    reads: &[Arc<ReadFile<'files>>],
    map: &Construction,
) -> (Requires<'files>, Vec<FileLink<'files>>) {
    let is_library =
        |file: &ReadFile<'_>| extension(file.source().path) == Some("plm") && file.said().library.is_some();
    let libraries = reads.iter().enumerate().filter(|(_, file)| is_library(file)).map(|(file, _)| file);
    let started: BTreeSet<usize> = scene_files(links, map).chain(libraries).collect();
    let logic = |file: usize| links.number(&format!("{}luau", links.files.get(file)?.path.strip_suffix("plm")?));
    let logics: Vec<usize> = started.into_iter().filter_map(logic).collect();
    let requires = Requires::new(links, reads, &logics);
    let found = requires.links.iter().map(|one| file_link(links, one.from, one.line, one.to)).collect();
    (requires, found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_token_inside_a_text_starts_no_comment() {
        assert_eq!(split_comment(r#"let a = "https://b" // note"#, "//"), Some((r#"let a = "https://b" "#, " note")));
        assert_eq!(split_comment(r#"local a = "x \" -- y""#, "--"), None);
        assert_eq!(code_of(r#"let a = "https://b""#, Some("//")), r#"let a = "https://b""#);
        assert_eq!(code_of("let a = 1 // it's \"b", Some("//")), "let a = 1 ");
    }

    #[test]
    fn in_a_shell_a_comment_starts_a_word() {
        for code in ["[ $# -le 5 ] || exit 2", "echo ${#name} ${path#*/} ${path##*/}", "echo $((16#ff)) a#b"] {
            assert_eq!(split_comment(code, "#"), None, "{code}");
        }
        assert_eq!(split_comment("[ $# -le 5 ] # note", "#"), Some(("[ $# -le 5 ] ", " note")));
        assert_eq!(split_comment("run;# note", "#"), Some(("run;", " note")));
        assert_eq!(split_comment("# note", "#"), Some(("", " note")));
        assert_eq!(split_comment("a=1// note", "//"), Some(("a=1", " note")));
    }
}
