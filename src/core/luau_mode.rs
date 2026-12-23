//! The type checking mode of a Luau file, as luau-lsp 1.x reads it from the header of the file and
//! from the settings files (each behaviour here was seen with the program of `vendor/install.sh`).

use crate::core::luau::{Piece, pieces};

/// Deepest nesting of tables read in a settings file.
const DEPTH_LIMIT: usize = 32;

/// How luau-lsp checks a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `strict`.
    Strict,
    /// `nonstrict` (the default) or `nocheck`.
    Relaxed,
    /// A settings file says something that is not read here.
    Unknown,
}

/// The mode that the header of `text` gives: its first `--!strict`, `--!nonstrict` or `--!nocheck`
/// line comment before any code. `None` when the header says nothing.
#[must_use]
pub fn header_mode(text: &str) -> Option<Mode> {
    for (kind, piece) in pieces(text) {
        match kind {
            Piece::Comment => {
                let Some(body) = piece.strip_prefix("--!") else { continue };
                // A lone `\r` ends a comment too.
                let (said, after) = body.split_once('\r').unwrap_or((body, ""));
                match said.trim_end() {
                    "strict" => return Some(Mode::Strict),
                    "nonstrict" | "nocheck" => return Some(Mode::Relaxed),
                    _ if !after.trim().is_empty() => return None,
                    _ => {}
                }
            }
            Piece::Code if piece.chars().all(|letter| letter.is_ascii_whitespace() || letter == '\x0B') => {}
            _ => return None,
        }
    }
    None
}

/// The two syntaxes of the settings files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialect {
    /// `.luaurc` and `.robloxrc`: JSON with `//` comments, trailing commas and either quote.
    Json,
    /// `.config.luau`: a Luau file that returns a table.
    Luau,
}

/// A value of a settings file.
enum Value {
    Text(String),
    Table(Vec<(String, Value)>),
    Other,
}

/// What a `.luaurc` of content `text` (a `.robloxrc` when `roblox`) says of the mode: `None` when
/// it says nothing, [`Mode::Unknown`] when it is not read for sure.
#[must_use]
pub fn luaurc_mode(text: &str, roblox: bool) -> Option<Mode> {
    let mut reader = Reader { rest: text, dialect: Dialect::Json };
    let Some(Value::Table(entries)) = reader.value(0).filter(|_| reader.at_end()) else {
        return Some(Mode::Unknown);
    };
    let mut mode = None;
    for (key, value) in entries {
        match (key.as_str(), value) {
            ("languageMode", value) => mode = Some(named(&value)),
            ("language", Value::Table(language)) if roblox => {
                for (name, value) in language {
                    if name == "mode" {
                        mode = Some(named(&value));
                    }
                }
            }
            ("aliases" | "lint" | "lintErrors" | "typeErrors" | "globals", _) => {}
            _ => return Some(Mode::Unknown),
        }
    }
    mode
}

/// What a `.config.luau` of content `text` says of the mode. Only a file that returns a table written
/// out is read: any other one runs code, and gives [`Mode::Unknown`].
#[must_use]
pub fn config_luau_mode(text: &str) -> Option<Mode> {
    let mut reader = Reader { rest: text, dialect: Dialect::Luau };
    reader.skip();
    if reader.word() != "return" {
        return Some(Mode::Unknown);
    }
    let table = reader.value(0);
    reader.take(';');
    let Some(Value::Table(entries)) = table.filter(|_| reader.at_end()) else { return Some(Mode::Unknown) };
    let mut mode = None;
    for (_, value) in entries.into_iter().filter(|(key, _)| key == "luau") {
        let Value::Table(settings) = value else { return Some(Mode::Unknown) };
        for (name, value) in settings {
            if name == "languagemode" {
                mode = Some(named(&value));
            }
        }
    }
    mode
}

fn named(value: &Value) -> Mode {
    match value {
        Value::Text(name) if name == "strict" => Mode::Strict,
        Value::Text(name) if name == "nonstrict" || name == "nocheck" => Mode::Relaxed,
        _ => Mode::Unknown,
    }
}

/// Reads a settings file; `None` from a method means a text of no known shape.
struct Reader<'text> {
    rest: &'text str,
    dialect: Dialect,
}

impl<'text> Reader<'text> {
    /// Passes the blanks and the comments.
    fn skip(&mut self) {
        loop {
            self.rest = self.rest.trim_start_matches(|letter: char| letter.is_ascii_whitespace());
            let comment = match self.dialect {
                Dialect::Json if self.rest.starts_with("//") => self.rest.find('\n').unwrap_or(self.rest.len()),
                Dialect::Luau if self.rest.starts_with("--") => {
                    pieces(self.rest).next().map_or(0, |(_, piece)| piece.len())
                }
                _ => return,
            };
            self.rest = self.rest.get(comment..).unwrap_or_default();
        }
    }

    /// Passes `sign` when it comes next.
    fn take(&mut self, sign: char) -> bool {
        self.skip();
        let after = self.rest.strip_prefix(sign);
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    fn at_end(&mut self) -> bool {
        self.skip();
        self.rest.is_empty()
    }

    /// The letters, digits, `_`, `.` and `-` that come next.
    fn word(&mut self) -> &'text str {
        let end = self
            .rest
            .find(|letter: char| !(letter.is_ascii_alphanumeric() || "_.-".contains(letter)))
            .unwrap_or(self.rest.len());
        let (word, after) = self.rest.split_at_checked(end).unwrap_or((self.rest, ""));
        self.rest = after;
        word
    }

