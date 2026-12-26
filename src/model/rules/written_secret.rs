//! `written-secret`: a key written in the project, where everyone who reads it can take it (CWE-798).
//! Any text, comments included, that has the whole form of a known key is a fault ([`KEYS`], and the
//! private keys in PEM). A name that ends with `password`, `token`, `apiKey`… and receives a text of
//! 12 characters or more, without space, made of letters and digits, is a doubt.
//!
//! The secret itself is never repeated: the finding, the cache and the baseline hold the kind of the
//! key with its fingerprint, or the name that receives the text.

use crate::core::fingerprint::fingerprint;
use crate::core::path::extension;
use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token};
use crate::core::script::is_shell;
use crate::core::shell::{Command, commands};
use crate::model::ReadFile;
use crate::model::facts::luau_code::{LuauCode, content, is_name};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};

/// Name of the kind of rule.
pub const NAME: &str = "written-secret";

/// The form of the keys of a service.
struct Form {
    kind: &'static str,
    start: &'static str,
    /// How many characters follow `start`.
    length: RangeInclusive<usize>,
    /// Whether a character can follow `start`.
    holds: fn(char) -> bool,
}

const fn is_letter_or_digit(letter: char) -> bool {
    letter.is_ascii_alphanumeric()
}

const fn is_word(letter: char) -> bool {
    letter.is_ascii_alphanumeric() || letter == '_'
}

const fn is_word_or_dash(letter: char) -> bool {
    is_word(letter) || letter == '-'
}

const fn is_base_32(letter: char) -> bool {
    letter.is_ascii_uppercase() || matches!(letter, '2'..='7')
}

const KEYS: [Form; 6] = [
    Form { kind: "GitHub token", start: "ghp_", length: 36..=255, holds: is_letter_or_digit },
    Form { kind: "GitHub token", start: "github_pat_", length: 82..=255, holds: is_word },
    Form { kind: "GitLab token", start: "glpat-", length: 20..=300, holds: is_word_or_dash },
    Form { kind: "AWS key", start: "AKIA", length: 16..=16, holds: is_base_32 },
    Form { kind: "Slack token", start: "xoxb-", length: 40..=255, holds: is_word_or_dash },
    Form { kind: "Anthropic key", start: "sk-ant-", length: 80..=255, holds: is_word_or_dash },
];

const PRIVATE_KEY: &str = "private key";
const PRIVATE_KEY_START: &str = "-----BEGIN ";

/// How far the content of a private key is looked for after its first line.
const PRIVATE_KEY_REACH: usize = 400;

/// The shortest line of a private key, but its last.
const PRIVATE_KEY_LINE: usize = 40;

/// Fewer different characters make an example (`ghp_xxxx…`), not a key.
const LEAST_DIFFERENT: usize = 6;

/// How many letters that follow each other tell a made-up key.
const ROW: usize = 6;

/// The shortest piece of a key that is hidden.
const LEAST_HIDDEN: usize = 12;

/// The shortest text that can be a secret, for a name that says so.
const LEAST_SECRET: usize = 12;

/// How the names of what gives access end, in lower case and without separator.
const SECRET_NAMES: [&str; 11] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "credential",
    "credentials",
    "apikey",
    "accesskey",
    "secretkey",
    "privatekey",
];

/// The pieces of `text` that start like the keys of `form`, up to the first character no key has.
fn pieces<'text>(form: &'text Form, text: &'text str) -> impl Iterator<Item = Range<usize>> + 'text {
    text.match_indices(form.start).filter_map(move |(from, start)| {
        let is_inside = text.get(..from)?.ends_with(is_word);
        let rest = text.get(from + start.len()..)?;
        let length = rest.find(|letter| !(form.holds)(letter)).unwrap_or(rest.len());
        (!is_inside).then_some(from..from + start.len() + length)
    })
}

/// Whether `body` holds a row like `abcdef`, which nobody draws at random: the key of an example or of
/// a test. Digits do not tell: a key may hold a number of account.
fn is_made_up(body: &str) -> bool {
    let letters = body.as_bytes();
    let next = |pair: &[u8]| matches!(pair, [first, second] if first.is_ascii_alphabetic() && first.checked_add(1) == Some(*second));
    letters.windows(ROW).any(|row| row.windows(2).all(next))
}

