//! `unsafe-script`: what a script does that lets others act on the machine. Three faults: a download
//! given to an interpreter (`curl … | sh`, `bash -c "$(curl …)"`, CWE-494), a download that does not
//! check who answers (`curl -k`, `wget --no-check-certificate`, CWE-295), a file that everyone may
//! write (`chmod 777`, `chmod o+w`, CWE-732). A doubt: an address in `http://`, which anyone on the
//! way can read and change (CWE-319). Another: what is typed in a secret field and given as an argument
//! (CWE-214).
//!
//! It reads the shell scripts, the scripts written in the Luau for a shell (`run("sh", { "-c", "…" })`),
//! the programs that the Luau starts itself (`run("curl", { … })`) and the `launch "…"` of the scenes.
//! An address of the machine itself (`localhost`, `127.0.0.1`) is no fault.
//!
//! Options: `runners` (the names of the functions that start a program, `["run", "spawn"]` by default).

use crate::core::path::extension;
use crate::core::plm::Kind;
use crate::core::script::is_shell;
use crate::core::shell::{Command, Redirection, Word, commands};
use crate::model::ReadFile;
use crate::model::facts::commands::{Interpreter, Script, launches, starts};
use crate::model::facts::engine_calls::engine_calls;
use crate::model::facts::luau_project::Project;
use crate::model::facts::typed_fields::{Marked, elements, handlers, typed_in};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::runner_names;
use crate::model::source::Source;
use core::net::Ipv4Addr;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "unsafe-script";

/// The words before the program of a command.
const BEFORE_PROGRAM: [&str; 18] = [
    "if", "then", "else", "elif", "do", "while", "until", "!", "{", "time", "exec", "command", "builtin", "nohup",
    "sudo", "doas", "env", "setsid",
];

/// The programs that download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Downloader {
    name: &'static str,
    /// The short options that take a value.
    valued: &'static str,
    /// The long options that take the next word.
    long_valued: &'static [&'static str],
    /// The options that accept any certificate.
    trusting: &'static [&'static str],
}

const DOWNLOADERS: [Downloader; 2] = [
    Downloader {
        name: "curl",
        valued: "AbcCdDeEFhHKmoPQrtTuUwxXyYz",
        long_valued: &[
            "--cacert",
            "--cert",
            "--connect-timeout",
            "--cookie",
            "--cookie-jar",
            "--data",
            "--data-binary",
            "--data-raw",
            "--data-urlencode",
            "--form",
            "--header",
            "--json",
            "--key",
            "--max-time",
            "--output",
            "--output-dir",
            "--proxy",
            "--referer",
            "--request",
            "--resolve",
            "--retry",
            "--retry-delay",
            "--unix-socket",
            "--upload-file",
            "--user",
            "--user-agent",
            "--write-out",
        ],
        trusting: &["-k", "--insecure"],
    },
    Downloader {
        name: "wget",
        valued: "aABDeIilloOPQRtTUwX",
        long_valued: &[
            "--header",
            "--output-document",
            "--output-file",
            "--post-data",
            "--post-file",
            "--directory-prefix",
            "--referer",
            "--timeout",
            "--tries",
            "--user-agent",
            "--user",
            "--password",
        ],
        trusting: &["--no-check-certificate"],
    },
];

/// The options of `find` that start the program after them.
const FIND_STARTS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];

/// What a command that downloads asks for.
#[derive(Debug, Default)]
struct Download<'command> {
    options: Vec<String>,
    addresses: Vec<&'command str>,
}

/// The program of `command`, without its folder, and the words after it.
fn invoked(command: &Command) -> Option<(&str, Vec<&Word>)> {
    let mut words = command.words.iter().filter(|word| word.redirection.is_none()).peekable();
    let mut is_prefixed = false;
    while let Some(word) = words.next() {
        let text = word.text.as_str();
        let is_assignment = text.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
        });
        if is_assignment {
            continue;
        }
        // `command -v name` only looks for a program.
        let is_search = text == "command"
            && words.peek().is_some_and(|next| next.text.starts_with('-') && next.text.contains(['v', 'V']));
        if BEFORE_PROGRAM.contains(&text) && !is_search {
            is_prefixed = true;
            continue;
        }
        if is_prefixed && text.starts_with('-') {
            // `sudo -u name program`
            if matches!(text, "-u" | "-g") {
                words.next();
            }
            continue;
        }
        return Some((text.rsplit('/').next().unwrap_or(text), words.collect()));
    }
    None
}

