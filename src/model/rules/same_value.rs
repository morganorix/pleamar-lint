//! `same-value`: one value written in several files (a size, a duration, a maximum) must be the
//! same everywhere, or one copy changed alone breaks the others.
//!
//! Options: `values` (required, two or more: `file`, a file pattern, and `pattern`, whose first
//! group is the value), `message` (required). The first value found by the first entry is the
//! one the others must equal. Comments follow the extension of each file, as exceptions do.

use crate::core::pattern::Pattern;
use crate::model::exception::comment_token_of;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{ConfiguredPattern, code_of, readable, required_message};
use crate::model::source::{Source, numbered_lines};
use regex::Regex;
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "same-value";

/// Options of `same-value`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SameValueOptions {
    /// Where each copy of the value is written.
    #[serde(default)]
    pub values: Vec<ValueSetting>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// One copy of the value: the files it is in, and the pattern that captures it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueSetting {
    /// Pattern of the files (`*`, `**`), relative to the project root.
    pub file: String,
    /// Pattern whose first group is the value.
    pub pattern: ConfiguredPattern,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct SameValue {
    values: Vec<(Pattern, Regex)>,
    message: String,
}

impl Configurable for SameValue {
    type Options = SameValueOptions;

    fn configured(options: SameValueOptions) -> Result<Self, String> {
        if options.values.len() < 2 {
            return Err("option `values` needs two entries or more".to_owned());
        }
        let mut values = Vec::new();
        for setting in options.values {
            if let Some(fault) = Pattern::fault(&setting.file) {
                return Err(format!("option `values`: file `{}`: {fault}", setting.file));
            }
            if setting.pattern.0.capture_names().count() < 2 {
                return Err(format!("option `values`: pattern `{}` needs a group: the value", setting.pattern.0));
            }
            values.push((Pattern::new(&setting.file), setting.pattern.0));
        }
        Ok(Self { values, message: required_message(options.message)? })
    }
}

/// A value found: index of its file, its line and its text.
type Found = (usize, usize, String);

impl SameValue {
    /// Every value the entry `file`, `pattern` finds in `files`; `None` when no file matches `file`.
    fn found_by(file: &Pattern, pattern: &Regex, files: &[Source<'_>]) -> Option<Vec<Found>> {
        let mut found = Vec::new();
        let mut any_file = false;
        for (index, source) in files.iter().enumerate().filter(|(_, source)| file.matches(source.path)) {
            any_file = true;
            let comment = comment_token_of(source.path, source.text);
            let read = readable(source.text, comment);
            for (number, line) in numbered_lines(&read) {
                let values = pattern.captures_iter(code_of(line, comment)).filter_map(|captures| captures.get(1));
                found.extend(values.map(|value| (index, number, value.as_str().to_owned())));
            }
        }
        any_file.then_some(found)
    }
}

impl Rule for SameValue {
    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _text: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        let mut findings = Vec::new();
        let mut reference: Option<Found> = None;
        for (file, pattern) in &self.values {
            let Some(found) = Self::found_by(file, pattern, files) else {
                // Files are given only when one of them is in the scope: the first one carries it.
                if !files.is_empty() {
                    let message =
                        format!("{}: no file `{}`: correct its name in the configuration", self.message, file.as_str());
                    findings.push((0, LineFinding::new(1, message)));
                }
                continue;
            };
            if found.is_empty() {
                let index = files.iter().position(|source| file.matches(source.path)).unwrap_or_default();
                findings.push((
                    index,
                    LineFinding::new(
                        1,
                        format!(
                            "{}: no value matches `{pattern}`: \
 correct the value here, or the pattern in the configuration",
                            self.message
                        ),
                    ),
                ));
            }
            for (index, line, value) in found {
                match &reference {
                    None => reference = Some((index, line, value)),
                    Some((first_index, first_line, first)) if *first != value => {
                        let path = files.get(*first_index).map_or("", |source| source.path);
                        let message = format!(
                            "{}: `{value}`, but `{first}` at {path}:{first_line}: write the same value in both",
                            self.message
                        );
                        findings.push((index, LineFinding::new(line, message)));
                    }
                    Some(_) => {}
                }
            }
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(settings: &str) -> Result<SameValue, String> {
        SameValue::configured(toml::from_str(settings).unwrap())
    }

    #[test]
    fn one_entry_or_a_pattern_without_group_is_refused() {
        let one = "message = 'm'\nvalues = [{ file = 'a', pattern = 'x(1)' }]\n";
        assert_eq!(rule(one).err().unwrap(), "option `values` needs two entries or more");
        let no_group = "message = 'm'\nvalues = [{ file = 'a', pattern = 'x' }, { file = 'b', pattern = 'y(1)' }]\n";
        assert!(rule(no_group).err().unwrap().contains("needs a group"));
    }

    #[test]
    fn missing_value_is_found_on_the_first_line_of_its_file() {
        let same =
            rule("message = 'm'\nvalues = [{ file = 'a', pattern = 'x(1)' }, { file = 'b', pattern = 'y(1)' }]\n")
                .unwrap();
        let files = [Source { path: "a", text: "x1\n" }, Source { path: "b", text: "z\n" }];
        let found: Vec<(usize, usize)> =
            same.check_files(&files).into_iter().map(|(index, finding)| (index, finding.line)).collect();
        assert_eq!(found, [(1, 1)]);
    }
}
