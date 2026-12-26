//! `whitespace`: no tab character and no trailing space on any line.
//!
//! In a `.luau` file, a tabulation inside a long text (`[[...]]`) is part of the value of the text,
//! such as a style sheet the program writes: it is no fault. A space or a tabulation that ends a line still is.
//!
//! Options: `tabs` (default false): tabulations are allowed, except at the end of a line.

use crate::core::path::extension;
use crate::model::facts::luau_text::lines_without_values;
use crate::model::finding::LineFinding;
use crate::model::fix::Fixer;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::source::{Source, numbered_lines};
use serde::Deserialize;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "whitespace";

/// Options of `whitespace`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WhitespaceOptions {
    /// Whether tabulations are allowed (default: no).
    #[serde(default)]
    pub tabs: bool,
}

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Whitespace {
    tabs: bool,
}

impl Configurable for Whitespace {
    type Options = WhitespaceOptions;

    fn configured(options: WhitespaceOptions) -> Result<Self, String> {
        Ok(Self { tabs: options.tabs })
    }
}

impl Rule for Whitespace {
    fn level(&self) -> Level {
        Level::Low
    }

    fn fixer(&self) -> Option<Fixer> {
        Some(Fixer::TrailingSpace)
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.faults(text, text)
    }

    fn check_source(&self, source: Source<'_>, _: &[Source<'_>]) -> Vec<LineFinding> {
        if extension(source.path) == Some("luau") {
            self.faults(source.text, &lines_without_values(source.text))
        } else {
            self.check(source.text)
        }
    }
}

impl Whitespace {
    /// Faults of `text`; its tabulations are looked for in `code`, which has the same lines.
    fn faults(self, text: &str, code: &str) -> Vec<LineFinding> {
        numbered_lines(text)
            .zip(numbered_lines(code))
            .filter_map(|((number, line), (_, code_line))| {
                let tab = !self.tabs && code_line.contains('\t');
                let trailing = line.ends_with(' ') || (!tab && line.ends_with('\t'));
                let message = match (tab, trailing) {
                    (true, true) => "tab character and trailing space: write spaces, and none at the end of the line",
                    (true, false) => "tab character: write spaces instead",
                    (false, true) if line.trim_end_matches(' ').ends_with('\t') => "trailing tab character: remove it",
                    (false, true) => "trailing space: remove it",
                    (false, false) => return None,
                };
                Some(LineFinding::new(number, message))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_and_trailing_space_are_found() {
        let findings = Whitespace::default().check("ok\n\tindented\nend \nboth\t \n");
        let lines: Vec<(usize, &str)> =
            findings.iter().map(|finding| (finding.line, finding.message.as_str())).collect();
        assert_eq!(
            lines,
            [
                (2, "tab character: write spaces instead"),
                (3, "trailing space: remove it"),
                (4, "tab character and trailing space: write spaces, and none at the end of the line")
            ]
        );
    }

    #[test]
    fn clean_text_is_silent() {
        assert_eq!(Whitespace::default().check("a\n  b\n\nc\n"), Vec::new());
    }
}
