//! What gives access to something, written in a file: the known keys, and the texts that a name like
//! `password` receives. The rule `written-secret` tells them; every other finding hides them.

use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token};
use crate::core::shell::{Command, commands};
use crate::model::facts::luau_code::{LuauCode, content, is_name};
use std::collections::BTreeSet;
use std::ops::{Range, RangeInclusive};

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

const KEYS: [Form; 11] = [
    Form { kind: "GitHub token", start: "ghp_", length: 36..=255, holds: is_letter_or_digit },
    Form { kind: "GitHub token", start: "github_pat_", length: 82..=255, holds: is_word },
    Form { kind: "GitLab token", start: "glpat-", length: 20..=300, holds: is_word_or_dash },
    Form { kind: "AWS key", start: "AKIA", length: 16..=16, holds: is_base_32 },
    Form { kind: "AWS key", start: "ASIA", length: 16..=16, holds: is_base_32 },
    Form { kind: "Slack token", start: "xoxb-", length: 40..=255, holds: is_word_or_dash },
    Form { kind: "Slack token", start: "xoxp-", length: 40..=255, holds: is_word_or_dash },
    Form { kind: "Anthropic key", start: "sk-ant-", length: 80..=255, holds: is_word_or_dash },
    Form { kind: "OpenAI key", start: "sk-proj-", length: 40..=255, holds: is_word_or_dash },
    Form { kind: "Google key", start: "AIza", length: 35..=35, holds: is_word_or_dash },
    Form { kind: "Stripe key", start: "sk_live_", length: 24..=255, holds: is_letter_or_digit },
];

const PRIVATE_KEY: &str = "private key";
const PRIVATE_KEY_START: &str = "-----BEGIN ";

/// How far from its first line, or from the line before, a line of a private key is.
const PRIVATE_KEY_REACH: usize = 400;

/// The shortest line of a private key, but its last.
const PRIVATE_KEY_LINE: usize = 40;

/// Fewer different characters make an example (`ghp_xxxx…`), not a key.
const LEAST_DIFFERENT: usize = 6;

/// How many letters that follow each other tell a made-up key.
const ROW: usize = 6;

/// The shortest piece of a key that is hidden.
const LEAST_HIDDEN: usize = 12;

/// What ends a text that a message cuts.
const CUT: char = '…';

/// The shortest start of a secret that is hidden before [`CUT`].
const LEAST_CUT: usize = 4;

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
pub(in crate::model) fn keys(text: &str) -> Vec<(&'static str, Range<usize>)> {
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
        let length = private_key_length(after)?;
        Some(from..from + start.len() + title.len() + "-----".len() + length)
    })
}

/// Whether `letter` is of the content of a private key.
fn is_key_content(letter: char) -> bool {
    is_letter_or_digit(letter) || matches!(letter, '+' | '/' | '=')
}

/// The runs of letters of `text` that the content of a private key can be made of.
fn runs(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let ends = text.split_inclusive(|letter| !is_key_content(letter)).scan(0, |end, piece| {
        let from = *end;
        *end += piece.len();
        Some(from..from + piece.trim_end_matches(|letter| !is_key_content(letter)).len())
    });
    ends.filter(|run| !run.is_empty())
}

/// How much of `after`, what follows the first line of a private key, is its content. None when no
/// line of a key is near.
fn private_key_length(after: &str) -> Option<usize> {
    let end = after.find("-----END");
    let limit = [end, after.find(PRIVATE_KEY_START)].into_iter().flatten().min().unwrap_or(after.len());
    let held = after.get(..limit)?;
    let mut last = 0;
    for run in runs(held).filter(|run| run.len() >= PRIVATE_KEY_LINE) {
        if run.start > last + PRIVATE_KEY_REACH {
            break;
        }
        last = run.end;
    }
    if last == 0 {
        return None;
    }
    if end == Some(limit) && limit <= last + PRIVATE_KEY_REACH {
        return Some(limit);
    }
    // Its last line is shorter.
    let next = runs(held).find(|run| run.start > last && run.start <= last + PRIVATE_KEY_REACH);
    Some(next.map_or(last, |run| run.end))
}

/// `text` where each of `places` is replaced by its name.
fn replaced(text: String, mut places: Vec<(&str, Range<usize>)>) -> String {
    if places.is_empty() {
        return text;
    }
    places.sort_by_key(|(_, place)| (place.start, place.end));
    let mut shown = String::with_capacity(text.len());
    let mut after = 0;
    for (name, place) in places {
        if place.start >= after {
            shown.push_str(text.get(after..place.start).unwrap_or_default());
            shown.extend(["<", name, ">"]);
        }
        after = after.max(place.end);
    }
    shown.push_str(text.get(after..).unwrap_or_default());
    shown
}