/// What `command` downloads, and with which program; nothing when it does not download.
fn download(command: &Command) -> Option<(Downloader, Download<'_>)> {
    let (name, words) = invoked(command)?;
    let downloader = *DOWNLOADERS.iter().find(|one| one.name == name)?;
    let mut found = Download::default();
    let mut is_value = false;
    for word in words {
        let text = word.text.as_str();
        if std::mem::take(&mut is_value) {
            continue;
        }
        if text.starts_with("--") {
            let (option, value) = text.split_once('=').unwrap_or((text, ""));
            found.addresses.extend(Some(value).filter(|value| option == "--url" && !value.is_empty()));
            is_value = option == text && downloader.long_valued.contains(&option);
            found.options.push(option.to_owned());
        } else if let Some(letters) = text.strip_prefix('-').filter(|letters| !letters.is_empty()) {
            let valued = letters.find(|letter| downloader.valued.contains(letter));
            let alone = letters.get(..valued.unwrap_or(letters.len())).unwrap_or_default();
            found.options.extend(alone.chars().map(|letter| format!("-{letter}")));
            is_value = valued.is_some_and(|at| at + 1 == letters.len());
        } else {
            found.addresses.push(text);
        }
    }
    Some((downloader, found))
}

/// The machine that `address` names, with its port left out.
fn host(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let whole = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let machine = whole.rsplit('@').next().unwrap_or_default();
    match machine.strip_prefix('[') {
        Some(inside) => inside.split(']').next().unwrap_or_default(),
        None => machine.split(':').next().unwrap_or_default(),
    }
}

/// Whether `address` is on the machine that runs the script.
fn is_local(address: &str) -> bool {
    let host = host(address);
    let is_own = |number: Ipv4Addr| number.is_loopback() || number.is_unspecified();
    matches!(host, "localhost" | "::1") || host.ends_with(".localhost") || host.parse().is_ok_and(is_own)
}

/// Whether `command` downloads from another machine, or may do so.
fn is_download(command: &Command) -> bool {
    download(command)
        .is_some_and(|(_, asked)| asked.addresses.is_empty() || !asked.addresses.iter().all(|one| is_local(one)))
}

/// Whether `word` holds the output of a download.
fn holds_download(word: &Word) -> bool {
    word.commands.iter().any(|command| is_download(command) || command.words.iter().any(holds_download))
}

/// Whether the program `name` runs what it reads, with `words` after it.
fn runs_input(name: &str, words: &[&Word]) -> bool {
    if matches!(name, "source" | ".") {
        return words.first().is_some_and(|word| word.text == "/dev/stdin");
    }
    let Some(interpreter) = Interpreter::named(name) else { return false };
    let mut is_value = false;
    for word in words {
        let text = word.text.as_str();
        if std::mem::take(&mut is_value) {
            continue;
        }
        if matches!(text, "-" | "-s" | "/dev/stdin") {
            return true;
        }
        // `sh -n` reads without running, `python -m json.tool` runs the module.
        let is_other = text == "-n" || interpreter.name == "python" && text.starts_with("-m");
        if interpreter.takes_script(text) || is_other || text == "--version" || !text.starts_with(['-', '+']) {
            return false;
        }
        is_value = Interpreter::is_valued(text);
    }
    true
}

/// Whether the program `name` runs a text among `words` that a download gives.
fn runs_download(name: &str, words: &[&Word]) -> bool {
    match name {
        "eval" => words.iter().any(|word| holds_download(word)),
        "source" | "." => words.first().is_some_and(|word| holds_download(word)),
        _ => {
            let Some(interpreter) = Interpreter::named(name) else { return false };
            let operand = words.iter().find(|word| !word.text.starts_with(['-', '+']));
            let is_file = operand.is_some_and(|word| word.text.starts_with("<()") && holds_download(word));
            let script = words.iter().position(|word| interpreter.takes_script(&word.text));
            is_file || script.and_then(|at| words.get(at + 1)).is_some_and(|word| holds_download(word))
        }
    }
}

