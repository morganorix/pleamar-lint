//! `whitespace`: no tab character and no trailing space on any line.
//!
//! Options: `tabs` (default false): tabulations are allowed, except at the end of a line.

use crate::model::finding::LineFinding;
use crate::model::fix::Fixer;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule, numbered_lines};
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
        numbered_lines(text)
            .filter_map(|(number, line)| {
                let tab = !self.tabs && line.contains('\t');
                let trailing = line.ends_with(' ') || (self.tabs && line.ends_with('\t'));
                let message = match (tab, trailing) {
                    (true, true) => "tab character and trailing space",
                    (true, false) => "tab character",
                    (false, true) if line.trim_end_matches(' ').ends_with('\t') => "trailing tab character",
                    (false, true) => "trailing space",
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
        assert_eq!(lines, [(2, "tab character"), (3, "trailing space"), (4, "tab character and trailing space")]);
    }

    #[test]
    fn clean_text_is_silent() {
        assert_eq!(Whitespace::default().check("a\n  b\n\nc\n"), Vec::new());
    }
}
