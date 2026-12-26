//! The lines of a script that count for a proof: comments and blank lines removed where the text
//! can be told apart from them. In doubt, a line is kept as it is.

use std::collections::VecDeque;

/// The comment syntax of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Shell,
    /// As a shell, without here-documents; `\'` is escaped in `'…'`.
    Fish,
    Python,
    /// Another interpreter: its comments cannot be told, every line counts.
    Other,
}

/// What is open at a point of a script, one inside the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Context {
    /// `'…'`, without escapes (shell).
    Raw,
    /// `'…'` or `"…"`, with escapes; `formatted`: an f-string (Python).
    Quoted { quote: char, formatted: bool },
    /// `"""…"""` or `'''…'''` (Python).
    Triple { quote: char, formatted: bool },
    /// `{…}` in an f-string (Python).
    Field,
    /// `${…}` (shell).
    Parameter,
    /// `$(…)` (shell).
    Substitution,
    /// `(…)` (shell).
    Group,
    /// `` `…` `` (shell).
    Backquoted,
}

impl Context {
    /// Whether commands are read there, thus comments too.
    const fn holds_commands(self) -> bool {
        matches!(self, Self::Substitution | Self::Group | Self::Backquoted)
    }
}

/// A here-document waiting for its closing word.
#[derive(Debug)]
struct Document {
    end: String,
    /// `<<-`: tabulations before the closing word are ignored.
    indented: bool,
}

/// What a line leaves to the next ones.
#[derive(Debug, Default)]
struct State {
    open: Vec<Context>,
    documents: VecDeque<Document>,
    continued: bool,
    /// Something that cannot be told for sure was met: every line counts from there on.
    in_doubt: bool,
}

impl State {
    /// Whether the text read is not commands: a string, a `${…}`.
    fn is_in_text(&self) -> bool {
        self.open.iter().any(|context| !context.holds_commands())
    }
}

/// `(number, text)` of each line of the script `text` that counts; `extension`, that of its name,
/// tells the language when there is no first line `#!`.
#[must_use]
pub fn counted_lines(text: &str, extension: &str) -> Vec<(usize, String)> {
    let language = language_of(text, extension);
    let mut state = State::default();
    let mut lines = Vec::new();
    for (number, line) in (1..).zip(text.split('\n')) {
        if language == Language::Other || state.in_doubt || (number == 1 && line.starts_with("#!")) {
            lines.push((number, line.trim_end().to_owned()));
            continue;
        }
        if let Some(document) = state.documents.front() {
            let closing = if document.indented { line.trim_start_matches('\t') } else { line };
            if closing == document.end {
                state.documents.pop_front();
            }
            lines.push((number, line.to_owned()));
            continue;
        }
        let began_inside = state.is_in_text() || state.continued;
        let comment = read_line(line, language, &mut state);
        if state.in_doubt {
            lines.push((number, line.trim_end().to_owned()));
            continue;
        }
        let odd_backslashes = (line.len() - line.trim_end_matches('\\').len()) % 2 == 1;
        state.continued = comment.is_none() && odd_backslashes;
        let ends_inside = state.is_in_text() || state.continued;
        let (code, said) = comment.and_then(|start| line.split_at_checked(start)).unwrap_or((line, ""));
        let directive = said.contains("pleamar-lint: allow") || (code.trim().is_empty() && said.contains("shellcheck"));
        let mut kept = if directive || began_inside { line } else { code };
        // Indentation is part of a Python program.
        if !began_inside && language != Language::Python {
            kept = kept.trim_start();
        }
        if !ends_inside {
            kept = kept.trim_end();
        }
        if began_inside || ends_inside || !kept.is_empty() {
            lines.push((number, kept.to_owned()));
        }
    }
    lines
}

/// Whether the script `text`, whose name has `extension`, is read as a shell (not fish).
#[must_use]
pub fn is_shell(text: &str, extension: &str) -> bool {
    let is_script = text.starts_with("#!") || matches!(extension, "sh" | "bash");
    is_script && language_of(text, extension) == Language::Shell
}

/// What is known of one line of a shell script.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ShellLine {
    /// Where its comment starts.
    pub comment: Option<usize>,
    /// Its end is inside a text or a `${…}`.
    pub ends_in_text: bool,
    /// It belongs to a here-document, or closes it.
    pub is_document: bool,
    /// What it holds cannot be told.
    pub in_doubt: bool,
}

