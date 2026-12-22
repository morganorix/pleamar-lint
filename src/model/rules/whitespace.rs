//! `whitespace`: no tab character and no trailing space on any line.

use crate::model::configuration::NoOptions;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule, numbered_lines};

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "whitespace";

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct Whitespace;

impl Configurable for Whitespace {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for Whitespace {
    fn level(&self) -> Level {
        Level::Low
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        numbered_lines(text)
            .filter_map(|(number, line)| {
                let message = match (line.contains('\t'), line.ends_with(' ')) {
                    (true, true) => "tab character and trailing space",
                    (true, false) => "tab character",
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
        let findings = Whitespace.check("ok\n\tindented\nend \nboth\t \n");
        let lines: Vec<(usize, &str)> =
            findings.iter().map(|finding| (finding.line, finding.message.as_str())).collect();
        assert_eq!(lines, [(2, "tab character"), (3, "trailing space"), (4, "tab character and trailing space")]);
    }

    #[test]
    fn clean_text_is_silent() {
        assert_eq!(Whitespace.check("a\n  b\n\nc\n"), Vec::new());
    }
}
