//! `duplicate`: the same text found in `minimum_files` files or more (a local function defined in two
//! files, an instruction copied into three controllers): it is to be shared, not copied.
//!
//! Options: `pattern` (required; its first group, or the whole match, is the compared text),
//! `message` (required), `minimum_files` (default 2), `mask_strings` (quoted texts read as `S`
//! before matching), `comment` (text from it to the end of the line is ignored).

use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{ConfiguredPattern, QUOTED, code_of, optional_comment, readable, required_message};
use crate::model::source::{Source, numbered_lines};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Name of the kind of rule.
pub const NAME: &str = "duplicate";

/// How many files hold a match before it is told, by default.
pub(in crate::model) const DEFAULT_MINIMUM_FILES: usize = 2;

/// Options of `duplicate`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DuplicateOptions {
    /// Pattern of the compared text, matched on each line.
    pub pattern: Option<ConfiguredPattern>,
    /// Number of files from which the same text is a finding (default 2).
    pub minimum_files: Option<usize>,
    /// Whether quoted texts are read as `S`.
    #[serde(default)]
    pub mask_strings: bool,
    /// Token that starts a comment: the rest of the line is ignored.
    pub comment: Option<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct Duplicate {
    pattern: Regex,
    minimum_files: usize,
    mask_strings: bool,
    comment: Option<String>,
    message: String,
}

impl Duplicate {
    /// Each compared text of `text` with the first line it is on.
    fn texts(&self, text: &str) -> BTreeMap<String, usize> {
        let mut found = BTreeMap::new();
        for (number, line) in numbered_lines(&readable(text, self.comment.as_deref())) {
            let code = code_of(line, self.comment.as_deref());
            let code = if self.mask_strings { QUOTED.replace_all(code, "S") } else { code.into() };
            for captures in self.pattern.captures_iter(&code) {
                if let Some(matched) = captures.get(1).or_else(|| captures.get(0)) {
                    found.entry(matched.as_str().to_owned()).or_insert(number);
                }
            }
        }
        found
    }
}

impl Configurable for Duplicate {
    type Options = DuplicateOptions;

    fn configured(options: DuplicateOptions) -> Result<Self, String> {
        let pattern = options.pattern.ok_or("option `pattern` is missing")?.0;
        let message = required_message(options.message)?;
        let minimum_files = options.minimum_files.unwrap_or(DEFAULT_MINIMUM_FILES);
        if minimum_files < 2 {
            return Err("option `minimum_files` must be 2 or more".to_owned());
        }
        Ok(Self {
            pattern,
            minimum_files,
            mask_strings: options.mask_strings,
            comment: optional_comment(options.comment, "comment")?,
            message,
        })
    }
}

impl Rule for Duplicate {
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
        let mut places: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        for (index, source) in files.iter().enumerate() {
            for (text, line) in self.texts(source.text) {
                places.entry(text).or_default().push((index, line));
            }
        }
        places
            .into_iter()
            .filter(|(_, found)| found.len() >= self.minimum_files)
            .flat_map(|(text, found)| {
                let count = found.len();
                let message = format!("{}: `{text}` (in {count} files)", self.message);
                found.into_iter().map(move |(index, line)| (index, LineFinding::new(line, message.clone())))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(settings: &str) -> Duplicate {
        Duplicate::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    fn found(rule: &Duplicate, texts: &[&str]) -> Vec<(usize, usize)> {
        let paths = ["a.luau", "b.luau", "c.luau"];
        let files: Vec<Source<'_>> = texts.iter().zip(paths).map(|(&text, path)| Source { path, text }).collect();
        rule.check_files(&files).into_iter().map(|(index, finding)| (index, finding.line)).collect()
    }

    const FUNCTIONS: &str = "pattern = '^local function ([A-Za-z_][A-Za-z0-9_]*)'\ncomment = '--'\nmessage = 'local function defined in several files'\n";

    #[test]
    fn same_function_in_two_files_is_found_in_each() {
        let found = found(&rule(FUNCTIONS), &["local function quality() end\n", "x()\nlocal function quality()\n"]);
        assert_eq!(found, [(0, 1), (1, 2)]);
    }

    #[test]
    fn different_or_commented_functions_are_silent() {
        assert_eq!(
            found(&rule(FUNCTIONS), &["local function one()\n", "-- local function one()\nlocal function two()\n"]),
            []
        );
    }

    #[test]
    fn copied_line_counts_from_minimum_files_with_masked_strings() {
        let copied = rule(
            "pattern = '^\\s*(\\S.{38,}\\S)\\s*$'\nminimum_files = 3\nmask_strings = true\ncomment = '--'\nmessage = 'copied'\n",
        );
        let line = |word: &str| {
            format!("    self:notify(\"service\", self:tr(\"{word}\"), self:tr(\"y\"), \"warn\", \"z\")\n")
        };
        let (one, two, three) = (line("a"), line("b"), line("c"));
        assert_eq!(found(&copied, &[&one, &two]), []);
        assert_eq!(found(&copied, &[&one, &two, &three]), [(0, 1), (1, 1), (2, 1)]);
    }

    #[test]
    fn minimum_files_below_two_is_refused() {
        assert!(
            Duplicate::configured(toml::from_str("pattern = 'x'\nmessage = 'x'\nminimum_files = 1\n").unwrap())
                .is_err()
        );
    }
}