/// The known keys written in `text`: their kind and where they are.
fn keys(text: &str) -> Vec<(&'static str, Range<usize>)> {
    let mut found = Vec::new();
    for form in &KEYS {
        for piece in pieces(form, text) {
            let Some(body) = text.get(piece.start + form.start.len()..piece.end) else { continue };
            let is_followed = text.get(piece.end..).is_some_and(|rest| rest.starts_with(is_letter_or_digit));
            let different = body.chars().collect::<BTreeSet<_>>().len();
            if form.length.contains(&body.len())
                && !is_followed
                && different >= LEAST_DIFFERENT
                && !body.ends_with("EXAMPLE")
                && !is_made_up(body)
            {
                found.push((form.kind, piece));
            }
        }
    }
    found.extend(private_keys(text).map(|place| (PRIVATE_KEY, place)));
    found
}

/// Where a private key in PEM is written in `text`, its content included.
fn private_keys(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    text.match_indices(PRIVATE_KEY_START).filter_map(|(from, start)| {
        let rest = text.get(from + start.len()..)?;
        let (title, after) = rest.split_once("-----")?;
        if !title.ends_with("PRIVATE KEY") && !title.ends_with("PRIVATE KEY BLOCK") {
            return None;
        }
        let end = after.char_indices().nth(PRIVATE_KEY_REACH).map_or(after.len(), |(end, _)| end);
        let near = after.get(..end)?;
        let near = near.split_once("-----END").map_or(near, |(inside, _)| inside);
        let is_content = |letter: char| letter.is_ascii_alphanumeric() || "+/=".contains(letter);
        let is_whole = near.split(|letter| !is_content(letter)).any(|line| line.len() >= PRIVATE_KEY_LINE);
        is_whole.then(|| from..from + start.len() + title.len() + "-----".len() + near.len())
    })
}

/// `text` with the known keys it holds replaced by their kind, even when they are cut.
pub(super) fn hidden(text: String) -> String {
    let mut places: Vec<(&str, Range<usize>)> = private_keys(&text).map(|place| (PRIVATE_KEY, place)).collect();
    for form in &KEYS {
        let long = pieces(form, &text).filter(|piece| piece.len() >= form.start.len() + LEAST_HIDDEN);
        places.extend(long.map(|piece| (form.kind, piece)));
    }
    if places.is_empty() {
        return text;
    }
    places.sort_by_key(|(_, place)| (place.start, place.end));
    let mut shown = String::with_capacity(text.len());
    let mut after = 0;
    for (kind, place) in places {
        if place.start >= after {
            shown.push_str(text.get(after..place.start).unwrap_or_default());
            shown.extend(["<", kind, ">"]);
        }
        if place.end > after {
            after = place.end;
        }
    }
    shown.push_str(text.get(after..).unwrap_or_default());
    shown
}

/// Whether `name` is the one of something that gives access.
fn is_secret_name(name: &str) -> bool {
    let letters: String = name.chars().filter(|letter| letter.is_alphanumeric()).collect();
    let letters = letters.trim_end_matches(|letter: char| letter.is_ascii_digit()).to_ascii_lowercase();
    SECRET_NAMES.iter().any(|end| letters.ends_with(end))
}

/// Whether `value` can be a secret, not a sentence, a word, an address or a path.
fn is_secret_value(value: &str) -> bool {
    let is_place = value.starts_with(['/', '~', '.']) || value.contains("://");
    value.chars().count() >= LEAST_SECRET
        && !is_place
        && !value.contains(|letter: char| letter.is_whitespace() || "${}<>()\\".contains(letter))
        && value.contains(|letter: char| letter.is_ascii_alphabetic())
        && value.contains(|letter: char| letter.is_ascii_digit())
}

/// A text that a name receives.
struct Given<'text> {
    line: usize,
    name: &'text str,
    value: &'text str,
}

