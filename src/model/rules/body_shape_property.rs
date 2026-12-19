//! `body-shape-property`: in `.plm`, `show`, `opacity` or `active` on a shape inside a `body`. The
//! engine accepts them there without a word and ignores them: the shape is always drawn. They work on
//! the `body` itself, and on a shape outside a `body`.
//!
//! No option. Quoted text and `//` comments are ignored.

use crate::model::finding::LineFinding;
use crate::model::rule::{Configurable, Rule, numbered_lines};
use crate::model::rules::{QUOTED, code_of, compiled};
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "body-shape-property";

/// The shapes a `body` is made of.
const SHAPES: &[&str] = &["ellipse", "box", "arc", "line", "path"];

/// The properties the engine ignores on them.
const IGNORED: &[&str] = &["show", "opacity", "active"];

/// A brace, the end of a statement, or a word with the colon that makes it a property.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| compiled(r"[{};]|([A-Za-z_][A-Za-z0-9_]*)(\s*:)?|[^\s{};]"));

/// Options of `body-shape-property`: none.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyShapePropertyOptions {}

/// See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct BodyShapeProperty;

impl Configurable for BodyShapeProperty {
    type Options = BodyShapePropertyOptions;

    fn configured(_options: BodyShapePropertyOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for BodyShapeProperty {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        // The first word of each open block, and that of the statement being read.
        let mut blocks: Vec<String> = Vec::new();
        let mut statement: Option<String> = None;
        for (number, line) in numbered_lines(text) {
            let unquoted = QUOTED.replace_all(line, "\"\"");
            // An opening brace may stand alone on its line: the statement survives the end of a line
            // only for it.
            let mut fresh = true;
            for token in TOKEN.captures_iter(code_of(&unquoted, Some("//"))) {
                let whole = token.get(0).map_or("", |found| found.as_str());
                match whole {
                    "{" => blocks.push(statement.take().unwrap_or_default()),
                    "}" => {
                        blocks.pop();
                        statement = None;
                    }
                    ";" => statement = None,
                    _ if fresh || statement.is_none() => {
                        let word = token.get(1).map_or("", |found| found.as_str());
                        if token.get(2).is_some() && IGNORED.contains(&word) && in_body_shape(&blocks) {
                            findings.push(LineFinding::new(
                                number,
                                format!("`{word}` has no effect on a shape inside a `body`: put it on the `body`, or move the shape"),
                            ));
                        }
                        statement = Some(word.to_owned());
                    }
                    _ => {}
                }
                fresh = false;
            }
        }
        findings
    }
}

/// Whether the innermost of the open `blocks` is a shape directly inside a `body`.
fn in_body_shape(blocks: &[String]) -> bool {
    matches!(blocks, [.., outer, shape] if outer == "body" && SHAPES.contains(&shape.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<usize> {
        BodyShapeProperty.check(text).iter().map(|finding| finding.line).collect()
    }

    #[test]
    fn ignored_properties_of_a_body_shape_are_found() {
        assert_eq!(lines("body {\n    color: #000\n    ellipse { at: 0, 0; radius: 4; show: open }\n}\n"), [3]);
        assert_eq!(lines("body\n{\n  box {\n    from: 0, 0\n    opacity: 0.5\n    active: no\n  }\n}\n"), [5, 6]);
    }

    #[test]
    fn the_body_itself_and_other_shapes_are_silent() {
        assert_eq!(lines("body { show: open; opacity: 1; box { from: 0, 0 } }\n"), []);
        assert_eq!(lines("body { box { from: 0, 0 }\n show: open }\nbox { show: open }\n"), []);
        assert_eq!(lines("group { show: open; ellipse { opacity: 0.5 } }\n"), []);
    }

    #[test]
    fn values_comments_and_texts_are_silent() {
        assert_eq!(lines("body { box { from: show, 0 // show: open\n } }\n"), []);
        assert_eq!(lines("text \"body { box {\" { show: open }\n"), []);
    }
}
