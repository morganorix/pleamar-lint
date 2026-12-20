//! The proofs of a change (`--same-names`, `--same-code`; `--same-logic` is in
//! [`crate::model::logic`]): what differs between two versions of a file.

use crate::core::alignment::align;
use crate::core::luau::{Piece, pieces};
use crate::model::rules::{code_of, compiled};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

/// Which proof is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    /// Only names changed.
    SameNames,
    /// The Luau compiles to the same instructions.
    SameLogic,
    /// Only comments changed.
    SameCode,
}

impl Proof {
    /// Its name on the command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::SameNames => "same-names",
            Self::SameLogic => "same-logic",
            Self::SameCode => "same-code",
        }
    }

    /// Whether this proof reads the file `path`.
    #[must_use]
    pub fn reads(self, path: &str) -> bool {
        let extensions: &[&str] = match self {
            Self::SameNames => &["plm", "luau"],
            Self::SameLogic => &["luau"],
            Self::SameCode if path.starts_with("bin/") => return true,
            Self::SameCode => &["plm", "luau", "sh", "py", "fish"],
        };
        extensions.iter().any(|&extension| has_extension(path, extension))
    }
}

fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path).extension().is_some_and(|found| found == extension)
}

/// What a deviation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Two old names became one.
    Merged,
    /// One old name became several.
    Split,
    /// Something else differs.
    Different,
}

impl Genre {
    /// Its name in the output.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Merged => "merged",
            Self::Split => "split",
            Self::Different => "different",
        }
    }
}

/// One thing that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deviation {
    /// The file; empty for a deviation of the whole project.
    pub path: String,
    /// Line, when there is one.
    pub line: Option<usize>,
    /// What it is.
    pub genre: Genre,
    /// What differs.
    pub message: String,
    /// Whether it prevents the proof (a split, or names of compiled code, are only shown).
    pub fails: bool,
}

impl Deviation {
    /// A difference that prevents the proof.
    #[must_use]
    pub fn different(path: &str, line: Option<usize>, message: String) -> Self {
        Self { path: path.to_owned(), line, genre: Genre::Different, message, fails: true }
    }
}

/// The names admitted as merged (`file name # reason`), `*` admitting the differences of a file.
/// A line without a reason admits nothing.
#[must_use]
pub fn admitted_names(text: &str) -> BTreeSet<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (names, reason) = line.split_once('#')?;
            let mut words = names.split_whitespace();
            match (words.next(), words.next(), words.next()) {
                (Some(path), Some(name), None) if !reason.trim().is_empty() => Some((path.to_owned(), name.to_owned())),
                _ => None,
            }
        })
        .collect()
}

/// A line of code: its number and its words.
type Line<'text> = (usize, Vec<&'text str>);

static TOKEN: LazyLock<Regex> = LazyLock::new(|| compiled(r"[A-Za-z_]\w*|\d[\w.]*|\S"));
static DIRECTIVE: LazyLock<Regex> = LazyLock::new(|| compiled(r"pleamar-lint: *allow [\w-]+"));
static TRAILING: LazyLock<Regex> = LazyLock::new(|| compiled(r#"\s+# [^"'`]*$"#));

/// The pieces of a `.plm` text: its `//` comments and the rest.
fn scene_pieces(text: &str) -> impl Iterator<Item = (Piece, &str)> {
    text.split_inclusive('\n').flat_map(|whole| {
        let line = whole.strip_suffix('\n').unwrap_or(whole);
        let (_, end) = whole.split_at_checked(line.len()).unwrap_or((whole, ""));
        let (code, comment) = line.split_at_checked(code_of(line, Some("//")).len()).unwrap_or((line, ""));
        [(Piece::Code, code), (Piece::Comment, comment), (Piece::Code, end)]
            .into_iter()
            .filter(|(_, piece)| !piece.is_empty())
    })
}

fn source_pieces<'text>(path: &str, text: &'text str) -> Box<dyn Iterator<Item = (Piece, &'text str)> + 'text> {
    if has_extension(path, "plm") { Box::new(scene_pieces(text)) } else { Box::new(pieces(text)) }
}

/// The non-empty lines of `text` without its comments.
fn bare_lines(path: &str, text: &str) -> Vec<(usize, String)> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut number = 1;
    // A comment parts the words around it.
    let mut parted = false;
    for (kind, piece) in source_pieces(path, text) {
        if kind == Piece::Comment {
            number += piece.matches('\n').count();
            parted = true;
            continue;
        }
        for (index, part) in piece.split('\n').enumerate() {
            number += usize::from(index > 0);
            match lines.last_mut() {
                Some((last, line)) if *last == number => {
                    if parted {
                        line.push(' ');
                    }
                    line.push_str(part);
                }
                _ => lines.push((number, part.to_owned())),
            }
            parted = false;
        }
    }
    lines.retain(|(_, line)| !line.trim().is_empty());
    lines
}

/// Each line cut into words.
fn worded(lines: &[(usize, String)]) -> Vec<Line<'_>> {
    lines
        .iter()
        .map(|(number, line)| {
            let found = TOKEN.find_iter(line).map(|found| found.as_str());
            (*number, found.collect())
        })
        .collect()
}

