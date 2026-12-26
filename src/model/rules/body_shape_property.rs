//! `body-shape-property`: in `.plm`, a property that the engine accepts and ignores on a shape inside a
//! `body`: `opacity`, and `show` before pleamar 0.9.0-exp.12. The shape is drawn all the same. They work
//! on the `body` itself, and on a shape outside a `body`.
//!
//! Option: `show_is_ignored` (the engine of the project is older than 0.9.0-exp.12). Quoted text and `//` comments are ignored.

use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::{QUOTED, code_of, compiled};
use crate::model::source::numbered_lines;
use regex::Regex;
use serde::Deserialize;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "body-shape-property";

/// The shapes a `body` is made of.
const SHAPES: &[&str] = &["ellipse", "box", "arc", "line", "path"];

/// A brace, the end of a statement, or a word with the colon that makes it a property.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| compiled(r"[{};]|([\p{L}_][\p{L}\p{M}\p{N}_]*)(\s*:)?|[^\s{};]"));

/// Options of `body-shape-property`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyShapePropertyOptions {
    /// Whether `show` is a finding too: true for an engine before 0.9.0-exp.12. Default: false.
    #[serde(default)]
    pub show_is_ignored: bool,
}

/// See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct BodyShapeProperty {
    show_is_ignored: bool,
}

impl BodyShapeProperty {
    /// Whether the engine ignores the property `word` on a shape inside a `body`.
    fn ignores(&self, word: &str) -> bool {
        word == "opacity" || (word == "show" && self.show_is_ignored)
    }
}

impl Configurable for BodyShapeProperty {
    type Options = BodyShapePropertyOptions;

    fn configured(options: BodyShapePropertyOptions) -> Result<Self, String> {
        Ok(Self { show_is_ignored: options.show_is_ignored })
    }
}

impl Rule for BodyShapeProperty {
    fn level(&self) -> Level {
        Level::High
    }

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
                        if token.get(2).is_some() && self.ignores(word) && in_body_shape(&blocks, word) {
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
fn in_body_shape(blocks: &[String], word: &str) -> bool {
    // A `figure` in a `body` is a shape of it too: the engine does not read its `opacity`.
    let is_shape = |shape: &str| SHAPES.contains(&shape) || (shape == "figure" && word == "opacity");
    matches!(blocks, [.., outer, shape] if outer == "body" && is_shape(shape))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<usize> {
        BodyShapeProperty { show_is_ignored: true }.check(text).iter().map(|finding| finding.line).collect()
    }

    #[test]
    fn ignored_properties_of_a_body_shape_are_found() {
        assert_eq!(lines("body {\n    color: #000\n    ellipse { at: 0, 0; radius: 4; show: open }\n}\n"), [3]);
        assert_eq!(lines("body\n{\n  box {\n    from: 0, 0\n    opacity: 0.5\n    show: no\n  }\n}\n"), [5, 6]);
    }

    #[test]
    fn show_is_silent_by_default_and_active_always() {
        let text = "body {\n box { show: open }\n box { active: open }\n box { opacity: 0.5 }\n}\n";
        assert_eq!(lines(text), [2, 4]);
        let found = BodyShapeProperty::default().check(text);
        assert_eq!(found.iter().map(|finding| finding.line).collect::<Vec<_>>(), [4]);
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
