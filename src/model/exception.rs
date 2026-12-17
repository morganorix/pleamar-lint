//! Exceptions: `pleamar-lint: allow <rule> -- <reason>` in a comment of the faulty line or of
//! the line just above. A marker without a reason, or naming an unknown rule, is itself a
//! finding of the rule [`RULE`].

use crate::core::path::extension;
use crate::model::finding::LineFinding;
use crate::model::rule::numbered_lines;
use std::collections::BTreeSet;

/// Text that starts an exception.
pub const MARKER: &str = "pleamar-lint: allow";

/// Name of the rule that reports malformed exceptions.
pub const RULE: &str = "exception";

/// Token that starts a comment in the file `relative_path`, from its extension.
#[must_use]
pub fn comment_token(relative_path: &str) -> Option<&'static str> {
    match extension(relative_path)? {
        "plm" => Some("//"),
        "luau" => Some("--"),
        "sh" => Some("#"),
        _ => None,
    }
}

/// Like [`comment_token`]; a file without a known extension whose text starts with `#!` is a
/// script, commented with `#`.
#[must_use]
pub fn comment_token_of(relative_path: &str, text: &str) -> Option<&'static str> {
    comment_token(relative_path).or_else(|| text.starts_with("#!").then_some("#"))
}

/// Exceptions of one file: which rule each line allows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exceptions {
    allowed: BTreeSet<(usize, String)>,
}

impl Exceptions {
    /// Reads the markers of `text`, whose comments start with `comment`. Returns the exceptions
    /// and a finding for each malformed marker. `known_rules` are the names a marker may give.
    #[must_use]
    pub fn scan(text: &str, comment: &str, known_rules: &[&str]) -> (Self, Vec<LineFinding>) {
        let mut exceptions = Self::default();
        let mut malformed = Vec::new();
        for (number, line) in numbered_lines(text) {
            let Some(after_comment) = line.find(comment).and_then(|start| line.get(start + comment.len()..)) else {
                continue;
            };
            let Some(after_marker) =
                after_comment.find(MARKER).and_then(|start| after_comment.get(start + MARKER.len()..))
            else {
                continue;
            };
            match parse(after_marker, known_rules) {
                Ok(rule) => {
                    exceptions.allowed.insert((number, rule.to_owned()));
                    exceptions.allowed.insert((number + 1, rule.to_owned()));
                }
                Err(message) => malformed.push(LineFinding::new(number, message)),
            }
        }
        (exceptions, malformed)
    }

    /// Whether `rule` is allowed on `line`.
    #[must_use]
    pub fn covers(&self, line: usize, rule: &str) -> bool {
        self.allowed.contains(&(line, rule.to_owned()))
    }
}

/// The rule named by the text following [`MARKER`], or why the marker is refused.
fn parse<'a>(text: &'a str, known_rules: &[&str]) -> Result<&'a str, String> {
    let text = text.trim_start();
    let rule = text.split_whitespace().next().unwrap_or_default();
    if rule.is_empty() || rule == "--" {
        return Err("exception without a rule name".to_owned());
    }
    if !known_rules.contains(&rule) {
        return Err(format!("exception names unknown rule `{rule}`"));
    }
    let reason = text.get(rule.len()..).unwrap_or_default().trim_start().strip_prefix("--").map(str::trim);
    match reason {
        Some(reason) if !reason.is_empty() => Ok(rule),
        _ => Err(format!("exception for `{rule}` without a reason (`-- <reason>`)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: [&str; 2] = ["whitespace", "luau-global"];

    #[test]
    fn marker_covers_its_line_and_the_next() {
        let text = "a\n-- pleamar-lint: allow luau-global -- engine global\nb\nc\n";
        let (exceptions, malformed) = Exceptions::scan(text, "--", &KNOWN);
        assert_eq!(malformed, Vec::new());
        assert!(exceptions.covers(2, "luau-global"));
        assert!(exceptions.covers(3, "luau-global"));
        assert!(!exceptions.covers(4, "luau-global"));
        assert!(!exceptions.covers(3, "whitespace"));
    }

    #[test]
    fn marker_without_reason_is_a_finding() {
        let (exceptions, malformed) = Exceptions::scan("x = 1 // pleamar-lint: allow whitespace\n", "//", &KNOWN);
        assert_eq!(malformed, [LineFinding::new(1, "exception for `whitespace` without a reason (`-- <reason>`)")]);
        assert!(!exceptions.covers(1, "whitespace"));
        let (_, empty_reason) = Exceptions::scan("# pleamar-lint: allow whitespace --  \n", "#", &KNOWN);
        assert_eq!(empty_reason.len(), 1);
    }

    #[test]
    fn marker_with_unknown_rule_is_a_finding() {
        let (_, malformed) = Exceptions::scan("# pleamar-lint: allow tabs -- why\n", "#", &KNOWN);
        assert_eq!(malformed, [LineFinding::new(1, "exception names unknown rule `tabs`")]);
    }

    #[test]
    fn marker_outside_a_comment_is_ignored() {
        let (exceptions, malformed) = Exceptions::scan("text \"pleamar-lint: allow tabs\"\n", "//", &KNOWN);
        assert_eq!(malformed, Vec::new());
        assert_eq!(exceptions, Exceptions::default());
    }

    #[test]
    fn comment_token_follows_the_extension() {
        assert_eq!(comment_token("src/a.plm"), Some("//"));
        assert_eq!(comment_token("menu.luau"), Some("--"));
        assert_eq!(comment_token("bin/run.sh"), Some("#"));
        assert_eq!(comment_token("README.md"), None);
    }
}