/// For each line of the shell script `text`, where its comment starts and whether its end belongs
/// to a text (string, here-document and its closing word) or cannot be told: it must be kept.
#[must_use]
pub fn shell_lines(text: &str) -> Vec<(Option<usize>, bool)> {
    let keeps_end = |line: &ShellLine| line.ends_in_text || line.is_document || line.in_doubt;
    shell_states(text).iter().map(|line| (line.comment, keeps_end(line))).collect()
}

/// What is known of each line of the shell script `text`.
pub(crate) fn shell_states(text: &str) -> Vec<ShellLine> {
    let mut state = State::default();
    text.split('\n')
        .map(|whole| {
            let line = whole.strip_suffix('\r').unwrap_or(whole);
            if state.in_doubt {
                return ShellLine { in_doubt: true, ..ShellLine::default() };
            }
            if let Some(document) = state.documents.front() {
                let closing = if document.indented { line.trim_start_matches('\t') } else { line };
                if closing == document.end {
                    state.documents.pop_front();
                }
                return ShellLine { is_document: true, ..ShellLine::default() };
            }
            let comment = read_line(line, Language::Shell, &mut state);
            let odd_backslashes = (line.len() - line.trim_end_matches('\\').len()) % 2 == 1;
            state.continued = comment.is_none() && odd_backslashes;
            ShellLine { comment, ends_in_text: state.is_in_text(), is_document: false, in_doubt: state.in_doubt }
        })
        .collect()
}

fn language_of<'text>(text: &'text str, extension: &str) -> Language {
    let Some(first) = text.lines().next().and_then(|line| line.strip_prefix("#!")) else {
        return match extension {
            "py" => Language::Python,
            "fish" => Language::Fish,
            _ => Language::Shell,
        };
    };
    let mut words = first.split_whitespace();
    let name = |word: &'text str| word.rsplit('/').next();
    let mut program = words.next().and_then(name).unwrap_or_default();
    if program == "env" {
        program = words.find(|word| !word.starts_with('-')).and_then(name).unwrap_or_default();
    }
    match program {
        "sh" | "bash" | "dash" | "ash" | "zsh" | "ksh" => Language::Shell,
        "fish" => Language::Fish,
        other if other.starts_with("python") => Language::Python,
        _ => Language::Other,
    }
}

/// Follows what a line opens and closes; gives where its comment starts.
fn read_line(line: &str, language: Language, state: &mut State) -> Option<usize> {
    if language == Language::Python { read_python(line, state) } else { read_shell(line, language, state) }
}

fn read_shell(line: &str, language: Language, state: &mut State) -> Option<usize> {
    // After a `\` at the end of a line, a `#` may be the middle of a word.
    let mut previous = if state.continued { '\\' } else { ' ' };
    let mut letters = line.char_indices().peekable();
    while let Some((index, letter)) = letters.next() {
        let rest = line.get(index..).unwrap_or_default();
        let context = state.open.last().copied();
        let in_commands = context.is_none_or(Context::holds_commands);
        if context == Some(Context::Raw) {
            if letter == '\'' {
                state.open.pop();
            }
            previous = letter;
            continue;
        }
        if letter == '\\' {
            // In `` `…` ``, a backslash is removed before the commands are read.
            state.in_doubt |= state.open.contains(&Context::Backquoted);
            letters.next();
            previous = letter;
            continue;
        }
        let mut seen = letter;
        match (letter, context) {
            (_, Some(Context::Quoted { quote, .. })) if letter == quote => {
                state.open.pop();
            }
            ('$', _)
                if rest.starts_with("$(") && context != Some(Context::Quoted { quote: '\'', formatted: false }) =>
            {
                state.open.push(Context::Substitution);
                letters.next();
                seen = '(';
            }
            (_, Some(Context::Quoted { quote: '\'', .. })) => {}
            ('$', _) if rest.starts_with("${") => {
                state.open.push(Context::Parameter);
                letters.next();
            }
            ('`', Some(Context::Backquoted)) => {
                state.open.pop();
                seen = '\\';
            }
            ('`', _) if language == Language::Shell => state.open.push(Context::Backquoted),
            (_, Some(Context::Quoted { .. })) => {}
            // Whether `'` is a quote in `"${…}"` depends on the operator.
            ('\'', Some(Context::Parameter)) if state.open.len() > 1 => state.in_doubt = true,
            ('\'', _) if language == Language::Shell && previous != '$' => state.open.push(Context::Raw),
            ('"' | '\'', _) => state.open.push(Context::Quoted { quote: letter, formatted: false }),
            // A comment hides a closing `` ` ``, and `(#` is a pattern in zsh.
            ('#', _) if in_commands && (previous.is_whitespace() || ";&|()".contains(previous)) => {
                if previous == '(' || state.open.contains(&Context::Backquoted) {
                    state.in_doubt = true;
                    return None;
                }
                return Some(index);
            }
            ('(', _) if in_commands => state.open.push(Context::Group),
            ('}', Some(Context::Parameter)) | (')', Some(Context::Group)) => {
                state.open.pop();
            }
            (')', Some(Context::Substitution)) => {
                state.open.pop();
                // `$(a)#b` is one word.
                seen = '\\';
            }
            // The `)` of a `case` closes nothing.
            ('c', Some(_)) if in_commands && !previous.is_alphanumeric() && is_word(rest, "case") => {
                state.in_doubt = true;
            }
            ('<', _) if in_commands && language == Language::Shell && previous != '<' => {
                state.documents.extend(document_of(rest));
            }
            _ => {}
        }
        previous = seen;
    }
    None
}