fn is_word_name(token: &str) -> bool {
    token.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_')
}

/// `new name -> old name -> (line before, line after)` of each name of the unchanged lines.
type Pairs<'text> = BTreeMap<&'text str, BTreeMap<&'text str, Vec<(usize, usize)>>>;

/// What `--same-names` finds between two versions of the file `path`.
#[must_use]
pub fn same_names(path: &str, before: &str, after: &str, admitted: &BTreeSet<(String, String)>) -> Vec<Deviation> {
    let (old_lines, new_lines) = (bare_lines(path, before), bare_lines(path, after));
    let (pairs, changed) = paired_names(&worded(&old_lines), &worded(&new_lines));
    let admits = |name: &str| admitted.contains(&(path.to_owned(), name.to_owned()));
    let different = changed.filter(|_| !admits("*")).map(|changed| {
        let listed: Vec<&str> = changed.stretches.iter().take(12).map(String::as_str).collect();
        Deviation::different(path, changed.line, format!("lines {}", listed.join(" ")))
    });
    let merged = pairs.iter().filter(|(new_name, olds)| olds.len() > 1 && !admits(new_name));
    different
        .into_iter()
        .chain(merged.map(|(new_name, olds)| merged_names(path, new_name, olds)))
        .chain(split_names(path, &pairs))
        .collect()
}

/// The lines that differ by more than names.
struct Changed {
    /// First one in the new version, when there is one.
    line: Option<usize>,
    /// `line before->line after` of each stretch.
    stretches: Vec<String>,
}

/// The names of the lines that kept their shape, and the other lines.
fn paired_names<'text>(old: &[Line<'text>], new: &[Line<'text>]) -> (Pairs<'text>, Option<Changed>) {
    let mut pairs = Pairs::new();
    let mut changed: Option<Changed> = None;
    let shown = |line: Option<&Line<'_>>| line.map_or_else(|| "end".to_owned(), |(number, _)| number.to_string());
    for stretch in align(&shapes(old), &shapes(new)) {
        if !stretch.equal {
            let (left, right) = (old.get(stretch.first.start), new.get(stretch.second.start));
            let changed = changed.get_or_insert_with(|| Changed { line: None, stretches: Vec::new() });
            changed.line = changed.line.or_else(|| right.map(|(number, _)| *number));
            changed.stretches.push(format!("{}->{}", shown(left), shown(right)));
            continue;
        }
        let left = old.get(stretch.first).unwrap_or_default();
        let right = new.get(stretch.second).unwrap_or_default();
        for ((number, words), (other_number, others)) in left.iter().zip(right) {
            for (&word, &other) in words.iter().zip(others).filter(|(word, _)| is_word_name(word)) {
                pairs.entry(other).or_default().entry(word).or_default().push((*number, *other_number));
            }
        }
    }
    (pairs, changed)
}

