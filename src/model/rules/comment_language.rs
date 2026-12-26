//! `comment-language`: a comment that is not in English. It tells two degrees apart.
//!
//! A sure fault, line by line: two different words that only another language uses (function words
//! of French, Spanish and German), or letters mostly outside the Latin script.
//!
//! A doubt, block by block: consecutive lines that only hold a comment are read together; at least
//! `MINIMUM_WORDS` words and no common English word (`ENGLISH_WORDS`) is a question on the first
//! line, unless the block already has a sure fault.
//!
//! A doubt on a hint: a shorter block, or a comment after code of any length, is a question when it
//! has at least `HINT_MINIMUM_WORDS` words, no common English word, no sure fault, and a hint among
//! its words written in lower case: one of `HINT_WORDS` or of the option `words` (the parts around
//! an apostrophe included), or a Latin letter that English does not write (`é`, `ß`, `ø`). The English prefix `non-` is no hint.
//!
//! Quoted texts, paths, identifiers, addresses and code are not words. An accented letter is a
//! hint only, never a sign for the two other degrees (proper names), and a symbol or an arrow is no letter.
//!
//! Options: `comment` (required: the token that starts a comment), `words` (more words that
//! betray another language, added to the short lists of the program) and `message` (of the sure fault).

use crate::core::luau::{with_line_comments, without_strings};
use crate::model::exception::MARKER;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{LUAU_COMMENT, compiled, optional_comment, split_comment};
use crate::model::source::numbered_lines;
use regex::{Captures, Regex};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Name of the kind of rule.
pub const NAME: &str = "comment-language";

/// What the finding says when the configuration gives no `message`.
const DEFAULT_MESSAGE: &str = "comment is not in English";

/// Fewest words of a block of comment lines for a doubt.
const MINIMUM_WORDS: usize = 5;

/// Fewest words of a short or trailing comment for a doubt on a hint.
const HINT_MINIMUM_WORDS: usize = 2;

/// The closed list of words that hint at another language in a short or trailing comment.
/// Left out on purpose, since English comments hold them: `mit` (the licence), `non` (the prefix),
/// `y`, `o`, `sin`, `em`, `der`, `os`, `sans`, `lo`, `plus`, `op`, `en`, `al`, `da`, `com`, `con`,
/// `aux`, `del`.
const HINT_WORDS: &[&str] = &[
    "avec", "cette", "dans", "des", "est", "les", "mais", "nous", "pour", "qui", "sont", "une", "vous", "los", "pero",
    "este", "esta", "una", "por", "das", "und", "ist", "nicht", "eine", "auf", "wird", "sind", "auch", "oder", "le",
    "la", "du", "et", "ou", "au", "sur", "ce", "ces", "ses", "leur", "puis", "donc", "chaque", "ne", "pas", "el",
    "gli", "della", "delle", "di", "che", "ein", "zu", "dem", "den", "bei", "nur", "für", "não", "uma", "het", "een",
    "voor", "niet",
];

/// Fewest letters outside the Latin script for a sure fault: `Δ` or `2π` alone is a symbol.
const MINIMUM_FOREIGN_LETTERS: usize = 2;

/// Both apostrophes: the typewriter one and the typographic one.
const APOSTROPHES: [char; 2] = ['\'', '’'];

/// Function words of French, Spanish and German that are no English word.
const FOREIGN_WORDS: &[&str] = &[
    "aux", "avec", "cette", "dans", "des", "est", "les", "mais", "nous", "pour", "qui", "sont", "une", "vous", "del",
    "los", "las", "para", "pero", "como", "este", "esta", "una", "por", "der", "das", "und", "ist", "nicht", "eine",
    "mit", "von", "auf", "wird", "sind", "auch", "oder",
];

