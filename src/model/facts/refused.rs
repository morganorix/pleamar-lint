//! What the engine refuses in the arguments of its own functions, whatever the permissions. Each line of
//! `CHECKED` was read in the engine (pleamar 0.9.0-exp.17); `tests/refused_argument.rs` names the lines.

use crate::model::facts::engine_calls::{Called, Named, engine_calls, field, texts};
use crate::model::facts::luau_code::LuauCode;
use crate::model::facts::luau_project::{Key, Place, Project};
use crate::model::facts::requires::is_module_name;

/// What an argument must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Must {
    /// A file beside the logic, or in a folder inside.
    BeBeside,
    /// A file of the scene's own folder (`path_in`): letters, digits, `_`, `-` and `.`.
    BeInData,
    /// A file of the scene's folder, which may be written in full.
    StayInside,
    /// A module, without its extension.
    BeModule,
    /// A file of this machine.
    BeOnThisMachine,
    /// A name that ends with this.
    EndWith(&'static str),
    /// A sound that the engine reads.
    BePlayed,
    /// An input: neither a loudspeaker nor what it plays.
    BeInput,
    /// One command, on one line.
    BeOneLine,
}

/// Where the argument is: its rank, and its field when a table holds it.
type Where = (usize, Option<&'static str>);

/// The function, the command that its first argument names, where the argument is, what it must be.
const CHECKED: [(&str, Option<&str>, Where, Must); 17] = [
    ("sound.play", None, (0, None), Must::BeBeside),
    ("sound.play", None, (0, None), Must::BePlayed),
    ("sound.load", None, (0, None), Must::BeBeside),
    ("sound.load", None, (0, None), Must::BePlayed),
    ("stream.open", None, (1, Some("file")), Must::BeBeside),
    ("microphone.record", None, (0, None), Must::BeInData),
    ("microphone.record", None, (0, None), Must::EndWith(".wav")),
    ("microphone.open", None, (0, Some("device")), Must::BeInput),
    ("canvas.save", None, (1, None), Must::StayInside),
    ("canvas.load", None, (1, None), Must::StayInside),
    ("require", None, (0, None), Must::BeModule),
    ("sys.ask", Some("files.read"), (1, None), Must::BeInData),
    ("sys.ask", Some("files.exists"), (1, None), Must::BeInData),
    ("sys.call", Some("files.write"), (1, None), Must::BeInData),
    ("sys.call", Some("files.remove"), (1, None), Must::BeInData),
    ("sys.call", Some("video.open"), (1, None), Must::BeOnThisMachine),
    ("sys.call", Some("say"), (2, None), Must::BeOneLine),
];

/// The sounds that are neither WAV nor Ogg Vorbis, by their usual extension.
const UNPLAYED: [&str; 6] = [".mp3", ".m4a", ".aac", ".flac", ".opus", ".wma"];

/// An argument that the engine refuses.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::model) struct Refused {
    pub file: usize,
    pub line: usize,
    /// `sys.call("say", …)`.
    pub call: String,
    /// The argument, as it is written.
    pub text: String,
    /// What is wrong with it, and what to write.
    pub reason: &'static str,
    /// Whether the code says for certain that the argument is this one, and that it is refused.
    pub is_sure: bool,
}

/// The arguments that the engine refuses in the logic of `project`; those that the code does not write
/// are left out.
pub(in crate::model) fn refused(project: &Project<'_, '_>) -> Vec<Refused> {
    engine_calls(project).iter().flat_map(|call| refused_in(project, call)).collect()
}

fn refused_in(project: &Project<'_, '_>, call: &Called) -> Vec<Refused> {
    let mut found = Vec::new();
    let named = if call.function.starts_with("sys.") { call.items.first() } else { None };
    let named = named.map(|&place| texts(project, place)).unwrap_or_default();
    // Only what the first argument names for certain.
    let named = match named.as_slice() {
        [one] if one.is_sure => Some(one.text.as_str()),
        _ => None,
    };
    for (function, command, (rank, name), must) in CHECKED {
        if function != call.function || (command.is_some() && command != named) {
            continue;
        }
        let Some(&item) = call.items.get(rank) else { continue };
        let places = name.map_or_else(|| vec![item], |name| field(project, item, name));
        for one in places.into_iter().flat_map(|place| texts(project, place)) {
            let Some(reason) = must.reason(&one.text) else { continue };
            // What a file holds is not read: its name only lets think that it is no sound of the engine.
            let is_sure = one.is_sure && must != Must::BePlayed;
            let call = command.map_or_else(|| function.to_owned(), |command| format!("{function}(\"{command}\", …)"));
            let Named { file, line, text, .. } = one;
            found.push(Refused { file, line, call, text, reason, is_sure });
        }
    }
    found
}

/// Whether each step of `path` has a name of its own: neither nothing, nor `.`, nor `..`.
fn is_plain(path: &str) -> bool {
    path.split('/').all(|step| !matches!(step, "" | "." | ".."))
}

/// Whether `path` is an address, `https://…`.
pub(in crate::model) fn is_address(path: &str) -> bool {
    let is_scheme = |scheme: &str| scheme.len() > 1 && scheme.bytes().all(|byte| byte.is_ascii_alphanumeric());
    path.split_once("://").is_some_and(|(scheme, _)| is_scheme(scheme))
}

