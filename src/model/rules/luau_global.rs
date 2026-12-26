//! `luau-global`: in Luau, at the top level, no assignment to a bare name, no
//! `function name(` and no `_G`. Strings and comments are not code, and are ignored. A name declared
//! `local` at the top level above is no global (a forward declaration).
//!
//! Options: `globals`, the names that the project shares on purpose between its files.

use crate::core::luau::code_only;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::compiled;
use crate::model::source::numbered_lines;
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "luau-global";

static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| compiled(r"^([A-Za-z_][A-Za-z0-9_]*)\s*=[^=]"));
static FUNCTION: LazyLock<Regex> = LazyLock::new(|| compiled(r"^function ([A-Za-z_][A-Za-z0-9_]*)\("));
static GLOBAL_TABLE: LazyLock<Regex> = LazyLock::new(|| compiled(r"(^|[^A-Za-z0-9_])_G\b"));
static NAME_AT_START: LazyLock<Regex> = LazyLock::new(|| compiled(r"^[A-Za-z_][A-Za-z0-9_]*"));

/// Options of `luau-global`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LuauGlobalOptions {
    /// Globals shared on purpose.
    #[serde(default)]
    pub globals: Vec<String>,
}

/// See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct LuauGlobal {
    globals: Vec<String>,
}

impl Configurable for LuauGlobal {
    type Options = LuauGlobalOptions;

    fn configured(options: LuauGlobalOptions) -> Result<Self, String> {
        Ok(Self { globals: options.globals })
    }
}

impl Rule for LuauGlobal {
    fn level(&self) -> Level {
        Level::High
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        let mut locals: BTreeSet<&str> = BTreeSet::new();
        let mut findings = Vec::new();
        let code = code_only(text);
        for (number, line) in numbered_lines(&code) {
            locals.extend(declared_locals(line));
            let name_of = |pattern: &Regex| pattern.captures(line).and_then(|captures| captures.get(1));
            let is_global = |name: &str| !locals.contains(name) && !self.globals.iter().any(|global| global == name);
            let message = if let Some(found) = name_of(&ASSIGNMENT) {
                is_global(found.as_str()).then(|| format!("assignment to global `{}`", found.as_str()))
            } else if let Some(found) = name_of(&FUNCTION) {
                is_global(found.as_str()).then(|| format!("global function `{}`", found.as_str()))
            } else {
                None
            };
            let message = message.or_else(|| GLOBAL_TABLE.is_match(line).then(|| "use of `_G`".to_owned()));
            findings.extend(message.map(|message| LineFinding::new(number, message)));
        }
        findings
    }
}

/// The names that `line` declares local to the file (`local a, b: number = 1, 2`, `local function run()`).
fn declared_locals(line: &str) -> Vec<&str> {
    let Some(declared) = line.strip_prefix("local ").or_else(|| line.strip_prefix("const ")).map(str::trim_start)
    else {
        return Vec::new();
    };
    let declared = declared.strip_prefix("function ").unwrap_or(declared);
    let mut names = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    let mut previous = ' ';
    for (position, letter) in declared.char_indices().chain([(declared.len(), '=')]) {
        match letter {
            '(' | '{' | '<' => depth += 1,
            ')' | '}' => depth = depth.saturating_sub(1),
            '>' if previous != '-' => depth = depth.saturating_sub(1),
            ',' | '=' if depth == 0 => {
                let piece = declared.get(start..position).unwrap_or_default();
                names.extend(NAME_AT_START.find(piece.trim_start()).map(|found| found.as_str()));
                start = position + 1;
            }
            _ => {}
        }
        if letter == '=' && depth == 0 {
            break;
        }
        previous = letter;
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<(usize, String)> {
        LuauGlobal::default().check(text).into_iter().map(|finding| (finding.line, finding.message)).collect()
    }

    #[test]
    fn globals_are_found() {
        let text = "local a = 1\ncount = 2\nfunction run()\nend\nprint(_G.x)\n";
        assert_eq!(
            lines(text),
            [
                (2, "assignment to global `count`".to_owned()),
                (3, "global function `run`".to_owned()),
                (5, "use of `_G`".to_owned()),
            ]
        );
    }

    #[test]
    fn locals_comparisons_and_comments_are_silent() {
        let text = "local count = 2\nlocal function run()\n  inner = 1\nend\nif a == b then end\n-- count = 3\nlocal x = 1 -- _G\nlocal _Gx = 1\n";
        assert!(lines(text).is_empty(), "{:?}", lines(text));
    }

    #[test]
    fn forward_declared_locals_are_silent() {
        let text = "local f = nil\nlocal a, b: (x: number, y: { z }) -> c, d\nlocal function run() end\n\
                    f = function() end\na = 1\nb = 2\nd = 3\nfunction run() end\nfunction f() end\n";
        assert_eq!(lines(text), []);
    }

    #[test]
    fn local_declared_below_inside_a_block_or_in_a_type_is_no_declaration() {
        let text =
            "f = 1\nlocal f = 2\ndo\n  local inner = 1\nend\ninner = 2\nlocal a: (y: number) -> c = b\ny = 1\nb = 1\n";
        let found: Vec<usize> = lines(text).into_iter().map(|(line, _)| line).collect();
        assert_eq!(found, [1, 6, 8, 9]);
    }

    #[test]
    fn text_of_long_strings_and_block_comments_is_no_code() {
        let text = "local script = [[\nM=\"$1\"\n_G\n]]\n--[==[\nX = 1\n]]\n]==]\nreal = 1\n";
        assert_eq!(lines(text), [(9, "assignment to global `real`".to_owned())]);
    }

    #[test]
    fn configured_globals_are_silent() {
        let rule = LuauGlobal::configured(toml::from_str("globals = ['shared', 'helper']").unwrap()).unwrap();
        let found = rule.check("shared = {}\nfunction helper() end\nother = 1\nshared = _G.x\n");
        assert_eq!(found.iter().map(|finding| finding.line).collect::<Vec<_>>(), [3, 4]);
    }
}