/// Whether the mode `mode` of `chmod` lets everyone write; the shared folders, where each one only
/// removes its own files (`1777`), do not count.
fn is_open_to_all(mode: &str) -> bool {
    if !mode.is_empty() && mode.chars().all(|letter| ('0'..='7').contains(&letter)) {
        // The three low bits of an octal digit are the digit itself: `2` lets others write, `1` is sticky.
        let digits = mode.as_bytes();
        let has_bit = |digit: Option<&u8>, bit: u8| digit.is_some_and(|digit| digit & bit != 0);
        let special = digits.len().checked_sub(4).and_then(|at| digits.get(at));
        return has_bit(digits.last(), 2) && !has_bit(special, 1);
    }
    let is_open = |clause: &str| {
        let Some(at) = clause.find(['+', '-', '=']) else { return false };
        let (who, rights) = clause.split_at(at);
        let given = rights.split_inclusive(['+', '-', '=']).collect::<Vec<_>>();
        // Each piece ends with the mark of the next one.
        let gives_write = given.windows(2).any(|pair| {
            pair.first().is_some_and(|mark| mark.ends_with(['+', '=']))
                && pair.last().is_some_and(|rights| rights.contains('w'))
        });
        who.chars().all(|letter| "ugoa".contains(letter)) && who.contains(['o', 'a']) && gives_write
    };
    !mode.contains('t') && mode.split(',').any(is_open)
}

/// The mode that `chmod` receives among `words`.
fn mode<'words>(words: &[&'words Word]) -> Option<&'words str> {
    words.iter().map(|word| word.text.as_str()).find(|text| !text.starts_with('-'))
}

/// The commands that `find` starts, when `command` is one.
fn found_and_started(command: &Command) -> Vec<Command> {
    let Some(("find", words)) = invoked(command) else { return Vec::new() };
    let starts = words.iter().enumerate().filter(|(_, word)| FIND_STARTS.contains(&word.text.as_str()));
    let started = starts.map(|(at, _)| {
        let words = words.iter().skip(at + 1).take_while(|word| !matches!(word.text.as_str(), ";" | "+"));
        Command { words: words.map(|&word| word.clone()).collect(), is_piped: false, ..*command }
    });
    started.collect()
}

/// What to say of the commands `script`, one after the other.
fn faults(script: &[Command], found: &mut Vec<LineFinding>) {
    // The line of the download whose output the next command reads.
    let mut arriving = None;
    for command in script {
        for word in &command.words {
            faults(&word.commands, found);
        }
        faults(&found_and_started(command), found);
        let line = command.line;
        let mut fault = |line: usize, message: String| {
            found.push(if command.in_doubt {
                LineFinding::doubt(line, format!("{message}. Is it a command here?"))
            } else {
                LineFinding::new(line, message)
            });
        };
        if !command.is_piped {
            arriving = None;
        }
        let Some((name, words)) = invoked(command) else { continue };
        // `sh < <(curl …)`, `sh <<< "$(curl …)"`
        let is_read =
            command.words.iter().any(|word| word.redirection == Some(Redirection::Read) && holds_download(word));
        let is_run = runs_download(name, &words)
            || is_read && runs_input(name, &words)
            || command.words.first().is_some_and(|word| word.text == "$()" && holds_download(word));
        if let Some(line) = arriving.filter(|_| runs_input(name, &words)).or(is_run.then_some(line)) {
            let by = if name == "$()" { "the shell" } else { name };
            fault(
                line,
                format!(
                    "a download is run by `{by}` as it comes, whoever answers: save it in a file, compare its checksum with a written one, then run it"
                ),
            );
        }
        if is_download(command) {
            arriving = Some(line);
        }
        if name == "chmod"
            && let Some(mode) = mode(&words).filter(|mode| is_open_to_all(mode))
        {
            fault(
                line,
                format!(
                    "`chmod {mode}` lets every user of the machine write there: give the right to the owner only (`u+w`, `755`, `644`)"
                ),
            );
        }
        let Some((downloader, asked)) = download(command) else { continue };
        let is_all_local = !asked.addresses.is_empty() && asked.addresses.iter().all(|address| is_local(address));
        let trusting = asked.options.iter().find(|option| downloader.trusting.contains(&option.as_str()));
        if let Some(option) = trusting.filter(|_| !is_all_local) {
            fault(
                line,
                format!(
                    "`{name} {option}` accepts any certificate: another machine can answer in place of the right one. Remove it, or give the certificate to trust"
                ),
            );
        }
        let plain = asked.addresses.iter().find(|address| address.starts_with("http://") && !is_local(address));
        if let Some(address) = plain {
            found.push(LineFinding::doubt(line, format!(
                "`{name}` reaches `{}` in `http://`: what passes can be read and changed on the way. Does this address exist in `https://`?",
                host(address)
            )));
        }
    }
}

/// What to say of the shell script `text`, whose first line is the line `first` of its file.
fn faults_of(text: &str, first: usize, spans_lines: bool) -> Vec<LineFinding> {
    let mut found = Vec::new();
    faults(&commands(text), &mut found);
    for one in &mut found {
        one.line = if spans_lines { first + one.line - 1 } else { first };
    }
    found
}

