//! `comment-language`: a comment that is not in English. Words that only another language uses
//! (function words of French, Spanish and German) betray it: two different ones in one comment
//! are a fault. Accented letters alone are not (proper names).
//!
//! Options: `comment` (required: the token that starts a comment), `words` (more words that
//! betray another language, added to the short list of the program) and `message`.

use crate::core::luau::without_strings;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule, numbered_lines};
use crate::model::rules::{LUAU_COMMENT, optional_comment, split_comment};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeSet;

/// Name of the kind of rule.
pub const NAME: &str = "comment-language";

/// What the finding says when the configuration gives no `message`.
const DEFAULT_MESSAGE: &str = "comment is not in English";

/// Function words of French, Spanish and German that are no English word.
const FOREIGN_WORDS: &[&str] = &[
    "aux", "avec", "cette", "dans", "des", "est", "les", "mais", "nous", "pour", "qui", "sont", "une", "vous", "del",
    "los", "las", "para", "pero", "como", "este", "esta", "una", "por", "der", "das", "und", "ist", "nicht", "eine",
    "mit", "von", "auf", "wird", "sind", "auch", "oder",
];

/// Options of `comment-language`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentLanguageOptions {
    /// Token that starts a comment: what follows, to the end of the line, is the comment.
    pub comment: Option<String>,
    /// More words that betray another language.
    #[serde(default)]
    pub words: Vec<String>,
    /// What the finding says.
    #[serde(default)]
    pub message: String,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct CommentLanguage {
    comment: String,
    words: BTreeSet<String>,
    message: String,
}

impl Configurable for CommentLanguage {
    type Options = CommentLanguageOptions;

    fn configured(options: CommentLanguageOptions) -> Result<Self, String> {
        let comment = optional_comment(options.comment, "comment")?.ok_or("option `comment` is missing")?;
        let words = FOREIGN_WORDS
            .iter()
            .map(|word| (*word).to_owned())
            .chain(options.words.iter().map(|word| word.to_lowercase()))
            .collect();
        let message = if options.message.is_empty() { DEFAULT_MESSAGE.to_owned() } else { options.message };
        Ok(Self { comment, words, message })
    }
}

impl Rule for CommentLanguage {
    fn level(&self) -> Level {
        Level::Low
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        let luau = self.comment == LUAU_COMMENT;
        let read = if luau { Cow::Owned(without_strings(text)) } else { Cow::Borrowed(text) };
        let mut findings = Vec::new();
        for (number, line) in numbered_lines(&read) {
            let Some((_, comment)) = split_comment(line, &self.comment) else { continue };
            let lowered = comment.to_lowercase();
            let betrayed: BTreeSet<&str> = lowered
                .split(|letter: char| !letter.is_alphabetic())
                .filter(|word| self.words.contains(*word))
                .collect();
            if betrayed.len() >= 2 {
                findings.push(LineFinding::new(number, self.message.clone()));
            }
        }
        findings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(settings: &str) -> CommentLanguage {
        CommentLanguage::configured(toml::from_str(settings).unwrap()).unwrap()
    }

    fn lines(settings: &str, text: &str) -> Vec<usize> {
        rule(settings).check(text).into_iter().map(|finding| finding.line).collect()
    }

    #[test]
    fn comment_in_another_language_is_found() {
        let text = "local a = 1 -- Bouton pour les réglages\n-- Der Knopf ist hier\n-- El botón es para los ajustes\n";
        assert_eq!(lines("comment = '--'", text), [1, 2, 3]);
    }

    #[test]
    fn english_comment_one_foreign_word_or_accents_alone_are_silent() {
        let text = "-- Button of a row, for the settings page\n-- Zoé et the rest\n-- Café of Münster\nlocal url = \"https--des pour les\"\n";
        assert_eq!(lines("comment = '--'", text), []);
    }

    #[test]
    fn luau_strings_hold_no_comment() {
        let text = "local a = [[\n-- Bouton pour les réglages\n]]\nlocal b = '-- pour les' -- Bouton pour les\n";
        assert_eq!(lines("comment = '--'", text), [4]);
    }

    #[test]
    fn project_words_are_added_and_the_same_word_twice_counts_once() {
        let text = "// Le bouton\n// des des\n";
        assert_eq!(lines("comment = '//'", text), []);
        assert_eq!(lines("comment = '//'\nwords = ['le', 'Bouton']", text), [1]);
    }

    #[test]
    fn options_are_checked() {
        assert!(CommentLanguage::configured(CommentLanguageOptions::default()).is_err());
        assert!(CommentLanguage::configured(toml::from_str("comment = ''").unwrap()).is_err());
    }
}
