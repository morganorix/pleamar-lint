//! The lines of a script that count for a proof: comments and blank lines removed where the text
//! can be told apart from them. In doubt, a line is kept as it is.

use std::collections::VecDeque;

/// The comment syntax of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Shell,
    Python,
    /// Another interpreter: its comments cannot be told, every line counts.
    Other,
}

/// A string left open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    /// `'…'`, without escapes (shell).
    Raw,
    /// `'…'` or `"…"`, with escapes.
    Escaped(char),
    /// `"""…"""` or `'''…'''` (Python).
    Triple(char),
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
    quote: Option<Quote>,
    documents: VecDeque<Document>,
    continued: bool,
}

/// `(number, text)` of each line of the script `text` that counts; `python` says what its name
/// says when it has no first line `#!`.
#[must_use]
pub fn counted_lines(text: &str, python: bool) -> Vec<(usize, String)> {
    let language = language_of(text, python);
    let mut state = State::default();
    let mut lines = Vec::new();
    for (number, line) in (1..).zip(text.split('\n')) {
        if language == Language::Other || (number == 1 && line.starts_with("#!")) {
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
        let began_inside = state.quote.is_some() || state.continued;
        let comment = read_line(line, language, &mut state);
        let odd_backslashes = (line.len() - line.trim_end_matches('\\').len()) % 2 == 1;
        state.continued = comment.is_none() && odd_backslashes;
        let ends_inside = state.quote.is_some() || state.continued;
        let (code, said) = comment.and_then(|start| line.split_at_checked(start)).unwrap_or((line, ""));
        let directive = said.contains("pleamar-lint: allow") || (code.trim().is_empty() && said.contains("shellcheck"));
        let mut kept = if directive || began_inside { line } else { code };
        // Indentation is part of a Python program.
        if !began_inside && language == Language::Shell {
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

fn language_of<'text>(text: &'text str, python: bool) -> Language {
    let Some(first) = text.lines().next().and_then(|line| line.strip_prefix("#!")) else {
        return if python { Language::Python } else { Language::Shell };
    };
    let mut words = first.split_whitespace();
    let name = |word: &'text str| word.rsplit('/').next();
    let mut program = words.next().and_then(name).unwrap_or_default();
    if program == "env" {
        program = words.find(|word| !word.starts_with('-')).and_then(name).unwrap_or_default();
    }
    match program {
        "sh" | "bash" | "dash" | "ash" | "zsh" | "ksh" | "fish" => Language::Shell,
        other if other.starts_with("python") => Language::Python,
        _ => Language::Other,
    }
}

/// Follows the strings and here-documents of a line; gives where its comment starts.
fn read_line(line: &str, language: Language, state: &mut State) -> Option<usize> {
    let shell = language == Language::Shell;
    let mut previous = ' ';
    let (mut escaped, mut skipped_to) = (false, 0);
    for (index, letter) in line.char_indices() {
        // The character after a backslash is plain text; `previous` stays the backslash.
        if escaped || index < skipped_to {
            escaped = false;
            continue;
        }
        let rest = line.get(index..).unwrap_or_default();
        let triple = |quote: char| rest.chars().take(3).filter(|&next| next == quote).count() == 3;
        // A here-document may open inside `"$( … )"`.
        let substituted =
            state.quote == Some(Quote::Escaped('"')) && line.get(..index).is_some_and(|start| start.contains("$("));
        if shell
            && (state.quote.is_none() || substituted)
            && previous != '<'
            && let Some(document) = document_of(rest)
        {
            state.documents.push_back(document);
        }
        match state.quote {
            None => match letter {
                '#' if !shell || previous.is_whitespace() || ";&|()".contains(previous) => return Some(index),
                '\\' => escaped = true,
                '"' | '\'' if !shell && triple(letter) => {
                    state.quote = Some(Quote::Triple(letter));
                    skipped_to = index + 3;
                }
                '\'' if shell && previous != '$' => state.quote = Some(Quote::Raw),
                '"' | '\'' => state.quote = Some(Quote::Escaped(letter)),
                _ => {}
            },
            Some(Quote::Raw) if letter == '\'' => state.quote = None,
            Some(Quote::Escaped(_) | Quote::Triple(_)) if letter == '\\' => {
                escaped = true;
            }
            Some(Quote::Escaped(quote)) if letter == quote => state.quote = None,
            Some(Quote::Triple(quote)) if triple(quote) => {
                state.quote = None;
                skipped_to = index + 3;
            }
            Some(_) => {}
        }
        previous = letter;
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
    let end: String = after
        .trim_start()
        .chars()
        .take_while(|&letter| !letter.is_whitespace() && !";&|()<>".contains(letter))
        .filter(|&letter| !"\"'\\".contains(letter))
        .collect();
    (!end.is_empty()).then_some(Document { end, indented })
}
