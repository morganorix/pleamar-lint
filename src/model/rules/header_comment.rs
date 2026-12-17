//! `header-comment`: a declaration (a component, a function) has a comment just above it, which
//! says what it is. Lines matching `skip` (blank lines, a `let`) may stand between the two.
//!
//! Options: `declaration`, `comment` and `message` (required), `skip`.

use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, numbered_lines};
use crate::model::rules::{ConfiguredPattern, required_message};
use regex::Regex;
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "header-comment";

/// Options of `header-comment`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeaderOptions {
    /// Pattern of a declaration line.
    pub declaration: Option<ConfiguredPattern>,
    /// Pattern of a comment line.
    pub comment: Option<ConfiguredPattern>,
    /// Pattern of a line that may stand between the comment and the declaration.
    pub skip: Option<ConfiguredPattern>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct HeaderComment {
    declaration: Regex,
    comment: Regex,
    skip: Option<Regex>,
    message: String,
}

impl Configurable for HeaderComment {
    type Options = HeaderOptions;

    fn configured(options: HeaderOptions) -> Result<Self, String> {
        let declaration = options.declaration.ok_or("option `declaration` is missing")?.0;
        let comment = options.comment.ok_or("option `comment` is missing")?.0;
        let message = required_message(options.message)?;
        Ok(Self { declaration, comment, skip: options.skip.map(|skip| skip.0), message })
    }
}

impl Rule for HeaderComment {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        let mut commented = false;
        for (number, line) in numbered_lines(text) {
            if self.comment.is_match(line) {
                commented = true;
                continue;
            }
            if self.skip.as_ref().is_some_and(|skip| skip.is_match(line)) {
                continue;
            }
            if self.declaration.is_match(line) && !commented {
                findings.push(LineFinding::new(number, self.message.clone()));
            }
            commented = false;
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> HeaderComment {
        let settings = "declaration = '^\\s*component '\ncomment = '^\\s*// '\nskip = '^\\s*(let |$)'\nmessage = 'component without a header comment'\n";
        HeaderComment::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    #[test]
    fn declaration_without_comment_is_found() {
        let text = "// Button.\ncomponent Button() {}\nbox {}\ncomponent Bare() {}\n\ncomponent Other() {}\n";
        let lines: Vec<usize> = rule().check(text).into_iter().map(|finding| finding.line).collect();
        assert_eq!(lines, [4, 6]);
    }

    #[test]
    fn comment_above_with_blank_or_let_between_is_silent() {
        let text = "// Button.\n// Second line.\nlet W = 2\n\ncomponent Button() {}\n";
        assert_eq!(rule().check(text), []);
    }
}