/// `text` with what starts like a known key replaced by its kind, even when it is cut.
pub(in crate::model) fn without_keys(text: String) -> String {
    let mut places = Vec::new();
    for form in &KEYS {
        let long = pieces(form, &text).filter(|piece| piece.len() >= form.start.len() + LEAST_HIDDEN);
        places.extend(long.map(|piece| (form.kind, piece)));
    }
    replaced(text, places)
}

/// Whether `name` is the one of something that gives access.
fn is_secret_name(name: &str) -> bool {
    let letters: String = name.chars().filter(|letter| letter.is_alphanumeric()).collect();
    let letters = letters.trim_end_matches(|letter: char| letter.is_ascii_digit()).to_ascii_lowercase();
    SECRET_NAMES.iter().any(|end| letters.ends_with(end))
}

/// Whether a part of `value` is filled in when it is read, or only shows what to write there: `$NAME`,
/// `${name}`, `{name}`, `<name>`, `name(x)`.
fn has_hole(value: &str) -> bool {
    let is_name = |after: &str| after.starts_with(|first: char| first == '{' || first == '(' || first.is_alphabetic());
    let is_closed = |(open, close)| value.split_once(open).is_some_and(|(_, after): (_, &str)| after.contains(close));
    value.split('$').skip(1).any(is_name) || [('{', '}'), ('<', '>'), ('(', ')')].into_iter().any(is_closed)
}

/// Whether `value` can be a secret, not a sentence, a word, an address or a path.
fn is_secret_value(value: &str) -> bool {
    let is_place = value.starts_with(['/', '~', '.']) || value.contains("://");
    value.chars().count() >= LEAST_SECRET
        && !is_place
        && !has_hole(value)
        && !value.contains(|letter: char| letter.is_whitespace() || letter == '\\')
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

/// A name of something that gives access, and the line that gives it a text.
#[derive(Debug)]
pub(in crate::model) struct Named {
    pub line: usize,
    pub name: String,
}

/// The secrets of a file.
#[derive(Debug)]
pub(in crate::model) struct Secrets {
    /// The kind of each known key, and where it is.
    pub keys: Vec<(&'static str, Range<usize>)>,
    /// The names that receive what looks like a secret.
    pub named: Vec<Named>,
    /// Each text to hide, after what is shown instead.
    values: Vec<(String, String)>,
}

impl Secrets {
    /// Those of the logic `text`, cut in `code`.
    pub(in crate::model) fn of_logic(text: &str, code: &LuauCode<'_>) -> Self {
        Self::new(text, &given_in_logic(code))
    }

    /// Those of the scene `text`, cut in `tree`.
    pub(in crate::model) fn of_scene(text: &str, tree: &Tree<'_>) -> Self {
        Self::new(text, &given_in_scene(tree))
    }

    /// Those of the shell script `text`.
    pub(in crate::model) fn of_script(text: &str) -> Self {
        let script = commands(text);
        let mut given = Vec::new();
        given_in_script(&script, &mut given);
        Self::new(text, &given)
    }

    /// Those of `text`, in no language known here.
    pub(in crate::model) fn of_text(text: &str) -> Self {
        Self::new(text, &[])
    }

    fn new(text: &str, given: &[Given<'_>]) -> Self {
        let keys = keys(text);
        let mut values = Vec::new();
        for (kind, place) in &keys {
            let key = text.get(place.clone()).unwrap_or_default();
            if *kind == PRIVATE_KEY {
                let long = runs(key).filter(|run| run.len() >= LEAST_HIDDEN);
                values.extend(long.filter_map(|run| Some(((*kind).to_owned(), key.get(run)?.to_owned()))));
            } else {
                values.push(((*kind).to_owned(), key.to_owned()));
            }
        }
        let mut named = Vec::new();
        for Given { line, name, value } in
            given.iter().filter(|one| is_secret_name(one.name) && is_secret_value(one.value))
        {
            values.push((format!("text of `{name}`"), (*value).to_owned()));
            named.push(Named { line: *line, name: (*name).to_owned() });
        }
        Self { keys, named, values }
    }

    /// `text`, what a finding says or quotes, without these secrets, whole or cut.
    pub(in crate::model) fn hide(&self, text: String) -> String {
        let mut places: Vec<(&str, Range<usize>)> = Vec::new();
        for (name, value) in &self.values {
            places
                .extend(text.match_indices(value.as_str()).map(|(from, _)| (name.as_str(), from..from + value.len())));
            for (end, _) in text.match_indices(CUT) {
                let before = text.get(..end).unwrap_or_default();
                let starts = value.char_indices().map(|(length, _)| length).filter(|&length| length >= LEAST_CUT);
                let cut =
                    starts.filter(|&length| value.get(..length).is_some_and(|start| before.ends_with(start))).max();
                places.extend(cut.map(|length| (name.as_str(), end - length..end)));
            }
        }
        replaced(text, places)
    }
}
