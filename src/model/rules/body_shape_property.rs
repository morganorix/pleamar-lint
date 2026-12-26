//! `body-shape-property`: in `.plm`, a property that the engine accepts and ignores on a shape inside a
//! `body`: `opacity`, and `show` before pleamar 0.9.0-exp.12. The shape is drawn all the same. They work
//! on the `body` itself, and on a shape outside a `body`.
//!
//! Read on the tree of the scene (`core::plm::tree`): texts and comments hold no property.
//!
//! Option: `show_is_ignored` (the engine of the project is older than 0.9.0-exp.12).

use crate::core::plm::name_of;
use crate::core::plm::tree::{Shape, Tree};
use crate::model::ReadFile;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use serde::Deserialize;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "body-shape-property";

/// The shapes a `body` is made of.
const SHAPES: &[&str] = &["ellipse", "box", "arc", "line", "path"];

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

    /// The findings of a scene already read.
    #[must_use]
    pub fn judge(&self, tree: &Tree<'_>) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        for entry in &tree.entries {
            let Shape::Property { name, .. } = entry.shape else { continue };
            let Some(token) = tree.words.get(name) else { continue };
            let Some(word) = name_of(Some(token)) else { continue };
            if self.ignores(word) && in_body_shape(tree, entry.parent, word) {
                findings.push(LineFinding::new(
                    token.line,
                    format!(
                        "`{word}` has no effect on a shape inside a `body`: put it on the `body`, or move the shape"
                    ),
                ));
            }
        }
        findings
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
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for BodyShapeProperty {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        self.judge(file.scene())
    }
}

/// Whether the element `inner`, which holds the property `word`, is a shape directly inside a `body`.
fn in_body_shape(tree: &Tree<'_>, inner: Option<usize>, word: &str) -> bool {
    // The first word of an element says what it is.
    let kind_of = |at: usize| {
        let entry = tree.entries.get(at)?;
        let Shape::Element { head, .. } = &entry.shape else { return None };
        Some((name_of(tree.words.get(head.start)).unwrap_or_default(), entry.parent))
    };
    let Some((shape, outer)) = inner.and_then(kind_of) else { return false };
    // A `figure` in a `body` is a shape of it too: the engine does not read its `opacity`.
    let is_shape = SHAPES.contains(&shape) || (shape == "figure" && word == "opacity");
    is_shape && outer.and_then(kind_of).is_some_and(|(outer, _)| outer == "body")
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
