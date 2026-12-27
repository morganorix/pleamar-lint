//! `idle-property`: each property of its table where the engine never uses it, and where it does. The lines
//! named are those of pleamar 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::rules::{Context, active_rules, check_file};

/// The version of the engine in which every line of the table was read.
const ENGINE: &str = "v0.9.0-exp.17";

/// The line and the message of each finding for what a scene holds from its third line.
fn found(inside: &str) -> Vec<(usize, String)> {
    let rules = active_rules(&Configuration::parse("[rules.idle-property]\nfiles = [\"**/*\"]\n").unwrap());
    let text = format!("// A file for the language 0.17.\nscene Demo {{\n{inside}\n}}\n");
    let findings = check_file("s.plm", &text, &rules, Context { known_rules: &["idle-property"], references: &[] });
    findings.into_iter().map(|finding| (finding.line, finding.message)).collect()
}

/// Asserts one fault on the third line, about `property`.
#[track_caller]
fn assert_idle(property: &str, inside: &str) {
    let findings = found(inside);
    let [(line, message)] = findings.as_slice() else { panic!("one finding is wanted for {inside}: {findings:?}") };
    assert_eq!(*line, 3, "{message}");
    assert!(message.starts_with(&format!("`{property}:` has no effect here")), "{message}");
}

#[track_caller]
fn assert_silent(inside: &str) {
    assert_eq!(found(inside), [], "{inside}");
}

#[test]
fn the_table_was_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read again in its code each line of the table of \
         `src/model/rules/idle_property.rs`, then write the new version here"
    );
}

/// `src/language/compiler.rs:5606`.
#[test]
fn a_shape_melts_only_in_a_body() {
    assert_idle("blend", "box { from: 0, 0; size: 9, 9; blend: 20 }");
    assert_idle("blend", "group { for k in 0..3 { ellipse { at: k, 0; radius: 4; blend: 20 } } }");
    assert_silent("body { color: ink; box { from: 0, 0; size: 9, 9; blend: 20 }; figure hat { at: 0, 0; blend: 4 } }");
    assert_silent("body { color: ink; for k in 0..3 { ellipse { at: k, 0; radius: 4; blend: 20 } } }");
    // Called inside a `body`, it melts.
    assert_silent("component Drop(x) { ellipse { at: x, 0; radius: 4; blend: 20 } }");
    assert_silent("box { from: 0, 0; size: 9, 9; blend: 0 }");
}

/// `src/language/compiler.rs:5594`.
#[test]
fn the_glass_of_a_body_is_said_by_the_body() {
    assert_idle("glass", "body { color: ink; box { from: 0, 0; size: 9, 9; glass: 100% } }");
    assert_silent("body { color: ink; glass: 100%; box { from: 0, 0; size: 9, 9 } }");
    assert_silent("box { from: 0, 0; size: 9, 9; glass: 100% }");
}

/// `src/shape.wgsl:1023`.
#[test]
fn only_a_lens_says_how_much_it_frosts() {
    assert_idle("frost", "box { from: 0, 0; size: 9, 9; glass: 100%; lens: false; frost: 50% }");
    assert_silent("box { from: 0, 0; size: 9, 9; glass: 100%; frost: 50% }");
    assert_silent("box { from: 0, 0; size: 9, 9; glass: 100%; lens: is_bent; frost: 50% }");
    // Those two veil the blur of the compositor.
    assert_silent("box { from: 0, 0; size: 9, 9; glass: 100%; lens: false; smoke: 50%; milk: 20% }");
}

/// `src/shape.wgsl:469`.
#[test]
fn steps_need_a_corner() {
    assert_idle("steps", "box { from: 0, 0; size: 9, 9; steps: 4 }");
    assert_idle("steps", "row { fill: ink; corner: 0; steps: 4; text \"a\" { size: 9 } }");
    assert_silent("box { from: 0, 0; size: 9, 9; corner: 8; steps: 4 }");
    assert_silent("box { from: 0, 0; size: 9, 9; steps: 0 }");
}

/// `src/text.rs:722`.
#[test]
fn a_tight_text_needs_a_width_and_the_left() {
    assert_idle("tight", "text \"a\" { at: 0, 0; tight: true }");
    assert_idle("tight", "text \"a\" { at: 0, 0; width: 90; align: center; tight: true }");
    assert_silent("text \"a\" { at: 0, 0; width: 90; tight: true }");
    assert_silent("text \"a\" { at: 0, 0; width: 90; align: left; tight: true }");
    assert_silent("text \"a\" { at: 0, 0; tight: false }");
}

/// `src/gpu.rs:6723` and `src/gpu.rs:6758`.
#[test]
fn the_colours_of_the_marks_need_markdown() {
    for property in ["link", "code", "quote", "heading", "strike"] {
        assert_idle(property, &format!("text body {{ at: 0, 0; {property}: mint }}"));
    }
    assert_idle("link", "text body { at: 0, 0; markdown: false; link: mint }");
    assert_silent("text body { at: 0, 0; markdown: true; link: mint }");
    assert_silent("text body { at: 0, 0; code: mint; mark 0..4, code }");
}

/// `src/render.rs:4378`.
#[test]
fn a_picture_to_carry_needs_something_carried() {
    assert_idle("carry_icon", "zone box file { from: 0, 0; size: 9, 9; carry_icon: \"a.png\" }");
    assert_silent("zone box file { from: 0, 0; size: 9, 9; carries: \"/a\"; carry_icon: \"a.png\" }");
}

/// `src/platform/wayland.rs:1784`.
#[test]
fn a_window_is_placed_by_the_compositor() {
    for (property, value) in [("anchor", "top"), ("margin", "4"), ("level", "above"), ("reserve", "40")] {
        assert_idle(property, &format!("surface {{ size: 90, 90; kind: window; {property}: {value} }}"));
        assert_silent(&format!("surface {{ size: 90, 90; {property}: {value} }}"));
    }
}

#[test]
fn what_is_given_to_a_component_is_not_judged() {
    assert_silent("Card { blend: 20; tight: true; steps: 4; link: mint }");
}