/// Whether the text, as it is written, holds the end of a line: a true one, or `\n`.
fn holds_line_end(text: &str) -> bool {
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        let is_escaped = letter == '\\';
        let read = if is_escaped { letters.next() } else { Some(letter) };
        if matches!(read, Some('\n' | '\r')) || (is_escaped && matches!(read, Some('n' | 'r'))) {
            return true;
        }
    }
    false
}

impl Must {
    /// Why the engine refuses `text`, if it does.
    fn reason(self, text: &str) -> Option<&'static str> {
        let lower = text.to_ascii_lowercase();
        let is_named = |letter: char| letter.is_alphanumeric() || "_-./".contains(letter);
        let (is_right, reason) = match self {
            Self::BeBeside => (
                is_plain(text),
                "is not in the folder of the logic: write a path from there, without `..` nor a first `/`",
            ),
            Self::BeInData => (
                is_plain(text) && text.chars().all(is_named),
                "is not a name in the folder that the engine keeps for the scene: write letters, digits, `_`, `-`, `.` and \
                 folders inside, without `..` nor a first `/`",
            ),
            Self::StayInside => (
                !text.is_empty() && text.split('/').all(|step| step != ".."),
                "leads out of the folder of the scene: write a path inside it, without `..`",
            ),
            Self::BeModule => (
                is_module_name(text),
                "is not a module that the engine looks for: it takes a file from the folder of the logic, without `..`, \
                 a first `/` nor an extension",
            ),
            Self::BeOnThisMachine => {
                (!is_address(text), "is an address: the engine only plays a file of this machine, download it first")
            }
            Self::EndWith(end) => (lower.ends_with(end), "is not named `.wav`, the only kind that the engine records"),
            Self::BePlayed => (
                !UNPLAYED.iter().any(|end| lower.ends_with(end)),
                "is neither a WAV nor an Ogg Vorbis file by its name",
            ),
            Self::BeInput => (
                !lower.ends_with(".monitor"),
                "is what a loudspeaker plays: the engine only opens a microphone, take one from `microphone.devices()`",
            ),
            Self::BeOneLine => {
                (!holds_line_end(text), "holds several lines: `say` takes one command, call it once for each")
            }
        };
        (!is_right).then_some(reason)
    }
}

/// What the logic gives to an event and that does not reach the one who listens.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::model) enum Given {
    /// Every name and how many values without a name; nothing when it cannot be read whole.
    Values(Option<(Vec<String>, usize)>),
    /// A function, or a table too deep: it becomes `nil`.
    Lost(&'static str),
}

/// An event sent by the logic with a table, or with nothing.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::model) struct Sent {
    pub file: usize,
    pub line: usize,
    pub event: String,
    pub given: Given,
}

/// How many tables, one in the other, an event carries.
const DEEPEST: usize = 6;

/// The events that the logic of `project` sends under a name that it writes.
pub(in crate::model) fn sent(project: &Project<'_, '_>) -> Vec<Sent> {
    let mut found = Vec::new();
    for call in engine_calls(project).into_iter().filter(|call| call.function == "emit") {
        let Some((&name, values)) = call.items.split_first() else { continue };
        let named = texts(project, name);
        let [Named { text, is_sure: true, .. }] = named.as_slice() else { continue };
        let sent = |line: usize, given: Given| Sent { file: call.file, line, event: text.clone(), given };
        let Some(&value) = values.first() else {
            found.push(sent(call.line, Given::Values(Some((Vec::new(), 0)))));
            continue;
        };
        found.extend(lost(project, value, 0).into_iter().map(|(what, line)| sent(line, Given::Lost(what))));
        let is_table = |code: &LuauCode<'_>| code.text(value.from) == "{" && code.skip(value.from) == value.to;
        if project.code(value.file).is_some_and(is_table) {
            found.push(sent(call.line, Given::Values(values_of(project, value))));
        }
    }
    found
}

/// What the table written at `place` holds: its names, and how many values without a name.
fn values_of(project: &Project<'_, '_>, place: Place) -> Option<(Vec<String>, usize)> {
    let mut names = Vec::new();
    let mut ranks = 0;
    for entry in project.entries((place.file, place.from)) {
        match entry.key {
            Key::Name(name) => names.push(name.to_owned()),
            // The last one may give several: `{ f() }`.
            Key::Rank if project.is_several(entry.place) => return None,
            Key::Rank => ranks += 1,
            Key::Other => return None,
        }
    }
    Some((names, ranks))
}

/// What the value written at `place`, inside `depth` tables, holds that no event carries.
fn lost(project: &Project<'_, '_>, place: Place, depth: usize) -> Vec<(&'static str, usize)> {
    let Some(code) = project.code(place.file) else { return Vec::new() };
    match code.text(place.from) {
        "function" => vec![("a function", code.line(place.from))],
        "{" if depth == DEEPEST => vec![("a table inside six others", code.line(place.from))],
        "{" => {
            let entries = project.entries((place.file, place.from));
            entries.iter().flat_map(|entry| lost(project, entry.place, depth + 1)).collect()
        }
        _ => Vec::new(),
    }
}