    /// A quoted string, as written: luau-lsp does not decode the keys of JSON, and Luau escapes are
    /// not read here.
    fn text(&mut self) -> Option<String> {
        self.skip();
        let quote = self.rest.chars().next().filter(|&letter| letter == '"' || letter == '\'')?;
        let body = self.rest.get(1..)?;
        let mut escaped = false;
        for (position, letter) in body.char_indices() {
            match letter {
                _ if escaped => escaped = false,
                '\\' if self.dialect == Dialect::Json => escaped = true,
                '\\' | '\n' => return None,
                _ if letter == quote => {
                    self.rest = body.get(position + 1..)?;
                    return body.get(..position).map(str::to_owned);
                }
                _ => {}
            }
        }
        None
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEPTH_LIMIT {
            return None;
        }
        if self.take('{') {
            return self.table(depth + 1);
        }
        if self.dialect == Dialect::Json && self.take('[') {
            while !self.take(']') {
                self.value(depth + 1)?;
                if !self.take(',') {
                    return self.take(']').then_some(Value::Other);
                }
            }
            return Some(Value::Other);
        }
        if self.rest.starts_with(['"', '\'']) {
            return self.text().map(Value::Text);
        }
        let word = self.word();
        let is_constant = matches!(word, "true" | "false" | "nil" | "null") || word.parse::<f64>().is_ok();
        is_constant.then_some(Value::Other)
    }

    /// The entries of a table whose `{` is passed. The values of a Luau list have an empty key.
    fn table(&mut self, depth: usize) -> Option<Value> {
        let mut entries = Vec::new();
        while !self.take('}') {
            let key = match self.dialect {
                Dialect::Json => {
                    let key = self.text()?;
                    self.take(':').then_some(key)?
                }
                Dialect::Luau => self.luau_key()?,
            };
            entries.push((key, self.value(depth)?));
            let separated = self.take(',') || (self.dialect == Dialect::Luau && self.take(';'));
            if !separated {
                self.take('}').then_some(())?;
                break;
            }
        }
        Some(Value::Table(entries))
    }

    /// `name =` or `["name"] =`; empty for a value of a list.
    fn luau_key(&mut self) -> Option<String> {
        if self.take('[') {
            let key = self.text()?;
            return (self.take(']') && self.take('=')).then_some(key);
        }
        let before = self.rest;
        let name = self.word();
        if !name.is_empty() && self.take('=') {
            return Some(name.to_owned());
        }
        self.rest = before;
        Some(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_ends_at_the_first_code() {
        for text in ["--!strict", "-- a\n\n--[[ b\n]]\n  --!strict \r\n", "--!native\n--!strict\n--!nocheck"] {
            assert_eq!(header_mode(text), Some(Mode::Strict), "{text:?}");
        }
        for text in ["", "x = 1\n--!strict", "--! strict", "---!strict", "--[[!strict]]", "--!strict yes"] {
            assert_eq!(header_mode(text), None, "{text:?}");
        }
        assert_eq!(header_mode("\u{feff}--!strict"), None);
        assert_eq!(header_mode("--!nonstrict\n--!strict"), Some(Mode::Relaxed));
    }

    #[test]
    fn a_luaurc_is_read_or_unknown() {
        let read = |text| luaurc_mode(text, false);
        assert_eq!(
            read("// c\n{'languageMode': 'strict', 'globals': ['a',], 'lint': {'*': true},}"),
            Some(Mode::Strict)
        );
        assert_eq!(read("{\"aliases\": {\"a\": \"b\\\\c\"}}"), None);
        assert_eq!(read("{\"languageMode\": \"strict\", \"languageMode\": \"nocheck\"}"), Some(Mode::Relaxed));
        for text in ["", "zzz", "{/* */}", "{\"languagemode\": \"strict\"}", "{\"languageMode\": \"Strict\"}", "{} x"] {
            assert_eq!(read(text), Some(Mode::Unknown), "{text:?}");
        }
        assert_eq!(read("{\"language\": {\"mode\": \"strict\"}}"), Some(Mode::Unknown));
        assert_eq!(luaurc_mode("{\"language\": {\"mode\": \"strict\"}}", true), Some(Mode::Strict));
        assert_eq!(read(&"{\"lint\":".repeat(10_000)), Some(Mode::Unknown));
    }

    #[test]
    fn a_config_luau_is_read_when_written_out() {
        let written = "-- c\n--[[ d ]]\nreturn { luau = { languagemode = 'strict'; globals = { 'a' } }, [\"x\"] = 1 };";
        assert_eq!(config_luau_mode(written), Some(Mode::Strict));
        assert_eq!(config_luau_mode("return { luau = { languageMode = 'strict' } }"), None);
        assert_eq!(config_luau_mode("return { languagemode = 'strict' }"), None);
        for text in ["local m = 1\nreturn {}", "return { luau = { languagemode = m } }", "return {", "return x"] {
            assert_eq!(config_luau_mode(text), Some(Mode::Unknown), "{text:?}");
        }
    }
}