/// The closed list of common English words: function words only.
const ENGLISH_WORDS: &[&str] = &[
    // Articles and determiners.
    "a", "an", "the", "this", "that", "these", "those", "each", "every", "all", "any", "both", "some", "no", "other",
    "same", "only", "one", // Prepositions.
    "of", "to", "in", "on", "at", "by", "for", "with", "without", "from", "as", "into", "onto", "out", "up", "down",
    "off", "over", "under", "after", "before", "between", "per", "until", "across", "through", "around", "about",
    "along", "behind", "beyond", "within", "inside", "outside", "above", "below", "near", "toward", "towards",
    // Auxiliaries.
    "is", "are", "am", "was", "were", "be", "been", "being", "has", "have", "had", "do", "does", "did", "can", "cannot",
    "may", "might", "must", "should", "shall", "will", "would", "could", // Conjunctions.
    "and", "or", "but", "nor", "so", "if", "then", "than", "when", "while", "because", "unless", "whether", "not",
    // Pronouns and question words.
    "i", "you", "he", "she", "it", "we", "they", "me", "him", "her", "us", "them", "its", "his", "their", "our", "your",
    "my", "who", "whose", "which", "what", "where", "how", "there", "here",
];

/// A text between quotes or backquotes; it may run over several lines.
static QUOTED_TEXT: LazyLock<Regex> = LazyLock::new(|| compiled(r#""[^"]*"|`[^`]*`|“[^”]*”|„[^“”]*[“”]|«[^»]*»"#));

/// A text between single quotes, which an apostrophe inside a word does not open.
static SINGLE_QUOTED_TEXT: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"(^|[\s(])(?:'[^'\n]*'|‘[^’\n]*’)($|[\s.,;:!?)])"));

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
    /// The words of the option `words` alone: they are hints too.
    project_words: BTreeSet<String>,
    message: String,
}

impl Configurable for CommentLanguage {
    type Options = CommentLanguageOptions;

    fn configured(options: CommentLanguageOptions) -> Result<Self, String> {
        let comment = optional_comment(options.comment, "comment")?.ok_or("option `comment` is missing")?;
        let project_words: BTreeSet<String> = options.words.iter().map(|word| word.to_lowercase()).collect();
        let words = FOREIGN_WORDS.iter().map(|word| (*word).to_owned()).chain(project_words.iter().cloned()).collect();
        let message = if options.message.is_empty() { DEFAULT_MESSAGE.to_owned() } else { options.message };
        Ok(Self { comment, words, project_words, message })
    }
}

impl Rule for CommentLanguage {
    fn level(&self) -> Level {
        Level::Low
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        let luau = self.comment == LUAU_COMMENT;
        let read = if luau { Cow::Owned(without_strings(&with_line_comments(text))) } else { Cow::Borrowed(text) };
        let mut findings = Vec::new();
        // The comment lines that follow each other, and the number of the first one.
        let mut block: Vec<&str> = Vec::new();
        let mut first = 0;
        for (number, line) in numbered_lines(&read) {
            let interpreter = number == 1 && line.starts_with("#!");
            let split = split_comment(line, &self.comment).filter(|_| !interpreter);
            if let Some((code, comment)) = split
                && code.trim().is_empty()
            {
                if block.is_empty() {
                    first = number;
                }
                block.push(self.without_marker(comment));
                continue;
            }
            self.judge_block(first, &block, &mut findings);
            block.clear();
            if let Some((_, comment)) = split {
                let prose = prose(self.without_marker(comment));
                if !self.judge_lines(number, &prose, &mut findings) {
                    self.judge_hint(number, &without_reasons(&prose), &mut findings);
                }
            }
        }
        self.judge_block(first, &block, &mut findings);
        findings
    }
}