/// What to say of the programs that the logic of `project` starts, by the number of its file.
fn faults_of_logic(project: &Project<'_, '_>, runners: &BTreeSet<String>) -> Vec<(usize, LineFinding)> {
    let mut found = Vec::new();
    for start in starts(project, runners) {
        for list in start.lists.iter().flatten() {
            let mut direct = Vec::new();
            let texts =
                list.items.iter().map(|&place| project.script_text(place).map_or_else(String::new, |(_, text)| text));
            faults(&[Command::started(start.line, &start.program, texts)], &mut direct);
            found.extend(direct.into_iter().map(|one| (start.file, one)));
        }
        let Some(interpreter) = start.interpreter().filter(|one| one.is_shell) else { continue };
        for script in start.scripts(project, interpreter) {
            let Script::Given { place, is_sure, .. } = script else { continue };
            let Some((at, text)) = project.script_text(place) else { continue };
            let Some(code) = project.code(at.file) else { continue };
            // Only a text in long brackets has the lines of the file.
            let is_long = code.text(at.from).starts_with('[');
            let said = faults_of(&text, code.line(at.from), is_long).into_iter();
            let asked = |one: LineFinding| {
                if is_sure || one.is_doubt() {
                    return one;
                }
                LineFinding::doubt(one.line, format!("{}. Is it this script that runs?", one.message))
            };
            found.extend(said.map(|one| (at.file, asked(one))));
        }
    }
    found
}

/// What to say of the programs that receive as an argument what is typed in one of the fields `secrets`.
fn typed_secrets(
    project: &Project<'_, '_>,
    runners: &BTreeSet<String>,
    secrets: &BTreeSet<&str>,
) -> Vec<(usize, LineFinding)> {
    if secrets.is_empty() {
        return Vec::new();
    }
    let handlers = handlers(project, &engine_calls(project));
    let mut found = Vec::new();
    for start in starts(project, runners) {
        let given = start.lists.iter().flatten().flat_map(|list| &list.items);
        let typed: BTreeSet<String> = given.flat_map(|&place| typed_in(project, &handlers, place)).collect();
        found.extend(typed.iter().filter(|name| secrets.contains(name.as_str())).map(|name| {
            let message = format!(
                "`{}` receives as an argument what is typed in the secret field `{name}`: any program of the machine can read the arguments of another. Can it be given on the input (`input = …`) instead?",
                start.program
            );
            (start.file, LineFinding::doubt(start.line, message))
        }));
    }
    found
}

/// Options of `unsafe-script`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsafeScriptOptions {
    /// Names of the functions or methods that start a program.
    pub runners: Option<Vec<String>>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnsafeScript {
    runners: BTreeSet<String>,
}

impl Configurable for UnsafeScript {
    type Options = UnsafeScriptOptions;

    fn configured(options: UnsafeScriptOptions) -> Result<Self, String> {
        Ok(Self { runners: runner_names(options.runners)? })
    }
}

impl Rule for UnsafeScript {
    fn level(&self) -> Level {
        Level::Critical
    }

    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for UnsafeScript {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let is_scene = |file: &&Arc<ReadFile<'files>>| extension(file.source().path) == Some("plm");
        let fields = reads.iter().filter(is_scene).flat_map(|file| elements(file.scene()));
        let secrets = fields.filter(Marked::is_secret).filter_map(|one| one.field()).collect();
        let typed = typed_secrets(&project, &self.runners, &secrets);
        let started = faults_of_logic(&project, &self.runners).into_iter().chain(typed);
        let mut findings: Vec<_> = started.filter_map(|(file, one)| Some((logic.get(file)?.0, one))).collect();
        for (index, file) in reads.iter().enumerate() {
            let source = file.source();
            match extension(source.path) {
                Some("luau") => {}
                Some("plm") => {
                    for (line, command) in launches(file.scene()) {
                        let Kind::Text { written, .. } = command else { continue };
                        findings.extend(faults_of(written, line, false).into_iter().map(|one| (index, one)));
                    }
                }
                other if is_shell(source.text, other.unwrap_or_default()) => {
                    findings.extend(faults_of(source.text, 1, true).into_iter().map(|one| (index, one)));
                }
                _ => {}
            }
        }
        // A script that two calls give is told once.
        findings.sort_by(|(left, one), (right, other)| {
            (left, one.line, &one.message).cmp(&(right, other.line, &other.message))
        });
        findings.dedup();
        findings
    }
}
