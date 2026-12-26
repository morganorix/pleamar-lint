//! `forbidden-pattern`: a pattern that must not appear in the files of the rule. "Only in these
//! files" is the same rule, with the allowed files in `exclude`; so is a layer that must not
//! `require` another one.
//!
//! Options: `pattern` (required), `message` (required), `unless` (a line matching it is
//! correct), `comment` (text from it to the end of the line is ignored).

use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{ConfiguredPattern, code_of, optional_comment, readable, required_message};
use crate::model::source::numbered_lines;
use regex::Regex;
use serde::Deserialize;

/// Name of the kind of rule.
pub const NAME: &str = "forbidden-pattern";

/// Options of `forbidden-pattern`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForbiddenOptions {
    /// The forbidden pattern.
    pub pattern: Option<ConfiguredPattern>,
    /// A line matching this pattern is correct.
    pub unless: Option<ConfiguredPattern>,
    /// Token that starts a comment: the rest of the line is ignored.
    pub comment: Option<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct ForbiddenPattern {
    pattern: Regex,
    unless: Option<Regex>,
    comment: Option<String>,
    message: String,
}

impl Configurable for ForbiddenPattern {
    type Options = ForbiddenOptions;

    fn configured(options: ForbiddenOptions) -> Result<Self, String> {
        let pattern = options.pattern.ok_or("option `pattern` is missing")?.0;
        let message = required_message(options.message)?;
        Ok(Self {
            pattern,
            unless: options.unless.map(|unless| unless.0),
            comment: optional_comment(options.comment, "comment")?,
            message,
        })
    }
}

impl Rule for ForbiddenPattern {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        numbered_lines(&readable(text, self.comment.as_deref()))
            .filter_map(|(number, line)| {
                let code = code_of(line, self.comment.as_deref());
                let found = self.pattern.find(code)?;
                if self.unless.as_ref().is_some_and(|unless| unless.is_match(code)) {
                    return None;
                }
                Some(LineFinding::new(number, format!("{}: `{}`", self.message, found.as_str().trim())))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(settings: &str) -> ForbiddenPattern {
        ForbiddenPattern::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    fn lines(rule: &ForbiddenPattern, text: &str) -> Vec<(usize, String)> {
        rule.check(text).into_iter().map(|finding| (finding.line, finding.message)).collect()
    }

    #[test]
    fn pattern_is_found_with_the_message() {
        let colors = rule("pattern = '#[0-9a-fA-F]{3,8}\\b'\nmessage = 'color outside the tokens'\n");
        assert_eq!(
            lines(&colors, "a\nbox { color: #ff0000 }\n"),
            [(2, "color outside the tokens: `#ff0000`".to_owned())]
        );
    }

    #[test]
    fn comment_and_unless_lines_are_silent() {
        let font = rule(
            "pattern = 'family:'\nunless = 'family: Theme\\.font\\b'\ncomment = '//'\nmessage = 'font outside the theme'\n",
        );
        assert_eq!(lines(&font, "family: Theme.font\n// family: Sans\nsize: 2\n"), []);
        assert_eq!(lines(&font, "family: Sans // family: Theme.font\n").len(), 1);
    }

    #[test]
    fn missing_pattern_or_message_is_refused() {
        assert!(ForbiddenPattern::configured(toml::from_str("message = 'x'").unwrap()).is_err());
        assert!(ForbiddenPattern::configured(toml::from_str("pattern = 'x'").unwrap()).is_err());
    }
}