impl CommentLanguage {
    /// `comment` without the rest of its opening marker (`///`, `//!`, `--[[`).
    fn without_marker<'line>(&self, comment: &'line str) -> &'line str {
        comment.trim_start_matches(|letter| self.comment.ends_with(letter) || matches!(letter, '!' | '[' | '='))
    }

    /// The sure faults of `prose`, whose first line is `first`. Whether there is one.
    fn judge_lines(&self, first: usize, prose: &str, findings: &mut Vec<LineFinding>) -> bool {
        let before = findings.len();
        for (number, line) in (first..).zip(prose.split('\n')) {
            if self.betrays_another_language(line) {
                findings.push(LineFinding::new(number, self.message.clone()));
            }
        }
        findings.len() > before
    }

    /// The sure faults of a block of comment lines, or else its doubt.
    fn judge_block(&self, first: usize, block: &[&str], findings: &mut Vec<LineFinding>) {
        if block.is_empty() {
            return;
        }
        let prose = prose(&block.join("\n"));
        if self.judge_lines(first, &prose, findings) {
            return;
        }
        let own = without_reasons(&prose);
        let count = words(&own).count();
        if count < MINIMUM_WORDS {
            self.judge_hint(first, &own, findings);
        } else if !has_english_word(&own) {
            let message = format!("no common English word in {count} words: is this comment in English?");
            findings.push(LineFinding::doubt(first, message));
        }
    }

    /// The doubt of a short or trailing comment, on line `number`, when a word of `prose` hints at
    /// another language.
    fn judge_hint(&self, number: usize, prose: &str, findings: &mut Vec<LineFinding>) {
        if words(prose).count() < HINT_MINIMUM_WORDS || has_english_word(prose) {
            return;
        }
        let hint = prose
            .split_whitespace()
            .map(without_english_prefix)
            .flat_map(words)
            .filter(|word| !word.chars().any(char::is_uppercase))
            .find_map(|word| self.hint_in(word));
        if let Some(hint) = hint {
            let message = format!("`{hint}` is no English word: is this comment in English?");
            findings.push(LineFinding::doubt(number, message));
        }
    }

    /// What in `word`, written in lower case, hints at another language.
    fn hint_in<'word>(&self, word: &'word str) -> Option<&'word str> {
        let listed = |part: &&str| HINT_WORDS.contains(part) || self.project_words.contains(*part);
        std::iter::once(word)
            .chain(word.split(APOSTROPHES))
            .find(listed)
            .or_else(|| word.chars().any(is_accented).then_some(word))
    }

    /// Whether `line` alone is surely in another language.
    fn betrays_another_language(&self, line: &str) -> bool {
        let lowered = line.to_lowercase();
        let betrayed: BTreeSet<&str> = words(&lowered)
            .flat_map(|word| word.split(APOSTROPHES))
            .filter(|part| self.words.contains(*part))
            .collect();
        let letters = line.chars().filter(|letter| is_letter(*letter)).count();
        let foreign = line.chars().filter(|letter| is_letter(*letter) && !is_latin(*letter)).count();
        betrayed.len() >= 2 || (foreign >= MINIMUM_FOREIGN_LETTERS && foreign * 2 > letters)
    }
}

/// The words of `text`: its runs of letters. An apostrophe inside a word belongs to it (`l'écran`).
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|letter: char| !letter.is_alphabetic() && !APOSTROPHES.contains(&letter))
        .map(|word| word.trim_matches(APOSTROPHES))
        .filter(|word| !word.is_empty())
}

/// `prose` without the reasons of its exceptions: a reason is about a rule, it does not tell the
/// language of the comment.
fn without_reasons(prose: &str) -> String {
    prose.split('\n').filter_map(|line| line.split(MARKER).next()).collect::<Vec<_>>().join("\n")
}

/// Whether one of the words of `text` is a common English word.
fn has_english_word(text: &str) -> bool {
    words(text).any(|word| is_english(&word.to_lowercase()))
}

/// `token` without the English prefix `non-`.
fn without_english_prefix(token: &str) -> &str {
    token.trim_start_matches(|letter: char| !letter.is_alphabetic()).strip_prefix("non-").unwrap_or(token)
}

