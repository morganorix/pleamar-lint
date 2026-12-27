//! `accessible-control`: what a screen reader cannot tell of a control. The lines named are those of pleamar
//! 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;

/// The version of the engine in which the roles, their states and the names were read.
const ENGINE: &str = "v0.9.0-exp.17";

/// The line of each question asked about `files`, and its message.
fn asked_in(files: &[(&str, &str)]) -> Vec<(usize, String)> {
    let rules = active_rules(&Configuration::parse("[rules.accessible-control]\nfiles = [\"**/*\"]\n").unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let findings = check_together(rule, &sources, &[rule.name()]);
    assert!(findings.iter().all(|finding| finding.doubt), "only questions are asked: {findings:?}");
    findings.into_iter().map(|finding| (finding.line, finding.message)).collect()
}

/// The questions about a scene that holds `inside` from its third line.
fn asked(inside: &str) -> Vec<(usize, String)> {
    asked_in(&[("s.plm", &format!("// A file for the language 0.17.\nscene Demo {{\n{inside}\n}}\n"))])
}

/// Asserts one question on the third line, which says `wanted`.
#[track_caller]
fn assert_asked(wanted: &str, inside: &str) {
    let found = asked(inside);
    let [(line, message)] = found.as_slice() else { panic!("one question is wanted for {inside}: {found:?}") };
    assert_eq!(*line, 3, "{message}");
    assert!(message.contains(wanted), "{message}");
}

#[track_caller]
fn assert_silent(inside: &str) {
    assert_eq!(asked(inside), [], "{inside}");
}

const PRESS: &str = "on press go { emit done }";
const NO_WORD: &str = "`go` can be pressed, and no word is written in it";

#[test]
fn the_roles_were_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read again `role_with`, `unnamed` and `trigger_zone` in its `src/agent.rs`, \
         and `docs/13-screen-readers.md`, then write the new version here"
    );
}

/// `src/agent.rs:266` says what can be pressed, `src/agent.rs:557` what is named in the log.
#[test]
fn what_can_be_pressed_says_what_it_is() {
    assert_asked(NO_WORD, &format!("zone box go {{ from: 0, 0; size: 9, 9 }}\n{PRESS}"));
    assert_asked(NO_WORD, &format!("box go {{ from: 0, 0; size: 9, 9; color: ink }}\n{PRESS}"));
    assert_asked(NO_WORD, "zone box go { from: 0, 0; size: 9, 9; cursor: pointer }");
    assert_asked(NO_WORD, "zone box go { from: 0, 0; size: 9, 9 }\non carry go { hot: 1 }");
    assert_asked(NO_WORD, "zone box go { from: 0, 0; size: 9, 9; carries: \"/a\" }");
    assert_asked(
        "`go.$k` can be pressed",
        "repeat k in 0..3 { zone box go.$k { from: 0, 0; size: 9, 9 } }\non press go.0 { }",
    );
    assert_silent(&format!("zone box go {{ from: 0, 0; size: 9, 9; label: \"Go\" }}\n{PRESS}"));
    assert_silent(&format!("zone box go {{ from: 0, 0; size: 9, 9; agent: hidden }}\n{PRESS}"));
    assert_silent("zone box go { from: 0, 0; size: 9, 9 }\non enter go { hot: 1 }");
    assert_silent(&format!("zone box go {{ from: 0, 0; size: 9, 9; role: region }}\n{PRESS}"));
    assert_silent(&format!("column go {{ view: 0, 0, 9, 9 }}\n{PRESS}"));
}

/// `src/agent.rs:389`: a text belongs to the zone in which its middle falls.
#[test]
fn a_word_written_in_a_zone_names_it() {
    let beside = |text: &str| format!("zone box go {{ from: 0, 0; size: 40, 40 }}\n{PRESS}\n{text}");
    assert_silent(&beside("text \"Go\" { at: 9, 9; size: 12 }"));
    // Where it falls is worked out while it runs.
    assert_silent(&beside("text \"Go\" { at: left, 90; size: 12 }"));
    // It goes back over the zone.
    assert_silent(&beside("text \"Go\" { at: 50, 9; size: 12; align: right }"));
    assert_asked(NO_WORD, &beside("text \"Go\" { at: 50, 9; size: 12 }"));
    assert_asked(NO_WORD, &beside("text \"Go\" { at: 9, 60; size: 12 }"));
    // Only the name of a text.
    assert_asked(NO_WORD, &beside("text draft = \"\""));
}

