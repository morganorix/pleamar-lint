//! `abbreviation`: a declared name is made of whole words. A word of the list (`btn`, `cfg`, `idx`...,
//! and the `words` of the configuration) is a finding with the name proposed; a word shorter than
//! `minimum_length` is a finding without proposal. Nothing is guessed: a name whose words are all fine is silent.
//!
//! Options: `declaration` (required; its first group is the name), `words` (table abbreviation → whole
//! word, added to the list of the program), `minimum_length` (default 3), `allowed` (names, segments
//! of a dotted name or words that are always correct), `comment` (text from it to the end of the line is
//! ignored), `message` (required). A name is cut into words at `_`, capitals and digits; digits are not words.

use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, numbered_lines};
use crate::model::rules::identifier::{Fault, is_identifier, message_of, segments, split_underscores, tokens};
use crate::model::rules::{ConfiguredPattern, code_of, optional_comment, required_message};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Name of the kind of rule.
pub const NAME: &str = "abbreviation";

/// Abbreviations that mean one thing only, with their whole word.
const KNOWN: &[(&str, &str)] = &[
    ("attr", "attribute"),
    ("attrs", "attributes"),
    ("bg", "background"),
    ("btn", "button"),
    ("btns", "buttons"),
    ("buf", "buffer"),
    ("cfg", "configuration"),
    ("cmd", "command"),
    ("cmds", "commands"),
    ("cnt", "count"),
    ("conf", "configuration"),
    ("conn", "connection"),
    ("ctx", "context"),
    ("cur", "current"),
    ("desc", "description"),
    ("dir", "directory"),
    ("dirs", "directories"),
    ("dst", "destination"),
    ("fg", "foreground"),
    ("hist", "history"),
    ("idx", "index"),
    ("iface", "interface"),
    ("img", "image"),
    ("imgs", "images"),
    ("lang", "language"),
    ("msg", "message"),
    ("msgs", "messages"),
    ("nb", "number"),
    ("num", "number"),
    ("obj", "object"),
    ("param", "parameter"),
    ("params", "parameters"),
    ("pct", "percent"),
    ("pg", "page"),
    ("pos", "position"),
    ("pref", "preference"),
    ("prefs", "preferences"),
    ("prev", "previous"),
    ("ptr", "pointer"),
    ("req", "request"),
    ("src", "source"),
    ("tmp", "temporary"),
    ("val", "value"),
    ("vals", "values"),
];

/// Options of `abbreviation`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbbreviationOptions {
    /// Pattern of a declaration; its first group is the name.
    pub declaration: Option<ConfiguredPattern>,
    /// Abbreviation → whole word, added to the list of the program.
    #[serde(default)]
    pub words: BTreeMap<String, String>,
    /// Length under which a word is an abbreviation (default 3).
    pub minimum_length: Option<usize>,
    /// Names, segments and words that are always correct.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// Token that starts a comment: the rest of the line is ignored.
    pub comment: Option<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct Abbreviation {
    declaration: Regex,
    words: BTreeMap<String, String>,
    minimum_length: usize,
    allowed: Vec<String>,
    comment: Option<String>,
    message: String,
}

impl Abbreviation {
    /// `word` of the list written like `original` (`Cfg` → `Configuration`, `CFG` → `CONFIGURATION`).
    fn whole(&self, word: &str, original: &str) -> Option<String> {
        let whole = self.words.get(&word.to_ascii_lowercase())?;
        let capital = original.starts_with(|first: char| first.is_ascii_uppercase());
        if capital && original.len() > 1 && original.chars().all(|letter| letter.is_ascii_uppercase()) {
            return Some(whole.to_ascii_uppercase());
        }
        let mut letters = whole.chars();
        match letters.next() {
            Some(first) if capital => Some(first.to_ascii_uppercase().to_string() + letters.as_str()),
            _ => Some(whole.clone()),
        }
    }

    /// The finding for `name`: its text, with the whole name when every abbreviation of it is on the list.
    fn fault(&self, name: &str) -> Option<Fault> {
        let mut proposed = String::new();
        let mut wrong = false;
        let mut sure = true;
        for (offset, segment) in segments(name) {
            if offset > 0 {
                proposed.push('.');
            }
            if !is_identifier(segment) || self.allowed.iter().any(|allowed| allowed == name || allowed == segment) {
                proposed.push_str(segment);
                continue;
            }
            let (underscores, core) = split_underscores(segment);
            proposed.push_str(underscores);
            let mut kept = 0;
            for (start, end) in tokens(core) {
                let Some(word) = core.get(start..end) else { continue };
                proposed.push_str(core.get(kept..start).unwrap_or_default());
                kept = end;
                let digits = word.chars().all(|letter| letter.is_ascii_digit());
                if digits || self.allowed.iter().any(|allowed| allowed.eq_ignore_ascii_case(word)) {
                    proposed.push_str(word);
                } else if let Some(whole) = self.whole(word, word) {
                    wrong = true;
                    proposed.push_str(&whole);
                } else if word.chars().count() < self.minimum_length {
                    wrong = true;
                    sure = false;
                    proposed.push_str(word);
                } else {
                    proposed.push_str(word);
                }
            }
            proposed.push_str(core.get(kept..).unwrap_or_default());
        }
        wrong.then(|| Fault { proposed: sure.then_some(proposed) })
    }
}