/// Whether `letter` is a Latin letter with an accent, or another one that English does not write.
fn is_accented(letter: char) -> bool {
    letter.is_alphabetic() && matches!(letter, '\u{C0}'..='\u{24F}' | '\u{1E00}'..='\u{1EFF}')
}

/// Whether `word`, in lower case, is a common English word, contracted or not (`it's`, `don't`).
fn is_english(word: &str) -> bool {
    let start = word.split(APOSTROPHES).next().unwrap_or(word);
    ENGLISH_WORDS.contains(&start) || word.ends_with("n't") || word.ends_with("n’t")
}

/// `comment` without what is not prose: quoted texts, paths, identifiers, addresses and code.
/// Lines keep their numbers.
fn prose(comment: &str) -> String {
    // A lone quote (`12" wide`) must not pair with one of another line.
    let paired = ['"', '`'].iter().all(|quote| comment.matches(*quote).count().is_multiple_of(2));
    let unquoted = if paired {
        without_quoted_texts(comment)
    } else {
        comment.split('\n').map(without_quoted_texts).collect::<Vec<_>>().join("\n")
    };
    let lines: Vec<String> = unquoted
        .split('\n')
        .map(|line| line.split_whitespace().flat_map(prose_parts).collect::<Vec<_>>().join(" "))
        .collect();
    lines.join("\n")
}

/// `text` without its quoted texts. Lines keep their numbers.
fn without_quoted_texts(text: &str) -> String {
    let unquoted = QUOTED_TEXT.replace_all(text, |quoted: &Captures<'_>| {
        let ends = quoted.get(0).map_or(0, |found| found.as_str().matches('\n').count());
        format!(" {}", "\n".repeat(ends))
    });
    SINGLE_QUOTED_TEXT.replace_all(&unquoted, "$1 $2").into_owned()
}

/// The parts of `token` that are not code. It is cut where the script changes, since a language
/// written without spaces holds its identifiers inside the sentence; an address stays whole.
fn prose_parts(token: &str) -> Vec<&str> {
    let is_foreign = |letter: char| is_letter(letter) && !is_latin(letter);
    let address = token.starts_with(|letter: char| letter.is_ascii_alphabetic()) && token.contains("://");
    let mut parts = Vec::new();
    let mut rest = if address { "" } else { token };
    while let Some(first) = rest.chars().next() {
        let foreign = is_foreign(first);
        let end = rest.find(|letter| is_foreign(letter) != foreign).unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        if foreign || !is_code(part) {
            parts.push(part);
        }
        rest = after;
    }
    parts
}

/// Whether `token` is a path, an identifier, an address or a piece of code.
fn is_code(token: &str) -> bool {
    let characters: Vec<char> = token.chars().collect();
    let marked = token.contains(['_', '/', '\\', '@', '=', '{', '}', '[', ']', '<', '>', '$', '#'])
        || token.contains("::")
        || token.contains("()")
        || token.starts_with("--");
    // `1er` or `10px`.
    let numbered = characters.iter().any(char::is_ascii_digit) && characters.iter().any(char::is_ascii_alphabetic);
    // `file.luau`, `self:call`, `close(panel`.
    let joined = characters.windows(3).any(|window| {
        matches!(window, [before, '.' | ':' | '(', after]
            if before.is_ascii_alphanumeric() && after.is_ascii_alphanumeric())
    });
    // `panelHeight`.
    let humped = characters
        .windows(2)
        .any(|window| matches!(window, [before, after] if before.is_lowercase() && after.is_uppercase()));
    marked || numbered || joined || humped
}

/// Whether `letter` is a letter of a language: neither the micro sign nor a letter-like symbol.
fn is_letter(letter: char) -> bool {
    let symbol = matches!(letter, 'µ' | '\u{2070}'..='\u{214F}' | '\u{2460}'..='\u{24FF}' | '\u{1D400}'..='\u{1D7FF}');
    letter.is_alphabetic() && !symbol
}