/// Whether `text` starts with the whole word `word`.
fn is_word(text: &str, word: &str) -> bool {
    text.strip_prefix(word).is_some_and(|after| !after.starts_with(|next: char| next.is_alphanumeric() || next == '_'))
}

fn read_python(line: &str, state: &mut State) -> Option<usize> {
    let mut skipped_to = 0;
    for (index, letter) in line.char_indices() {
        if index < skipped_to {
            continue;
        }
        let rest = line.get(index..).unwrap_or_default();
        let is_triple = |quote: char| rest.chars().take(3).filter(|&next| next == quote).count() == 3;
        match state.open.last().copied() {
            None => match letter {
                '#' => return Some(index),
                '"' | '\'' => {
                    let start = line.get(..index).unwrap_or_default();
                    let prefix = start.rsplit(|before: char| !before.is_ascii_alphabetic()).next().unwrap_or_default();
                    let formatted = prefix.contains(['f', 'F', 't', 'T']);
                    if is_triple(letter) {
                        state.open.push(Context::Triple { quote: letter, formatted });
                        skipped_to = index + 3;
                    } else {
                        state.open.push(Context::Quoted { quote: letter, formatted });
                    }
                }
                _ => {}
            },
            Some(Context::Field) => {
                // Since Python 3.12, the quote of the string may be used again in its fields.
                let is_end = state.open.iter().any(|context| match *context {
                    Context::Quoted { quote, .. } => letter == quote,
                    Context::Triple { quote, .. } => is_triple(quote),
                    _ => false,
                });
                state.in_doubt |= is_end;
                match letter {
                    '{' => state.open.push(Context::Field),
                    '}' => {
                        state.open.pop();
                    }
                    _ => {}
                }
            }
            Some(Context::Quoted { formatted, .. } | Context::Triple { formatted, .. }) => {
                let closed = match state.open.last() {
                    Some(&Context::Quoted { quote, .. }) if letter == quote => 1,
                    Some(&Context::Triple { quote, .. }) if is_triple(quote) => 3,
                    _ => 0,
                };
                if closed > 0 {
                    state.open.pop();
                    skipped_to = index + closed;
                } else if letter == '\\' {
                    // The character after a backslash is plain text.
                    skipped_to = rest.char_indices().nth(2).map_or(line.len(), |(next, _)| index + next);
                } else if formatted && rest.starts_with("{{") {
                    skipped_to = index + 2;
                } else if formatted && letter == '{' {
                    state.open.push(Context::Field);
                }
            }
            Some(_) => {}
        }
    }
    None
}

/// The here-document that `rest`, starting with `<<`, opens; `None` for `<<<`.
fn document_of(rest: &str) -> Option<Document> {
    let after = rest.strip_prefix("<<")?;
    if after.starts_with('<') {
        return None;
    }
    let (after, indented) = after.strip_prefix('-').map_or((after, false), |after| (after, true));
    let word: String = after
        .trim_start()
        .chars()
        .take_while(|&letter| !letter.is_whitespace() && !";&|()<>".contains(letter))
        .collect();
    let is_cut = word.chars().filter(|letter| "\"'".contains(*letter)).count() % 2 == 1;
    // A closing word with a space in it is not looked for: no line equals a line feed.
    let end = if is_cut { "\n".to_owned() } else { word.replace(['"', '\'', '\\'], "") };
    (!end.is_empty()).then_some(Document { end, indented })
}
