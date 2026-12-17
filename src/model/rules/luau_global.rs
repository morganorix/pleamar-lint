//! `luau-global`: in Luau, at the top level, no assignment to a bare name, no
//! `function name(` and no `_G`. Text after `--` is a comment and is ignored.

use crate::model::configuration::NoOptions;
use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, numbered_lines};
use crate::model::rules::compiled;
use regex::Regex;
use std::sync::LazyLock;

/// Name of the rule.
pub const NAME: &str = "luau-global";

static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| compiled(r"^([A-Za-z_][A-Za-z0-9_]*)\s*=[^=]"));
static FUNCTION: LazyLock<Regex> = LazyLock::new(|| compiled(r"^function ([A-Za-z_][A-Za-z0-9_]*)\("));
static GLOBAL_TABLE: LazyLock<Regex> = LazyLock::new(|| compiled(r"(^|[^A-Za-z0-9_])_G\b"));

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct LuauGlobal;

impl Configurable for LuauGlobal {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Self {
        Self
    }
}

impl Rule for LuauGlobal {
    fn name(&self) -> &'static str {
        NAME
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        numbered_lines(text)
            .filter_map(|(number, line)| {
                let code = line.split_once("--").map_or(line, |(code, _)| code);
                let message = if let Some(found) = ASSIGNMENT.captures(code).and_then(|captures| captures.get(1)) {
                    format!("assignment to global `{}`", found.as_str())
                } else if let Some(found) = FUNCTION.captures(code).and_then(|captures| captures.get(1)) {
                    format!("global function `{}`", found.as_str())
                } else if GLOBAL_TABLE.is_match(code) {
                    "use of `_G`".to_owned()
                } else {
                    return None;
                };
                Some(LineFinding::new(number, message))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<(usize, String)> {
        LuauGlobal.check(text).into_iter().map(|finding| (finding.line, finding.message)).collect()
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
}
