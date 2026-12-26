//! `luau-global`: in Luau, at the top level, no assignment to a bare name, no
//! `function name(` and no `_G`. Strings and comments are not code, and are ignored. A name declared
//! `local` at the top level above is no global (a forward declaration).
//!
//! Options: `globals`, the names that the project shares on purpose between its files.

use crate::core::luau::tree::{Tree, Write};
use crate::model::ReadFile;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use serde::Deserialize;
use std::collections::BTreeSet;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "luau-global";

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

impl LuauGlobal {
    fn judge(&self, tree: &Tree) -> Vec<LineFinding> {
        let mut locals: BTreeSet<&str> = BTreeSet::new();
        let mut findings = Vec::new();
        for (&number, line) in tree.lines() {
            locals.extend(line.declared.iter().map(String::as_str));
            let is_global = |name: &&String| !locals.contains(name.as_str()) && !self.globals.contains(name);
            let message = match &line.write {
                Some(Write::Variable(name)) => Some(name).filter(is_global).map(|name| {
                    format!(
                        "assignment to global `{name}`: declare it with `local` before its uses, or correct the name"
                    )
                }),
                Some(Write::Function(name)) => Some(name)
                    .filter(is_global)
                    .map(|name| format!("global function `{name}`: write `local` in front of it, above its uses")),
                None => None,
            };
            let message = message.or_else(|| line.uses_global_table.then(|| "use of `_G`".to_owned()));
            findings.extend(message.map(|message| LineFinding::new(number, message)));
        }
        findings
    }
}

impl Rule for LuauGlobal {
    fn level(&self) -> Level {
        Level::High
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for LuauGlobal {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        self.judge(file.script())
    }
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
                (
                    2,
                    "assignment to global `count`: declare it with `local` before its uses, or correct the name"
                        .to_owned()
                ),
                (3, "global function `run`: write `local` in front of it, above its uses".to_owned()),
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
        assert_eq!(
            lines(text),
            [(
                9,
                "assignment to global `real`: declare it with `local` before its uses, or correct the name".to_owned()
            )]
        );
    }

    #[test]
    fn configured_globals_are_silent() {
        let rule = LuauGlobal::configured(toml::from_str("globals = ['shared', 'helper']").unwrap()).unwrap();
        let found = rule.check("shared = {}\nfunction helper() end\nother = 1\nshared = _G.x\n");
        assert_eq!(found.iter().map(|finding| finding.line).collect::<Vec<_>>(), [3, 4]);
    }
}
