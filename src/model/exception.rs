//! Exceptions: `pleamar-lint: allow <rule> -- <reason>` in a comment of the faulty line or of
//! the line just above. A marker without a reason, or naming an unknown rule, is itself a
//! finding of the rule [`RULE`]; so is a marker that silences no fault.

use crate::core::path::extension;
use crate::model::finding::LineFinding;
use crate::model::source::numbered_lines;
use crate::model::syntax;
use std::collections::{BTreeMap, BTreeSet};

/// Text that starts an exception.
pub const MARKER: &str = "pleamar-lint: allow";

/// Name of the rule that reports malformed exceptions.
pub const RULE: &str = "exception";

/// Name that leaves a repeated sequence of calls as it is (`--structure`). It is no rule: no check
/// judges it, and no rule of a project may take it.
pub const REPEATED_SEQUENCE: &str = "repeated-sequence";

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

/// The comment that allows the rule `rule` on the next line, in a file commented with `comment`: its
/// reason is left to write.
#[must_use]
pub fn comment_allowing(comment: &str, rule: &str) -> String {
    format!("{comment} {MARKER} {rule} -- ")
}

/// Exceptions of one file: which rule each line allows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Exceptions {
    /// `(line of the marker, rule)`, with the reason.
    markers: BTreeMap<(usize, String), String>,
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
                Ok((rule, reason)) => {
                    exceptions.markers.insert((number, rule.to_owned()), reason.to_owned());
                }
                Err(message) => malformed.push(LineFinding::new(number, message)),
            }
        }
        (exceptions, malformed)
    }

    /// Whether `rule` is allowed on `line`.
    #[must_use]
    pub fn covers(&self, line: usize, rule: &str) -> bool {
        !self.markers_covering(line, rule).is_empty()
    }

    /// Lines of the markers that allow `rule` on `line`: that line and the one above.
    #[must_use]
    pub fn markers_covering(&self, line: usize, rule: &str) -> Vec<usize> {
        let above = line.saturating_sub(1);
        [line, above]
            .into_iter()
            .filter(|marker| *marker >= 1 && self.markers.contains_key(&(*marker, rule.to_owned())))
            .collect()
    }

    /// The reason of the marker of `rule` written on `line`.
    #[must_use]
    pub fn reason(&self, line: usize, rule: &str) -> Option<&str> {
        self.markers.get(&(line, rule.to_owned())).map(String::as_str)
    }

    /// Lines of the markers of `rule`.
    pub fn lines_of<'own>(&'own self, rule: &'own str) -> impl Iterator<Item = usize> + 'own {
        self.markers.keys().filter(move |marker| marker.1 == rule).map(|marker| marker.0)
    }

    /// Findings for the markers of the `judged` rules that are not in `used` (their lines): they
    /// silence no fault. A rule that did not judge the file proves nothing about its markers.
    #[must_use]
    pub fn unused(&self, used: &BTreeSet<(usize, String)>, judged: impl Fn(&str) -> bool) -> Vec<LineFinding> {
        self.markers
            .keys()
            .filter(|marker| judged(&marker.1) && !used.contains(*marker))
            .map(|(line, rule)| LineFinding::new(*line, format!("{UNUSED_START}{rule}{UNUSED_END}")))
            .collect()
    }
}

const UNUSED_START: &str = "exception for `";
const UNUSED_END: &str = "` silences no fault: remove it";

/// The rule whose exception the message of an [`RULE`] finding says useless.
#[must_use]
pub fn useless_rule(message: &str) -> Option<&str> {
    message.strip_prefix(UNUSED_START)?.strip_suffix(UNUSED_END)
}

/// The rule and the reason of the text following [`MARKER`], or why the marker is refused.
fn parse<'a>(text: &'a str, known_rules: &[&str]) -> Result<(&'a str, &'a str), String> {
    let text = text.trim_start();
    let rule = text.split_whitespace().next().unwrap_or_default();
    if rule.is_empty() || rule == "--" {
        return Err("exception without a rule name: write it, then ` -- ` and the reason".to_owned());
    }
    if ![REPEATED_SEQUENCE, syntax::RULE].contains(&rule) && !known_rules.contains(&rule) {
        return Err(format!("exception names unknown rule `{rule}`: correct the name, or remove the exception"));
    }
    let reason = text.get(rule.len()..).unwrap_or_default().trim_start().strip_prefix("--").map(str::trim);
    match reason {
        Some(reason) if !reason.is_empty() => Ok((rule, reason)),
        _ => Err(format!("exception for `{rule}` without a reason: write it after the name (`-- <reason>`)")),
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
    fn unused_markers_are_found_only_for_judged_rules() {
        let text = "# pleamar-lint: allow whitespace -- a\n# pleamar-lint: allow luau-global -- b\n";
        let (exceptions, _) = Exceptions::scan(text, "#", &KNOWN);
        let used = BTreeSet::from([(1, "whitespace".to_owned())]);
        assert_eq!(
            exceptions.unused(&used, |_| true),
            [LineFinding::new(2, "exception for `luau-global` silences no fault: remove it")]
        );
        assert_eq!(exceptions.unused(&used, |rule| rule == "whitespace"), Vec::new());
        assert_eq!(exceptions.markers_covering(3, "luau-global"), [2]);
        assert_eq!(exceptions.markers_covering(4, "luau-global"), Vec::<usize>::new());
        assert_eq!(exceptions.markers_covering(3, "whitespace"), Vec::<usize>::new());
        assert_eq!(exceptions.markers_covering(2, "whitespace"), [1]);
    }

    #[test]
    fn marker_without_reason_is_a_finding() {
        let (exceptions, malformed) = Exceptions::scan("x = 1 // pleamar-lint: allow whitespace\n", "//", &KNOWN);
        assert_eq!(
            malformed,
            [LineFinding::new(
                1,
                "exception for `whitespace` without a reason: write it after the name (`-- <reason>`)"
            )]
        );
        assert!(!exceptions.covers(1, "whitespace"));
        let (_, empty_reason) = Exceptions::scan("# pleamar-lint: allow whitespace --  \n", "#", &KNOWN);
        assert_eq!(empty_reason.len(), 1);
    }

    #[test]
    fn marker_with_unknown_rule_is_a_finding() {
        let (_, malformed) = Exceptions::scan("# pleamar-lint: allow tabs -- why\n", "#", &KNOWN);
        assert_eq!(
            malformed,
            [LineFinding::new(1, "exception names unknown rule `tabs`: correct the name, or remove the exception")]
        );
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