#[test]
fn what_is_drawn_elsewhere_names_no_zone() {
    let group = "group { zone box go { from: 0, 0; size: 9, 9 }; image \"a.png\" { at: 0, 0; size: 9, 9 } }";
    assert_asked(NO_WORD, &format!("{group}\n{PRESS}\ntext \"Title\" {{ at: left, 90; size: 12 }}"));
    // The zones of a page, apart from what they cover.
    let apart = "repeat k in 0..3 { zone box go.$k { at: k, 0; size: 9, 9 } }\non press go.0 { }";
    assert_silent(&format!("{apart}\ntext \"One\" {{ at: left, 90; size: 12 }}"));
    let part =
        "// A file for the language 0.17.\npart Zones {\nzone box go { from: 0, 0; size: 9, 9; cursor: pointer }\n}\n";
    assert_eq!(asked_in(&[("zones.plm", part)]), []);
}

#[test]
fn a_component_is_followed() {
    let button = |face: &str| {
        format!(
            "// A file for the language 0.17.\nlibrary Kit\ncomponent Button(name) {{\nzone box go {{ from: 0, 0; size: 9, 9 }}\n{PRESS}\n{face}\n}}\n"
        )
    };
    let icon = "component Icon(name) { image name { at: 0, 0; size: 9, 9 } }\n";
    let word = "component Word(name) { text name { at: 0, 0; size: 9 } }\n";
    let lines = |face: &str, other: &str| {
        let button = button(face);
        asked_in(&[("button.plm", &button), ("other.plm", other)]).into_iter().map(|(line, _)| line).collect::<Vec<_>>()
    };
    assert_eq!(lines("Icon(name)", icon), [4]);
    assert_eq!(lines("Word(name)", word), []);
    // What the caller gives, and what no file of the project shows.
    assert_eq!(lines("box { from: 0, 0; size: 9, 9 }\nchildren", icon), []);
    assert_eq!(lines("Unknown(name)", icon), []);
    // Only a place to press: what it covers is written where it is called.
    let called = |face: &str| format!("scene Demo {{\ngroup {{\nButton(\"a\")\n{face}\n}}\n}}\n");
    assert_eq!(lines("", &called("text \"Go\" { at: 0, 0; size: 9 }")), []);
    assert_eq!(lines("", &called("image \"a.png\" { at: 0, 0; size: 9, 9 }")), [4]);
    assert_eq!(lines("", icon), []);
}

/// `src/agent.rs:416`: a field says its `label:`, or its `placeholder:` while it is empty.
#[test]
fn a_field_says_what_is_typed_in_it() {
    assert_asked("the field `draft`", "input draft { at: 0, 0; width: 90; size: 12 }");
    assert_silent("input draft { at: 0, 0; width: 90; size: 12; label: \"Name\" }");
    assert_silent("input draft { at: 0, 0; width: 90; size: 12; placeholder: \"Name\" }");
}

/// `docs/13-screen-readers.md:12`.
#[test]
fn a_role_gives_the_state_that_it_promises() {
    let zone = |more: &str| format!("zone box go {{ from: 0, 0; size: 9, 9; label: \"Go\"; {more} }}\n{PRESS}");
    assert_asked("Should it have `checked:`?", &zone("role: toggle"));
    assert_asked("Should it have `selected:`?", &zone("role: tab"));
    assert_silent(&zone("role: toggle; checked: on"));
    assert_silent(&zone("role: tab; selected: page == one"));
    assert_silent(&zone("role: item"));
}

/// `docs/13-screen-readers.md:34` and `docs/13-screen-readers.md:75`.
#[test]
fn a_slider_can_be_turned_and_says_a_number() {
    let slider = |value: &str, gesture: &str| {
        format!(
            "zone box go {{ from: 0, 0; size: 9, 9; label: \"Volume\"; role: slider; value: {value} }}\non {gesture} go {{ level = 1 }}"
        )
    };
    assert_asked("no `on drag` nor `on scroll`", &slider("level", "press"));
    assert_asked("the value of `go` is a text", &slider("\"{level * 100} %\"", "drag"));
    assert_silent(&slider("level", "drag"));
    assert_silent(&slider("level", "scroll"));
    let copies =
        "repeat k in 0..2 { zone box go.$k { from: 0, 0; size: 9, 9; label: name.$k; role: slider; value: level } }";
    assert_silent(&format!("{copies}\non drag go.0 {{ level = 1 }}"));
}

/// `src/agent.rs:352`: such a surface is never told.
#[test]
fn what_is_never_told_is_not_asked_about() {
    for hidden in ["kind: lock", "captures: hidden", "agent: hidden"] {
        assert_silent(&format!(
            "zone box go {{ from: 0, 0; size: 9, 9 }}\n{PRESS}\nsurface {{ size: 90, 90; {hidden} }}"
        ));
    }
}
