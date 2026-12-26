//! The commands of a shell script: their words without quotes, which one reads the output of which,
//! and the commands that a word holds (`$(…)`, `` `…` ``, `<(…)`). What a here-document holds is data.

use crate::core::script::shell_states;

/// One command of a script.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Command {
    /// Its first line, from 1.
    pub line: usize,
    pub words: Vec<Word>,
    /// It reads what the command before it writes.
    pub is_piped: bool,
    /// Whether it is a command cannot be told for sure.
    pub in_doubt: bool,
}

/// One word of a command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Word {
    /// What is written, without its quotes; the commands it holds are left out (`$()`, `<()`).
    pub text: String,
    /// The commands whose output it holds.
    pub commands: Vec<Command>,
    /// The file of a redirection.
    pub is_target: bool,
}

impl Command {
    /// The command `program` started with `arguments`, not through a shell.
    pub(crate) fn started(line: usize, program: &str, arguments: impl IntoIterator<Item = String>) -> Self {
        let words = std::iter::once(program.to_owned()).chain(arguments);
        let words = words.map(|text| Word { text, ..Word::default() }).collect();
        Self { line, words, ..Self::default() }
    }
}

/// The commands of the shell script `text`, in order.
pub(crate) fn commands(text: &str) -> Vec<Command> {
    let states = shell_states(text);
    let mut kept = Vec::with_capacity(text.len());
    for (line, state) in text.split('\n').zip(&states) {
        if !state.is_document {
            kept.extend(line.chars());
        }
        kept.push('\n');
    }
    let in_doubt = states.iter().map(|state| state.in_doubt).collect();
    Reader { letters: kept, position: 0, line: 1, in_doubt }.commands(None)
}

/// Reads a script from its first letter to its last.
struct Reader {
    letters: Vec<char>,
    position: usize,
    line: usize,
    /// For each line, whether what it holds cannot be told.
    in_doubt: Vec<bool>,
}

impl Reader {
    /// The letter `ahead` letters further.
    fn letter(&self, ahead: usize) -> Option<char> {
        self.letters.get(self.position + ahead).copied()
    }

    fn take(&mut self) -> Option<char> {
        let letter = self.letter(0)?;
        self.position += 1;
        self.line += usize::from(letter == '\n');
        Some(letter)
    }

    fn skip(&mut self, count: usize) {
        for _ in 0..count {
            self.take();
        }
    }

    /// Whether the letters to come start with `expected`.
    fn is_at(&self, expected: &str) -> bool {
        expected.chars().enumerate().all(|(ahead, letter)| self.letter(ahead) == Some(letter))
    }

    fn started(&self, is_piped: bool) -> Command {
        let in_doubt = self.in_doubt.get(self.line - 1).copied().unwrap_or(true);
        Command { line: self.line, words: Vec::new(), is_piped, in_doubt }
    }

    /// The commands up to `end`, which is taken, or up to the end of the script.
    fn commands(&mut self, end: Option<char>) -> Vec<Command> {
        let mut found = Vec::new();
        let mut current = self.started(false);
        let mut depth = 0_usize;
        let mut is_target = false;
        while let Some(letter) = self.letter(0) {
            if Some(letter) == end && depth == 0 {
                self.take();
                break;
            }
            match letter {
                '\\' if self.letter(1) == Some('\n') => self.skip(2),
                '#' => {
                    while self.letter(0).is_some_and(|next| next != '\n') {
                        self.take();
                    }
                }
                '<' | '>' if self.letter(1) != Some('(') => {
                    self.redirection(&mut current);
                    is_target = true;
                }
                '&' if self.letter(1) == Some('>') => {
                    self.redirection(&mut current);
                    is_target = true;
                }
                '\n' | ';' | '&' | '|' | '(' | ')' => {
                    let is_pipe = letter == '|' && self.letter(1) != Some('|');
                    // `curl … |`, then the next line or `( sh )`.
                    let is_awaited = matches!(letter, '\n' | '(') && current.words.is_empty() && current.is_piped;
                    depth = match letter {
                        '(' => depth + 1,
                        ')' => depth.saturating_sub(1),
                        _ => depth,
                    };
                    let is_double = matches!(letter, '|' | '&') && matches!(self.letter(1), Some('|' | '&'));
                    self.skip(1 + usize::from(is_double));
                    let next = self.started(is_pipe || is_awaited);
                    let ended = std::mem::replace(&mut current, next);
                    found.extend(Some(ended).filter(|command| !command.words.is_empty()));
                    is_target = false;
                }
                _ if letter.is_whitespace() => self.skip(1),
                _ => {
                    if current.words.is_empty() {
                        current = self.started(current.is_piped);
                    }
                    let word = self.word(end);
                    current.words.push(Word { is_target, ..word });
                    is_target = false;
                }
            }
        }
        found.extend(Some(current).filter(|command| !command.words.is_empty()));
        found
    }

