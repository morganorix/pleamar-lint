//! `unknown-name`: for each sort of name, one that nothing has and a right one beside. The lines named are
//! those of pleamar 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;

/// The version of the engine whose names the rule holds.
const ENGINE: &str = "v0.9.0-exp.17";

/// What the rule says of these files.
fn check(sources: &[Source<'_>]) -> Vec<Finding> {
    let text = "[rules.unknown-name]\nfiles = [\"**/*\"]\n";
    let rules = active_rules(&Configuration::parse(text).unwrap());
    let rule = rules.first().unwrap();
    let mut findings = check_together(rule, sources, &[rule.name()]);
    findings.sort();
    findings
}

/// What it says of a scene and its logic.
fn said(scene: &str, logic: &str) -> Vec<Finding> {
    check(&[Source { path: "s.plm", text: scene }, Source { path: "s.luau", text: logic }])
}

/// Asserts one finding, a question or not, whose message holds `part`.
#[track_caller]
fn assert_one(findings: &[Finding], is_question: bool, part: &str) {
    let [only] = findings else { panic!("one finding is wanted for {part}: {findings:?}") };
    assert_eq!(only.doubt, is_question, "{}", only.message);
    assert!(only.message.contains(part), "{}", only.message);
}

#[test]
fn names_were_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read again its keys, services, actions and options, correct \
         `src/model/facts/engine_names.rs` and `src/model/facts/keys.txt`, then write the new version here"
    );
}

/// `src/platform/wayland.rs:3432` names a key as xkeysym does, `src/language/compiler.rs:12573` sorts the
/// modifiers, `src/render.rs:3705` leaves Shift out for a key that writes.
#[test]
fn key_that_no_keyboard_gives_is_a_fault() {
    for (written, right) in [
        ("Escap", "write `Escape`"),
        ("Space", "write `space`"),
        ("Page_Up", "write `Prior`"),
        ("Page_Down", "write `Next`"),
        ("Ctrl+Page_Down", "write `Ctrl+Next`"),
        ("ctrl+z", "write `Ctrl+z`"),
        ("Control+z", "`Control` is not a modifier"),
        ("Shift+question", "write `question`"),
        ("Shift+a", "write `A`"),
        ("Shift+Space", "write `space`"),
        ("XF86AudioPlay", "write `XF86XK_AudioPlay`"),
        ("Nonsense", "PLEAMAR_DEBUG_KEYS=1"),
    ] {
        let findings = said(&format!("scene A {{\n    on key {written} while open {{ n = 1 }}\n}}\n"), "");
        assert_one(&findings, false, right);
        assert_eq!(findings.first().map(|one| one.line), Some(2));
    }
    assert_one(&said("on keyup Space { n = 1 }", ""), false, "write `space`");
}

#[test]
fn key_of_the_engine_is_right() {
    for written in [
        "Escape",
        "space",
        "a",
        "A",
        "1",
        "Ctrl+0",
        "question",
        "Prior",
        "Next",
        "Return",
        "KP_Enter",
        "Super+Shift+Left",
        "Shift+F3",
        "Shift+Delete",
        "Shift+Tab",
        "Ctrl+Shift+z",
        "Ctrl+Alt+t",
        "XF86Back",
        "XF86Forward",
        "XF86XK_AudioPlay",
        "eacute",
    ] {
        assert_eq!(said(&format!("on key {written} {{ n = 1 }}"), ""), [], "{written}");
    }
    for written in ["space", "Escape", "a", "A", "Control_L"] {
        assert_eq!(said(&format!("on keyup {written} {{ n = 1 }}"), ""), [], "{written}");
    }
}

/// `src/render.rs:9719`: a key held is kept in lower case, without modifier.
#[test]
fn held_key_is_read_as_the_engine_keeps_it() {
    for (written, right) in
        [("A", "write `a`"), ("Page_Up", "write `Prior`"), ("Ctrl+a", "write `a`"), ("Space", "write `space`")]
    {
        assert_one(&said("", &format!("if held(\"{written}\") then print(1) end")), false, right);
    }
    for right in ["a", "Left", "space", "Shift_L", "1"] {
        assert_eq!(said("", &format!("if held(\"{right}\") then print(1) end")), []);
    }
    // The project's own `held`.
    assert_eq!(said("", "local function held(name) return name end\nprint(held(\"brightness\"))"), []);
}

const SCENE: &str = "scene A {
    text query = \"\"
    text title = \"\"
    input query { at: 9, 9 }
    input row.$k.name { at: 9, 9 }
    zone box close { at: 9, 9 }
    box shown { at: 9, 9 }
    Panel side { at: 9, 9 }
}
";

/// `src/logic_luau.rs:2466-2506`: the events of a zone and of a field go by their name.
#[test]
fn zone_and_field_that_no_scene_has_are_asked_about() {
    for (logic, meant) in [
        ("on(\"press:clsoe\", function() end)", "is `close` the one meant?"),
        ("on(\"drop:nowhere\", function() end)", "has a zone nor shape `nowhere`"),
        ("on(\"submit:qury\", function() end)", "is `query` the one meant?"),
        ("on(\"text:titel\", function() end)", "no scene file has a field `titel`"),
        ("focus(\"qery\")", "is `query` the one meant?"),
    ] {
        assert_one(&said(SCENE, logic), true, meant);
    }
}

