//! `idle-property`: in `.plm`, a property that the engine reads and never uses where it is written, such as
//! `tight: true` on a text without a `width:`. The scene compiles, `pleamar --check` says nothing, and what
//! was asked for is not seen. The shapes inside a `body` whose `opacity` is ignored are those of
//! `body-shape-property`.
//!
//! Each line of [`TABLE`] was read in the code of pleamar 0.9.0-exp.17, at the place that its function names.
//! A value that is computed, or that turns the property off, is not judged; nor is what is given to a component.

use crate::core::plm::tree::Tree;
use crate::core::plm::{Kind, Token, name_of};
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::typed_fields::{Marked, elements};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, ReadingRule, Rule};

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "idle-property";

const SHAPES: &[&str] = &["ellipse", "box", "arc", "line", "path"];
const MELTING: &[&str] = &["ellipse", "box", "arc", "line", "path", "figure"];
const STEPPED: &[&str] = &["box", "row", "column", "shader"];
const GLASSES: &[&str] = &["ellipse", "box", "arc", "line", "path", "body", "row", "column"];

/// What holds a shape and is never the inside of a `body`.
const HOLDERS: &[&str] = &["scene", "group", "row", "column"];

/// A property, the elements that take it, and what is said when nothing uses it there.
struct Idle {
    property: &'static str,
    elements: &'static [&'static str],
    reason: fn(&Marked<'_, '_>) -> Option<&'static str>,
}

/// Every property judged.
const TABLE: &[Idle] = &[
    Idle { property: "blend", elements: MELTING, reason: outside_a_body },
    Idle { property: "glass", elements: SHAPES, reason: inside_a_body },
    Idle { property: "frost", elements: GLASSES, reason: without_a_lens },
    Idle { property: "steps", elements: STEPPED, reason: without_a_corner },
    Idle { property: "tight", elements: &["text"], reason: without_a_width },
    Idle { property: "link", elements: &["text"], reason: without_markdown },
    Idle { property: "code", elements: &["text"], reason: without_markdown },
    Idle { property: "quote", elements: &["text"], reason: without_markdown },
    Idle { property: "heading", elements: &["text"], reason: without_markdown },
    Idle { property: "strike", elements: &["text"], reason: without_markdown },
    Idle { property: "carry_icon", elements: SHAPES, reason: without_carries },
    Idle { property: "carry_icon", elements: &["zone"], reason: without_carries },
    Idle { property: "anchor", elements: &["surface"], reason: on_a_window },
    Idle { property: "margin", elements: &["surface"], reason: on_a_window },
    Idle { property: "level", elements: &["surface"], reason: on_a_window },
    Idle { property: "reserve", elements: &["surface"], reason: on_a_window },
];

/// `language/compiler.rs:5606`: only a `body` reads the `blend` of its shapes.
fn outside_a_body(element: &Marked<'_, '_>) -> Option<&'static str> {
    // A component may be called inside a `body`, and a `for` stands for what is around it.
    let holder = element.around().find(|around| around.words().next() != Some("for"))?;
    holder
        .words()
        .next()
        .is_some_and(|word| HOLDERS.contains(&word))
        .then_some("a shape melts only into the others of its `body`: put them in one, or remove it")
}

/// `language/compiler.rs:5594-5606`: a `body` keeps the form of its shapes, and its own glass.
fn inside_a_body(element: &Marked<'_, '_>) -> Option<&'static str> {
    (element.around().next()?.words().next() == Some("body"))
        .then_some("the `body` says it for all its shapes: put it on the `body`")
}

/// `shape.wgsl:1023`: only the glass that bends reads how frosted it is.
fn without_a_lens(element: &Marked<'_, '_>) -> Option<&'static str> {
    is_off(element, "lens").then_some("with `lens: false`, the compositor blurs, and nothing says how much: remove it")
}

/// `shape.wgsl:469`: a corner without a radius has no step.
fn without_a_corner(element: &Marked<'_, '_>) -> Option<&'static str> {
    (element.property("corner").is_none() || is_off(element, "corner"))
        .then_some("it draws the rounded corners as a staircase, and there is no `corner:`: give one")
}

/// `text.rs:722`: a text is made narrower than its `width:` only when it is aligned to the left.
fn without_a_width(element: &Marked<'_, '_>) -> Option<&'static str> {
    if element.property("width").is_none() {
        return Some("without a `width:`, a text is already as wide as what it says: remove it, or give a width");
    }
    matches!(element.word("align"), Some("center" | "right"))
        .then_some("only a text aligned to the left is made narrower than its `width:`: remove it, or the `align:`")
}

/// `gpu.rs:6723` finds the marks of a text only with `markdown: true`, and `gpu.rs:6758` colours them.
fn without_markdown(element: &Marked<'_, '_>) -> Option<&'static str> {
    // `mark 0..4, code` in the text makes one too.
    let has_marks = element.inside().iter().any(|word| name_of(Some(word)) == Some("mark"));
    let is_plain = element.property("markdown").is_none() || is_off(element, "markdown");
    (is_plain && !has_marks).then_some("it colours what the text marks, which is read only with `markdown: true`")
}

/// `render.rs:4378-4383`: the picture is read once a drag starts, which `carries:` alone allows.
fn without_carries(element: &Marked<'_, '_>) -> Option<&'static str> {
    element
        .property("carries")
        .is_none()
        .then_some("nothing is dragged out of what has no `carries:`: say what it carries, or remove it")
}

/// `platform/wayland.rs:1784-1810`: a window is made and left to the compositor before any of them is read.
fn on_a_window(element: &Marked<'_, '_>) -> Option<&'static str> {
    (element.word("kind") == Some("window"))
        .then_some("the compositor places a window (`kind: window`): remove it, or make the surface a panel")
}

/// Whether these words are the whole value of a property that they turn off.
fn turns_off(value: &[Token]) -> bool {
    match value {
        [Token { kind: Kind::Name(word), .. }] => word == "false" || word == "no",
        [Token { kind: Kind::Number(number), .. }] => number.trim_end_matches('%').parse() == Ok(0.0_f64),
        _ => false,
    }
}

fn is_off(element: &Marked<'_, '_>, property: &str) -> bool {
    element.value(property).is_some_and(turns_off)
}

/// See the module documentation.
#[derive(Debug, Clone, Default)]
pub struct IdleProperty;

impl IdleProperty {
    /// The findings of a scene already read.
    fn judge(tree: &Tree<'_>) -> Vec<LineFinding> {
        let mut findings = Vec::new();
        for element in elements(tree) {
            let Some(class) = element.words().next() else { continue };
            for idle in TABLE.iter().filter(|idle| idle.elements.contains(&class)) {
                let Some(value) = element.value(idle.property).filter(|value| !turns_off(value)) else { continue };
                let Some(reason) = (idle.reason)(&element) else { continue };
                let line = value.first().map_or_else(|| element.line(), |word| word.line);
                findings.push(LineFinding::new(line, format!("`{}:` has no effect here: {reason}", idle.property)));
            }
        }
        findings
    }
}

impl Configurable for IdleProperty {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for IdleProperty {
    fn level(&self) -> Level {
        Level::Medium
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        self.check_read(&ReadFile::new("", text))
    }
}

impl ReadingRule for IdleProperty {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        Self::judge(file.scene())
    }
}