    /// Takes the marks of a redirection, and the number before them (`2>`).
    fn redirection(&mut self, command: &mut Command) {
        let is_after_number = self.position.checked_sub(1).and_then(|before| self.letters.get(before));
        let is_number = |word: &Word| !word.text.is_empty() && word.text.chars().all(|letter| letter.is_ascii_digit());
        if is_after_number.is_some_and(char::is_ascii_digit) && command.words.last().is_some_and(is_number) {
            command.words.pop();
        }
        while self.letter(0).is_some_and(|letter| "<>&|".contains(letter)) && !self.is_at("<(") && !self.is_at(">(") {
            self.take();
        }
    }

    /// The word that starts here, inside commands that `end` closes.
    fn word(&mut self, end: Option<char>) -> Word {
        let mut word = Word::default();
        if self.is_at("<(") || self.is_at(">(") {
            word.text.extend(self.take());
            self.take();
            word.commands = self.commands(Some(')'));
            word.text.push_str("()");
        }
        while let Some(letter) = self.letter(0) {
            match letter {
                '`' if end == Some('`') => break,
                '\'' => {
                    self.take();
                    while let Some(letter) = self.take().filter(|&letter| letter != '\'') {
                        word.text.push(letter);
                    }
                }
                '"' => {
                    self.take();
                    self.quoted(&mut word, end);
                }
                '\\' => {
                    self.take();
                    word.text.extend(self.take().filter(|&letter| letter != '\n'));
                }
                '$' | '`' => self.expansion(&mut word),
                _ if letter.is_whitespace() || ";&|<>()".contains(letter) => break,
                _ => word.text.extend(self.take()),
            }
        }
        word
    }

    /// Adds to `word` what is between two `"`, the first one taken.
    fn quoted(&mut self, word: &mut Word, end: Option<char>) {
        while let Some(letter) = self.letter(0) {
            match letter {
                '"' => {
                    self.take();
                    return;
                }
                '\\' => {
                    self.take();
                    let next = self.take();
                    if !matches!(next, Some('"' | '\\' | '$' | '`' | '\n')) {
                        word.text.push('\\');
                    }
                    word.text.extend(next.filter(|&letter| letter != '\n'));
                }
                '`' if end == Some('`') => return,
                '$' | '`' => self.expansion(word),
                _ => word.text.extend(self.take()),
            }
        }
    }

    /// Adds to `word` the `$…` or the `` `…` `` that starts here.
    fn expansion(&mut self, word: &mut Word) {
        if self.is_at("$((") {
            self.enclosed(word, '(', ')');
        } else if self.is_at("$(") || self.is_at("`") {
            let end = if self.is_at("`") { '`' } else { ')' };
            self.skip(if end == '`' { 1 } else { 2 });
            word.commands.extend(self.commands(Some(end)));
            word.text.push_str("$()");
        } else if self.is_at("${") {
            self.enclosed(word, '{', '}');
        } else {
            word.text.extend(self.take());
        }
    }

    /// Adds to `word` all the letters up to the `close` of the first `open`.
    fn enclosed(&mut self, word: &mut Word, open: char, close: char) {
        let mut depth = 0_usize;
        while let Some(letter) = self.take() {
            word.text.push(letter);
            if letter == open {
                depth += 1;
            } else if letter == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return;
                }
            }
        }
    }
}