#[test]
fn zone_and_field_of_a_scene_are_right() {
    for logic in [
        "on(\"press:close\", function() end)",
        // A rule that names a shape makes a zone of it.
        "on(\"press:shown\", function() end)",
        "on(\"enter:side.close\", function() end)",
        "on(\"text:query\", function() end)",
        "on(\"text:title\", function() end)",
        "on(\"submit:row.3.name\", function() end)",
        "focus(\"query\")",
        "focus()",
        "focus(nil)",
        "focus(\"\")",
        "local name = pick()\nfocus(name)",
    ] {
        assert_eq!(said(SCENE, logic), [], "{logic}");
    }
    // Without a scene, nothing can be said; nor when a scene that is not given may hold the name.
    assert_eq!(check(&[Source { path: "s.luau", text: "focus(\"query\")" }]), []);
    assert_eq!(said("include \"parts/other.plm\"\n", "focus(\"query\")"), []);
}

/// `docs/10-luau-logic.md`, `src/platform/`, `src/markdown.rs:111`.
#[test]
fn name_that_the_engine_does_not_have_is_asked_about() {
    for (logic, meant) in [
        ("sys.watch(\"worspaces\", print)", "is `workspaces` the one meant?"),
        ("sys.call(\"audio.volum\", 0.5)", "is `audio.volume` the one meant?"),
        ("local text = sys.ask(\"files.raed\", \"a.txt\")", "is `files.read` the one meant?"),
        ("sound.tone({ freq = 440, volum = 0.5 })", "is `volume` the one meant?"),
        ("stream.open(\"tab\", { conect = \"127.0.0.1:9\" })", "is `connect` the one meant?"),
        ("sys.watch(\"fps\", print)", "`fps`"),
        ("sound.play(\"a.wav\", { volum = 1 })", "is `volume` the one meant?"),
        ("microphone.open({ devise = \"usb\" })", "is `device` the one meant?"),
        ("run(\"ls\", {}, print, { cwdd = \"/\" })", "is `cwd` the one meant?"),
        ("spawn(\"ls\", {}, print, print, { eror = true })", "is `errors` the one meant?"),
        (
            "on(\"microphone\", function(e) if e.state == \"recording\" then print(1) end end)",
            "only `closed`, `error`, `open`",
        ),
        ("local shown = \"a ![b](icon){sise=2 fps=3}\"", "is `size` the one meant?"),
    ] {
        assert_one(&said(SCENE, logic), true, meant);
    }
    assert_one(&said("text t = \"a ![b](icon){sise=2 fps=3}\"", ""), true, "is `size` the one meant?");
}

#[test]
fn name_that_the_engine_has_is_right() {
    for logic in [
        "sys.watch(\"workspaces\", print)",
        "sys.watch(\"files:notes\", print)",
        "sys.call(\"audio.volume\", 0.5)",
        "sys.call(\"image.data\", \"cover\", bytes)",
        "sys.ask(\"live values\", print)",
        "on(\"microphone\", function() if ({}).state == \"other\" then print(1) end end)",
        "sound.tone({ freq = 440, volume = 0.5 })",
        "stream.open(\"tab\", { connect = \"127.0.0.1:9\" })",
        "sound.play(\"a.wav\", { volume = 1, pitch = 1, pan = 0, loop = true, delay = 5 })",
        "microphone.open({ device = \"usb\", rate = 16000, channels = 1 })",
        "run(\"ls\", {}, print, { stdin = \"a\", input = \"text\", output = \"text\", errors = true, env = {}, cwd = \"/\" })",
        "spawn(\"ls\", {}, print, print, { input = \"text\", errors = true, stdin = \"a\", env = {}, cwd = \"/\" })",
        // `src/platform/wayland.rs:3434`: a key without a name is said by its number.
        "if held(\"0x1008ff99\") then print(1) end",
        "on(\"microphone\", function(e) if e.state == \"open\" then print(e.state ~= \"closed\") end end)",
        "local shown = \"a ![b](icon){size=2 fps=3; rows=4}\"",
        "local other = { state = \"recording\" }\nif other.state == \"recording\" then print(1) end",
    ] {
        assert_eq!(said(SCENE, logic), [], "{logic}");
    }
}

/// `docs/11-language-reference.md:469` and `docs/10-luau-logic.md:632`.
#[test]
fn field_of_a_list_is_asked_about_when_it_looks_like_another() {
    let scene = "scene A {\n    model nets max 4 { sssid: text }\n    service network { networks: nets }\n}\n";
    assert_one(&said(scene, ""), true, "is `ssid` the one meant?");
    let scene = "scene A {\n    model rows max 4 { label: text; enabled: bool = true }\n}\n";
    for logic in ["model.rows = { { lable = \"Open\" } }", "model[\"Menu.rows\"] = { { lable = \"Open\" } }"] {
        assert_one(&said(scene, logic), true, "is `label` the one meant?");
    }
}

#[test]
fn field_of_its_own_is_right() {
    // A field that the scene keeps for itself, beside those of the service.
    let scene = "scene A {\n    model nets max 4 { ssid: text; opened: bool = false }\n    service network { networks: nets }\n}\n";
    assert_eq!(said(scene, ""), []);
    let scene = "scene A {\n    model rows max 4 { label: text }\n}\n";
    // What the scene does not show stays in the row for the logic.
    assert_eq!(said(scene, "model.rows = { { label = \"Open\", labels = 3, key = \"a\" } }"), []);
    // Fields that come from another file are not all known.
    let scene = "scene A {\n    model rows max 4 { include \"Link.plm\"\n title: text }\n}\n";
    assert_eq!(said(scene, "model.rows = { { titel = \"Open\" } }"), []);
}
