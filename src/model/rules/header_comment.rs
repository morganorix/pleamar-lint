//! `header-comment`: a declaration (a component, a function) has a comment just above it, which
//! says what it is. Lines matching `skip` (blank lines, a `let`) may stand between the two.
//!
//! Options: `declaration`, `comment` and `message` (required), `skip`, `comment_token` (the sign
//! that starts a comment: with `--`, a block comment counts as a comment, and long strings and
//! comments are not read as code).

use crate::core::luau::{Piece, is_block_comment, pieces};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{ConfiguredPattern, LUAU_COMMENT, optional_comment, readable, required_message};
use crate::model::source::numbered_lines;
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;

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
    /// Token that starts a comment: with `--`, block comments and long strings are known.
    pub comment_token: Option<String>,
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
    /// Whether the files are Luau, with block comments and long strings.
    luau: bool,
}

impl Configurable for HeaderComment {
    type Options = HeaderOptions;

    fn configured(options: HeaderOptions) -> Result<Self, String> {
        let declaration = options.declaration.ok_or("option `declaration` is missing")?.0;
        let comment = options.comment.ok_or("option `comment` is missing")?.0;
        let message = required_message(options.message)?;
        let luau = optional_comment(options.comment_token, "comment_token")?.as_deref() == Some(LUAU_COMMENT);
        Ok(Self { declaration, comment, skip: options.skip.map(|skip| skip.0), message, luau })
    }
}

/// The lines of `text` that its block comments cover, then those that are neither a comment nor code:
/// the lines of its long strings, and of the block comments opened after code.
fn covered_lines(text: &str) -> (BTreeSet<usize>, BTreeSet<usize>) {
    let (mut comments, mut others) = (BTreeSet::new(), BTreeSet::new());
    let mut line = 1;
    let mut after_code = false;
    for (kind, piece) in pieces(text) {
        let last = line + piece.matches('\n').count();
        match kind {
            Piece::Comment if is_block_comment(piece) && !after_code => comments.extend(line..=last),
            Piece::Comment if is_block_comment(piece) => others.extend(line..=last),
            Piece::LongText => others.extend(line..=last),
            Piece::Comment | Piece::QuotedText | Piece::Code => {}
        }
        let end = piece.rsplit('\n').next().unwrap_or_default();
        after_code = (after_code && last == line) || (kind != Piece::Comment && !end.trim().is_empty());
        line = last;
    }
    (comments, others)
}

impl Rule for HeaderComment {
    fn level(&self) -> Level {
        Level::Low
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        let comment_token = self.luau.then_some(LUAU_COMMENT);
        let (comments, others) = if self.luau { covered_lines(text) } else { Default::default() };
        let read = readable(text, comment_token);
        let mut findings = Vec::new();
        let mut commented = false;
        for ((number, line), (_, code)) in numbered_lines(text).zip(numbered_lines(&read)) {
            let blank = code.trim().is_empty();
            if others.contains(&number) && blank {
                commented = false;
                continue;
            }
            if comments.contains(&number) {
                commented = true;
                if blank {
                    continue;
                }
            } else if self.comment.is_match(line) {
                commented = true;
                continue;
            }
            if self.skip.as_ref().is_some_and(|skip| skip.is_match(code)) {
                continue;
            }
            if self.declaration.is_match(code) && !commented {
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