/// The texts that the names and the keys of a logic receive.
fn given_in_logic<'text>(code: &LuauCode<'text>) -> Vec<Given<'text>> {
    let given = |word: usize| {
        let value = content(code.text(word))?;
        let mark = word.checked_sub(1).filter(|&mark| code.text(mark) == "=")?;
        let mut last = mark.checked_sub(1)?;
        // `local name: string = "…"`
        if let Some(colon) = last.checked_sub(1).filter(|&colon| code.text(colon) == ":" && is_name(code.text(last))) {
            last = colon.checked_sub(1)?;
        }
        let name = match code.text(last) {
            "]" => content(code.text(last.checked_sub(1)?))?,
            name => Some(name).filter(|name| is_name(name))?,
        };
        Some(Given { line: code.line(word), name, value })
    };
    (0..code.count()).filter_map(given).collect()
}

/// The texts that the names and the parameters of a scene receive.
fn given_in_scene<'tree>(tree: &'tree Tree<'_>) -> Vec<Given<'tree>> {
    let triples = tree.words.windows(3);
    let given = |triple: &'tree [Token]| {
        let [name, mark, value] = triple else { return None };
        let (Kind::Name(name), Kind::Text { written, holes }) = (&name.kind, &value.kind) else { return None };
        let is_given = matches!(mark.kind, Kind::Mark("=" | ":")) && holes.is_empty();
        is_given.then_some(Given { line: value.line, name, value: written })
    };
    triples.filter_map(given).collect()
}

/// The texts that the variables and the options of a script receive (`NAME=…`, `--name …`).
fn given_in_script<'text>(script: &'text [Command], found: &mut Vec<Given<'text>>) {
    for command in script {
        let line = command.line;
        for (index, word) in command.words.iter().enumerate() {
            given_in_script(&word.commands, found);
            if let Some((name, value)) = word.text.split_once('=') {
                if name.chars().all(is_word_or_dash) {
                    found.push(Given { line, name, value });
                }
            } else if let (Some(name), Some(next)) = (word.text.strip_prefix("--"), command.words.get(index + 1)) {
                found.push(Given { line, name, value: &next.text });
            }
        }
    }
}

/// The line of `text`, from 1, that holds the byte `offset`.
fn line_of(text: &str, offset: usize) -> usize {
    text.bytes().take(offset).filter(|&byte| byte == b'\n').count() + 1
}

/// The known keys of `text`, one finding for each.
fn known(text: &str) -> Vec<LineFinding> {
    let found = keys(text).into_iter().map(|(kind, place)| {
        let line = line_of(text, place.start);
        let print = fingerprint(text.get(place).unwrap_or_default().as_bytes());
        let message = format!(
            "a whole {kind} is written here: whoever reads the project has it, and its history keeps it. Revoke it, then read the new one from a file out of the project"
        );
        LineFinding::new(line, message).with_source(format!("{kind} {print}"))
    });
    found.collect()
}

/// The doubts on the texts `given`, but on the lines of the keys already `known`.
fn named(given: Vec<Given<'_>>, known: &[LineFinding]) -> Vec<LineFinding> {
    let is_new = |one: &Given<'_>| known.iter().all(|key| key.line != one.line);
    let asked = given.into_iter().filter(|one| is_secret_name(one.name) && is_secret_value(one.value) && is_new(one));
    let asked = asked.map(|Given { line, name, .. }| {
        let message = format!(
            "`{name}` receives a text that looks like a secret: is it a real one? If so, change it, then read it from a file out of the project"
        );
        LineFinding::doubt(line, message).with_source(format!("text of `{name}`"))
    });
    asked.collect()
}

/// `written-secret` has no option.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenSecretOptions {}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct WrittenSecret;

impl Configurable for WrittenSecret {
    type Options = WrittenSecretOptions;

    fn configured(_: WrittenSecretOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for WrittenSecret {
    fn level(&self) -> Level {
        Level::Critical
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        known(text)
    }
}

impl ReadingRule for WrittenSecret {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        let source = file.source();
        let mut findings = known(source.text);
        let asked = match extension(source.path) {
            Some("luau") => named(given_in_logic(file.code()), &findings),
            Some("plm") => named(given_in_scene(file.scene()), &findings),
            other if is_shell(source.text, other.unwrap_or_default()) => {
                let script = commands(source.text);
                let mut given = Vec::new();
                given_in_script(&script, &mut given);
                named(given, &findings)
            }
            _ => Vec::new(),
        };
        findings.extend(asked);
        findings
    }
}