impl Configurable for Abbreviation {
    type Options = AbbreviationOptions;

    fn configured(options: AbbreviationOptions) -> Result<Self, String> {
        let declaration = options.declaration.ok_or("option `declaration` is missing")?.0;
        if declaration.capture_names().count() < 2 {
            return Err("option `declaration` needs a group: the name".to_owned());
        }
        let mut words: BTreeMap<String, String> =
            KNOWN.iter().map(|&(short, whole)| (short.to_owned(), whole.to_owned())).collect();
        for (short, whole) in options.words {
            let well_formed = |text: &str| !text.is_empty() && text.chars().all(|letter| letter.is_ascii_lowercase());
            if !well_formed(&short) || !well_formed(&whole) {
                return Err(format!("option `words`: `{short}` and its word are lower-case letters"));
            }
            words.insert(short, whole);
        }
        Ok(Self {
            declaration,
            words,
            minimum_length: options.minimum_length.unwrap_or(3),
            allowed: options.allowed,
            comment: optional_comment(options.comment, "comment")?,
            message: required_message(options.message)?,
        })
    }
}

impl Rule for Abbreviation {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        for (number, line) in numbered_lines(text) {
            let code = code_of(line, self.comment.as_deref());
            for name in self.declaration.captures_iter(code).filter_map(|found| found.get(1)).map(|name| name.as_str())
            {
                if let Some(fault) = self.fault(name) {
                    findings.push(LineFinding::new(number, message_of(&self.message, name, fault.proposed.as_deref())));
                }
            }
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LETS: &str =
        "declaration = '^\\s*let\\s+([A-Za-z_][A-Za-z0-9_.]*)'\ncomment = '//'\nmessage = 'abbreviation'\n";

    fn rule(extra: &str) -> Abbreviation {
        Abbreviation::configured(toml::from_str(&format!("{LETS}{extra}")).unwrap()).unwrap()
    }

    fn messages(rule: &Abbreviation, text: &str) -> Vec<(usize, String)> {
        rule.check(text).into_iter().map(|finding| (finding.line, finding.message)).collect()
    }

    #[test]
    fn listed_words_are_found_with_the_whole_name_proposed() {
        let found = messages(&rule(""), "let btn_width = 1\nlet cfgValue = 1\nlet panel.bg2 = 1\nlet CFG_MAX = 1\n");
        assert_eq!(
            found,
            [
                (1, "abbreviation: `btn_width` (proposed `button_width`)".to_owned()),
                (2, "abbreviation: `cfgValue` (proposed `configurationValue`)".to_owned()),
                (3, "abbreviation: `panel.bg2` (proposed `panel.background2`)".to_owned()),
                (4, "abbreviation: `CFG_MAX` (proposed `CONFIGURATION_MAX`)".to_owned()),
            ]
        );
    }

    #[test]
    fn short_word_is_found_without_proposal() {
        let found = messages(&rule(""), "let fs_xl = 1\nlet msg_xs = 1\n");
        assert_eq!(found, [(1, "abbreviation: `fs_xl`".to_owned()), (2, "abbreviation: `msg_xs`".to_owned())]);
    }

    #[test]
    fn whole_words_commented_and_allowed_names_are_silent() {
        let allowed = rule("allowed = ['x', 'id']\n");
        assert_eq!(
            messages(
                &allowed,
                "let button_width = 1\nlet panel_x = 1\nlet id = 1\n// let btn = 1\nlet _hidden = 1\nlet panel.3 = 1\n"
            ),
            []
        );
    }

    #[test]
    fn configured_words_and_minimum_length_apply() {
        let own = rule("minimum_length = 2\n[words]\nwin = 'window'\n");
        let found = messages(&own, "let win_size = 1\nlet ab = 1\nlet a = 1\n");
        assert_eq!(
            found,
            [(1, "abbreviation: `win_size` (proposed `window_size`)".to_owned()), (3, "abbreviation: `a`".to_owned())]
        );
    }

    #[test]
    fn wrong_options_are_refused() {
        let refuse = |settings: &str| Abbreviation::configured(toml::from_str(settings).unwrap()).is_err();
        assert!(refuse("declaration = '(x)'\n"));
        assert!(refuse("declaration = 'x'\nmessage = 'm'\n"));
        assert!(refuse("declaration = '(x)'\nmessage = 'm'\n[words]\nWin = 'window'\n"));
    }
}
