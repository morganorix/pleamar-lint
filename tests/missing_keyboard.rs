//! `missing-keyboard`: keys that a scene waits for and that no surface asks for. The lines named are those
//! of pleamar 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;

/// The version of the engine in which it was read what gives the keyboard to a scene.
const ENGINE: &str = "v0.9.0-exp.17";

/// The path, the line and the message of each question asked about `files`.
fn asked_in(files: &[(&str, &str)]) -> Vec<(String, usize, String)> {
    let rules = active_rules(&Configuration::parse("[rules.missing-keyboard]\nfiles = [\"**/*\"]\n").unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let findings = check_together(rule, &sources, &[rule.name()]);
    assert!(findings.iter().all(|finding| finding.doubt), "only questions are asked: {findings:?}");
    findings.into_iter().map(|finding| (finding.path, finding.line, finding.message)).collect()
}

/// A scene whose surface says `surface`, and that holds `inside` from its fourth line.
fn scene(surface: &str, inside: &str) -> String {
    format!("// A file for the language 0.17.\nscene Demo {{\nsurface {{ size: 300, 200; {surface} }}\n{inside}\n}}\n")
}

/// Where a question is asked about `files`.
fn places(files: &[(&str, &str)]) -> Vec<(String, usize)> {
    asked_in(files).into_iter().map(|(path, line, _)| (path, line)).collect()
}

const ESCAPE: &str = "on key Escape { open = false }";

#[test]
fn what_gives_the_keyboard_was_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read again the default of `keyboard` in its `src/scene.rs` and `mode_of` in its \
         `src/render.rs`, then write the new version here"
    );
}

/// `src/scene.rs:289`: a surface that says nothing asks for no keyboard.
#[test]
fn a_key_needs_a_surface_that_asks_for_the_keyboard() {
    for (inside, how) in [
        (ESCAPE, "`on key`"),
        ("on keyup space { talking = false }", "`on keyup`"),
        // `src/render.rs:3503`: only the keyboard of an `on_demand` surface is borrowed.
        ("hints walk { keys: \"asdf\" }", "`hints walk`"),
    ] {
        let text = scene("anchor: top", inside);
        let found = asked_in(&[("s.plm", &text)]);
        let [(_, line, message)] = found.as_slice() else { panic!("one question is wanted for {inside}: {found:?}") };
        assert_eq!(*line, 4, "{message}");
        assert!(message.contains(how), "{message}");
        assert_eq!(places(&[("s.plm", &scene("keyboard: on_demand", inside))]), [], "{inside}");
    }
    assert_eq!(places(&[("s.plm", &scene("keyboard: none", ESCAPE))]), [("s.plm".to_owned(), 4)]);
    assert_eq!(places(&[("s.plm", &scene("keyboard: exclusive while open", ESCAPE))]), []);
}

/// One question for a scene, however many keys it waits for.
#[test]
fn a_scene_is_asked_about_once() {
    let text = scene("anchor: top", &format!("{ESCAPE}\non key Return {{ emit done }}"));
    assert_eq!(places(&[("s.plm", &text)]), [("s.plm".to_owned(), 4)]);
}

/// `examples/zoom.plm` and `examples/own-frame.plm` are windows; `docs/08-limitations.md:263` for a lock.
#[test]
fn a_window_and_a_lock_are_given_the_keyboard() {
    assert_eq!(places(&[("s.plm", &scene("kind: window", ESCAPE))]), []);
    assert_eq!(places(&[("s.plm", &scene("kind: lock", ESCAPE))]), []);
    let desktop = scene("anchor: top", &format!("windows win max 6\n{ESCAPE}"));
    assert_eq!(places(&[("s.plm", &desktop)]), []);
}

#[test]
fn any_surface_or_popup_of_the_scene_may_bring_it() {
    let second = scene("anchor: top", &format!("surface finder {{ size: 90, 90; keyboard: on_demand }}\n{ESCAPE}"));
    assert_eq!(places(&[("s.plm", &second)]), []);
    let popup = |more: &str| {
        scene("anchor: top", &format!("popup menu {{ at: 0, 0; size: 90, 90; open: open{more} }}\n{ESCAPE}"))
    };
    assert_eq!(places(&[("s.plm", &popup("; keyboard: true"))]), []);
    assert_eq!(places(&[("s.plm", &popup(""))]), [("s.plm".to_owned(), 5)]);
}

#[test]
fn the_logic_of_the_scene_waits_for_keys_too() {
    let logic = "--!strict\non(\"key_down\", function(name) log(name) end)\n";
    let silent = scene("anchor: top", "");
    assert_eq!(places(&[("s.plm", &silent), ("s.luau", logic)]), [("s.luau".to_owned(), 2)]);
    assert_eq!(places(&[("s.plm", &scene("keyboard: on_demand", "")), ("s.luau", logic)]), []);
    // The logic of no scene.
    assert_eq!(places(&[("s.plm", &silent), ("other.luau", logic)]), []);
    assert_eq!(places(&[("s.plm", &silent), ("s.luau", "on(\"press\", function() end)\n")]), []);
}

#[test]
fn the_files_that_a_scene_includes_are_followed() {
    let part = format!("// A file for the language 0.17.\npart Keys {{\n{ESCAPE}\n}}\n");
    let host = scene("anchor: top", "include \"keys.plm\"");
    assert_eq!(places(&[("s.plm", &host), ("keys.plm", &part)]), [("keys.plm".to_owned(), 3)]);
    // Alone, a part has no surface.
    assert_eq!(places(&[("keys.plm", &part)]), []);
    let asking =
        "// A file for the language 0.17.\npart Finder {\nsurface finder { size: 90, 90; keyboard: on_demand }\n}\n";
    let both = scene("anchor: top", "include \"keys.plm\"\ninclude \"finder.plm\"");
    assert_eq!(places(&[("s.plm", &both), ("keys.plm", &part), ("finder.plm", asking)]), []);
    // One of its files is not known: it may ask for the keyboard.
    assert_eq!(places(&[("s.plm", &both), ("keys.plm", &part)]), []);
}

#[test]
fn a_scene_shown_in_another_takes_its_keyboard() {
    let inner = scene("anchor: top", ESCAPE);
    let shell = scene("keyboard: on_demand", "mount \"inner.plm\" { at: 0, 0; size: 90, 90 }");
    assert_eq!(places(&[("inner.plm", &inner), ("shell.plm", &shell)]), []);
}