/// Each line with its names replaced by the same letter.
fn shapes(lines: &[Line<'_>]) -> Vec<String> {
    lines
        .iter()
        .map(|(_, words)| words.iter().map(|&word| if is_word_name(word) { "N" } else { word }).collect())
        .collect()
}

/// The deviation of `new_name`, which several old names became.
fn merged_names(path: &str, new_name: &str, olds: &BTreeMap<&str, Vec<(usize, usize)>>) -> Deviation {
    let listed: Vec<String> = olds
        .iter()
        .map(|(old_name, lines)| {
            let numbers: Vec<String> = lines.iter().take(3).map(|(number, _)| number.to_string()).collect();
            format!("{old_name} (lines {})", numbers.join(","))
        })
        .collect();
    Deviation {
        path: path.to_owned(),
        line: olds.values().filter_map(|lines| lines.first()).map(|&(_, line)| line).min(),
        genre: Genre::Merged,
        message: format!("{new_name} <- {}", listed.join(", ")),
        fails: true,
    }
}

/// The deviations of the old names that became several: shown, without preventing the proof.
fn split_names(path: &str, pairs: &Pairs<'_>) -> Vec<Deviation> {
    let mut became: BTreeMap<&str, (BTreeSet<&str>, Option<usize>)> = BTreeMap::new();
    for (&new_name, olds) in pairs {
        for (&old_name, lines) in olds {
            let line = lines.first().map(|&(_, line)| line);
            became.entry(old_name).or_insert_with(|| (BTreeSet::new(), line)).0.insert(new_name);
        }
    }
    became
        .into_iter()
        .filter(|(_, (news, _))| news.len() > 1)
        .map(|(old_name, (news, line))| Deviation {
            path: path.to_owned(),
            line,
            genre: Genre::Split,
            message: format!("{old_name} -> {}", news.into_iter().collect::<Vec<_>>().join(", ")),
            fails: false,
        })
        .collect()
}

/// The lines that count in a `.plm` or `.luau` file: comments removed, directives kept, edges
/// trimmed outside long strings.
fn source_lines(path: &str, text: &str) -> Vec<(usize, String)> {
    let mut lines = Vec::new();
    let (mut current, mut start, mut number) = (String::new(), 1, 1);
    // Whether the line being read began inside a long string: its edges are then part of the text.
    let mut inside = false;
    let mut finish = |line: &mut String, start: usize, inside: bool, stays_inside: bool| {
        let mut kept = line.as_str();
        if !inside {
            kept = kept.trim_start();
        }
        if !stays_inside {
            kept = kept.trim_end();
        }
        if inside || stays_inside || !kept.is_empty() {
            lines.push((start, kept.to_owned()));
        }
        line.clear();
    };
    for (kind, piece) in source_pieces(path, text) {
        if kind == Piece::Comment {
            let directive = if piece.starts_with("//!") || piece.starts_with("--!") {
                piece.lines().next()
            } else {
                DIRECTIVE.find(piece).map(|found| found.as_str())
            };
            if !current.is_empty() && !current.ends_with(char::is_whitespace) {
                current.push(' ');
            }
            current.push_str(directive.unwrap_or_default());
            number += piece.matches('\n').count();
            if current.trim().is_empty() {
                start = number;
            }
            continue;
        }
        for (index, part) in piece.split('\n').enumerate() {
            if index > 0 {
                let long = kind == Piece::LongText;
                finish(&mut current, start, inside, long);
                number += 1;
                (start, inside) = (number, long);
            }
            current.push_str(part);
        }
    }
    finish(&mut current, start, inside, false);
    lines
}

/// The lines that count in a script: blank lines and comments removed, except the first line of
/// the interpreter, `shellcheck` and `pleamar-lint: allow` directives.
fn script_lines(text: &str) -> Vec<(usize, String)> {
    (1..)
        .zip(text.split('\n'))
        .filter_map(|(number, line)| {
            let comment = TRAILING.find(line);
            let kept = match comment {
                Some(found) if !found.as_str().contains("pleamar-lint: allow") => {
                    line.get(..found.start()).unwrap_or(line)
                }
                _ => line,
            }
            .trim();
            let counts = !kept.starts_with('#')
                || kept.starts_with("#!")
                || kept.contains("shellcheck")
                || kept.contains("pleamar-lint: allow");
            (!kept.is_empty() && counts).then(|| (number, kept.to_owned()))
        })
        .collect()
}

/// The first line of code that differs between two versions of the file `path`.
#[must_use]
pub fn same_code(path: &str, before: &str, after: &str) -> Option<Deviation> {
    let lines = |text| {
        if has_extension(path, "plm") || has_extension(path, "luau") {
            source_lines(path, text)
        } else {
            script_lines(text)
        }
    };
    let (old, new) = (lines(before), lines(after));
    let same = old.iter().zip(&new).take_while(|(left, right)| left.1 == right.1).count();
    let (left, right) = (old.get(same), new.get(same));
    let shown = |line: Option<&(usize, String)>| {
        line.map_or_else(|| "(end)".to_owned(), |(_, text)| text.chars().take(140).collect())
    };
    left.or(right)?;
    Some(Deviation::different(path, right.map(|&(number, _)| number), format!("{} -> {}", shown(left), shown(right))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_do_not_count_but_directives_and_long_texts_do() {
        assert_eq!(same_code("a.luau", "a = 1 -- old\n", "--[[ new\n]]\na = 1\n"), None);
        assert!(same_code("a.luau", "a = 1\n", "--!strict\na = 1\n").is_some());
        assert!(same_code("a.luau", "a = [[\n x]]\n", "a = [[\nx]]\n").is_some());
        assert!(same_code("a.sh", "a\n", "a  # pleamar-lint: allow x -- why\n").is_some());
        assert_eq!(same_code("a.sh", "a # old\n", "a # new\n"), None);
        assert_eq!(same_code("a.plm", "b: \"//\" // x\n", "b: \"//\"\n"), None);
        assert!(same_code("a.plm", "b: \"// x\"\n", "b: \"// y\"\n").is_some());
        assert!(same_code("a.plm", "b: 1\n", "//! strict\nb: 1\n").is_some());
    }

    #[test]
    fn the_line_shown_is_one_of_the_new_version() {
        let line = |before, after| same_code("a.luau", before, after).map(|found| found.line);
        assert_eq!(line("a = 1\n", "--[[ one\ntwo ]] a = 2\n"), Some(Some(2)));
        assert_eq!(line("a = 1\nb = 2\n", "a = 1\n"), Some(None));
    }

    #[test]
    fn a_name_admitted_needs_a_reason() {
        let admitted = admitted_names("a.luau x # why\na.luau y #\nb.luau z\n");
        assert_eq!(admitted.into_iter().collect::<Vec<_>>(), [("a.luau".to_owned(), "x".to_owned())]);
    }
}