/// Whether `letter` belongs to the Latin script.
fn is_latin(letter: char) -> bool {
    matches!(
        letter,
        'a'..='z'
            | 'A'..='Z'
            | 'ª'
            | 'º'
            | '\u{C0}'..='\u{36F}'
            | '\u{1D00}'..='\u{1DBF}'
            | '\u{1E00}'..='\u{1EFF}'
            | '\u{2C60}'..='\u{2C7F}'
            | '\u{A720}'..='\u{A7FF}'
            | '\u{AB30}'..='\u{AB6F}'
            | '\u{FB00}'..='\u{FB06}'
            | '\u{FF21}'..='\u{FF5A}'
    )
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
        assert_eq!(degrees("comment = '//'", text), (vec![], vec![1]));
        assert_eq!(lines("comment = '//'\nwords = ['le', 'Bouton']", text), [1]);
    }

    /// Lines of the sure faults, then of the doubts.
    fn degrees(settings: &str, text: &str) -> (Vec<usize>, Vec<usize>) {
        let (doubts, faults): (Vec<_>, Vec<_>) =
            rule(settings).check(text).into_iter().partition(LineFinding::is_doubt);
        let numbers = |found: Vec<LineFinding>| found.into_iter().map(|finding| finding.line).collect();
        (numbers(faults), numbers(doubts))
    }

    fn silent() -> (Vec<usize>, Vec<usize>) {
        (vec![], vec![])
    }

    #[test]
    fn letters_mostly_outside_the_latin_script_are_a_fault() {
        for comment in [
            "Кнопка открывает панель после нажатия мыши",
            "ボタンを押すとパネルが開きます",
            "3秒後にパネルを閉じる",
            "3秒後にUIを閉じる",
            "パネルをclosePanelで閉じる",
            "ボタン/パネル",
            "الزر يفتح اللوحة عند النقر",
            "Το κουμπί ανοίγει τον πίνακα",
        ] {
            assert_eq!(degrees("comment = '--'", &format!("-- {comment}\n")), (vec![1], vec![]), "{comment}");
        }
        assert_eq!(degrees("comment = '--'", "x = 1 -- Кнопка\n"), (vec![1], vec![]));
    }

    #[test]
    fn symbols_arrows_and_a_few_foreign_letters_are_not_a_fault() {
        let text = "-- → ⇒ ✓ × ≤ ℹ Ⓐ\nx = 1 -- µs\ny = 2 -- the angle π of the arc\nz = 3 -- 2π\n\n-- Δ\n";
        assert_eq!(degrees("comment = '--'", text), silent());
    }

    #[test]
    fn five_words_without_a_common_english_word_are_a_doubt() {
        for comment in [
            "Ferme le panneau après le délai",
            "El panel se cierra cuando cambia el modo",
            "Il pulsante apre la pagina delle impostazioni",
            "O painel fecha quando o modo muda",
            "De knop opent het paneel na een klik",
            "Przycisk otwiera panel po kliknięciu myszą",
            "Düğme tıklanınca ayarlar sayfasını açar",
        ] {
            assert_eq!(degrees("comment = '//'", &format!("// {comment}\n")), (vec![], vec![1]), "{comment}");
        }
    }

    #[test]
    fn english_sentences_with_an_accented_name_are_silent() {
        for comment in [
            "The button opens the page when it changes",
            "Closes the panel after the delay",
            "Button of the settings page, by Zoé",
            "Zoé Müller wrote this for François",
        ] {
            assert_eq!(degrees("comment = '--'", &format!("-- {comment}\n")), silent(), "{comment}");
        }
    }

    #[test]
    fn consecutive_comment_lines_are_read_together_and_give_one_doubt() {
        let text = "x = 1\n  -- Ferme le panneau\n  -- après le délai\n  -- puis rouvre la page\ny = 2\n";
        assert_eq!(degrees("comment = '--'", text), (vec![], vec![2]));
        assert_eq!(degrees("comment = '--'", "-- Ferme le panneau\n\n-- après le délai\n"), (vec![], vec![1, 3]));
        assert_eq!(degrees("comment = '--'", "-- Ferme le panneau\n-- après the délai\n"), silent());
        assert_eq!(degrees("comment = '--'", "x = 1 -- Ferme le panneau après délai\n"), (vec![], vec![1]));
    }

    #[test]
    fn fewer_words_than_the_threshold_without_a_hint_are_silent() {
        assert_eq!(MINIMUM_WORDS, 5);
        assert_eq!(degrees("comment = '--'", "-- Fermer menu vite\n"), silent());
    }

    #[test]
    fn a_block_with_a_sure_fault_has_no_doubt() {
        let text = "-- Ferme le panneau ensuite\n-- Bouton pour les réglages\n";
        assert_eq!(degrees("comment = '--'", text), (vec![2], vec![]));
    }

    #[test]
    fn the_doubt_says_what_is_known_and_asks() {
        let found = rule("comment = '--'\nmessage = 'own'").check("-- Ferme le panneau après le délai\n");
        let messages: Vec<&str> = found.iter().map(|finding| finding.message.as_str()).collect();
        assert_eq!(messages, ["no common English word in 6 words: is this comment in English?"]);
    }

    #[test]
    fn quoted_texts_paths_identifiers_addresses_and_code_are_not_words() {
        for comment in [
            "\"Ferme le panneau après le délai\"",
            "`ferme le panneau après le délai`",
            "« Ferme le panneau après le délai »",
            "'Ferme le panneau après délai'",
            "src/Core/Host.luau tests/unit/run.sh ~/pleamar/menu ./bin/key dossier/fichier",
            "self.panel panelHeight SURF_WIDTH Feature:call close() --config",
            "https://exemple.org/page nom@exemple.org x=y {a} [b] 10px",
            "Label: \"Кнопка открывает панель\"",
        ] {
            assert_eq!(degrees("comment = '--'", &format!("-- {comment}\n")), silent(), "{comment}");
        }
        assert_eq!(degrees("comment = '--'", "-- \"des pour les\n-- des pour les\"\n"), silent());
        assert_eq!(degrees("comment = '--'", "-- l'écran ferme le panneau d'abord\n"), (vec![], vec![1]));
        assert_eq!(degrees("comment = '--'", "-- see https://ru.wikipedia.org/wiki/Кнопка_управления\n"), silent());
    }

    #[test]
    fn a_word_with_an_apostrophe_counts_once() {
        assert_eq!(degrees("comment = '--'", "-- l'écran s'ouvre d'abord\n"), (vec![], vec![1]));
        assert_eq!(degrees("comment = '--'", "-- L’écran s’ouvre d’abord ici\n"), silent());
        let found = rule("comment = '--'").check("-- l'écran ferme le panneau d'abord\n");
        assert!(found.iter().all(|finding| finding.message.contains("in 5 words")), "{found:?}");
        // The foreign word after the apostrophe is still seen.
        assert_eq!(degrees("comment = '--'", "x = 1 -- d'une page avec\n"), (vec![1], vec![]));
    }

    #[test]
    fn contracted_english_words_are_english() {
        for comment in [
            "Don't reopen closed panels twice",
            "Doesn’t reopen closed panels twice",
            "Panel closed: it's already hidden",
        ] {
            assert_eq!(degrees("comment = '--'", &format!("-- {comment}\n")), silent(), "{comment}");
        }
        // The French `a` of `l'a` is no English article.
        assert_eq!(degrees("comment = '--'", "-- Zoé l'a fermé hier soir\n"), (vec![], vec![1]));
    }

    #[test]
    fn a_lone_quote_does_not_hide_the_lines_below() {
        let text = "-- largeur 12\" environ\n-- ferme le panneau \"principal\"\n-- puis rouvre\n";
        assert_eq!(degrees("comment = '--'", text), (vec![], vec![1]));
    }

    #[test]
    fn the_reason_of_an_exception_does_not_answer_for_the_comment() {
        let text = "-- Ferme le panneau après le délai\n-- pleamar-lint: allow whitespace -- made by the tool\n";
        assert_eq!(degrees("comment = '--'", text), (vec![], vec![1]));
    }

    #[test]
    fn every_comment_token_is_read_and_the_interpreter_line_is_not_a_comment() {
        let words = "Ferme le panneau après le délai";
        for token in ["//", "--", "#"] {
            let settings = format!("comment = '{token}'");
            assert_eq!(degrees(&settings, &format!("{token}{words}\n")), (vec![], vec![1]), "{token}");
        }
        assert_eq!(degrees("comment = '#'", "#!/opt/outils de la maison très locale bash\n"), silent());
        assert_eq!(degrees("comment = '//'", &format!("/// {words}\n")), (vec![], vec![1]));
    }

    #[test]
    fn short_and_trailing_comments_with_a_hint_are_a_doubt() {
        for text in [
            "// le menu",
            "x = 1 // Ferme le panneau après délai",
            "// âge, notifications",
            "// los botones",
            "// della pagina",
            "// zu klein",
            "// não fechar",
            "// niet sluiten",
            "x = 1 // vers l'écran",
            "x = 1 // page d'une",
            "x = 1 // Ouvre la page des réglages ensuite",
        ] {
            assert_eq!(degrees("comment = '//'", &format!("{text}\n")), (vec![], vec![1]), "{text}");
        }
    }

    #[test]
    fn short_and_trailing_comments_without_a_hint_are_silent() {
        for comment in [
            "the menu",
            "MIT license",
            "non-monitor captures",
            "UTF-16 LE BOM",
            "Zoé Müller",
            "menu",
            "le",
            "fermer menu",
            "Le Menu",
            "the angle π",
            "size ª º",
            "le menu of it",
        ] {
            assert_eq!(degrees("comment = '//'", &format!("// {comment}\n")), silent(), "{comment}");
            assert_eq!(degrees("comment = '//'", &format!("x = 1 // {comment}\n")), silent(), "{comment}");
        }
    }

    #[test]
    fn project_words_are_hints_and_the_english_prefix_non_is_not() {
        let settings = "comment = '//'\nwords = ['bouton', 'non']";
        assert_eq!(degrees(settings, "// bouton rouge\n"), (vec![], vec![1]));
        assert_eq!(degrees(settings, "// Bouton rouge\n"), silent());
        assert_eq!(degrees(settings, "// non-monitor captures\n"), silent());
        assert_eq!(degrees(settings, "// (non-monitor captures)\n"), silent());
    }

    #[test]
    fn a_sure_fault_has_no_hint_and_the_reason_of_an_exception_gives_none() {
        assert_eq!(degrees("comment = '--'", "x = 1 -- pour les\n"), (vec![1], vec![]));
        assert_eq!(degrees("comment = '--'", "-- pour les\n"), (vec![1], vec![]));
        let text = "x = 1 -- red menu -- pleamar-lint: allow whitespace -- le menu\n";
        assert_eq!(degrees("comment = '--'", text), silent());
    }

    #[test]
    fn the_hint_is_named_in_the_doubt() {
        let found = rule("comment = '--'\nmessage = 'own'").check("-- le menu\nx = 1 -- âge, notifications\n");
        let mut messages: Vec<&str> = found.iter().map(|finding| finding.message.as_str()).collect();
        messages.sort_unstable();
        assert_eq!(
            messages,
            [
                "`le` is no English word: is this comment in English?",
                "`âge` is no English word: is this comment in English?",
            ]
        );
    }

    #[test]
    fn options_are_checked() {
        assert!(CommentLanguage::configured(CommentLanguageOptions::default()).is_err());
        assert!(CommentLanguage::configured(toml::from_str("comment = ''").unwrap()).is_err());
    }
}
