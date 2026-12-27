//! `unguarded-control`, and what `unsafe-script` says of a typed password: for each precaution, a case that
//! lacks it and a right one beside. The lines named are those of pleamar 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;

/// The version of the engine whose documentation the rule follows.
const ENGINE: &str = "v0.9.0-exp.17";

/// What the rule `name` says of a scene and its logic.
fn check(name: &str, scene: &str, logic: &str) -> Vec<Finding> {
    let text = format!("[rules.{name}]\nfiles = [\"**/*\"]\n");
    let rules = active_rules(&Configuration::parse(&text).unwrap());
    let rule = rules.first().unwrap();
    let sources = [Source { path: "s.plm", text: scene }, Source { path: "s.luau", text: logic }];
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

fn said(scene: &str, logic: &str) -> Vec<Finding> {
    check("unguarded-control", scene, logic)
}

/// Asserts questions only, at these lines and with these parts, in the order of the files.
#[track_caller]
fn assert_asked(findings: &[Finding], wanted: &[(&str, usize, &str)]) {
    let places: Vec<(&str, usize)> = findings.iter().map(|one| (one.path.as_str(), one.line)).collect();
    let expected: Vec<(&str, usize)> = wanted.iter().map(|&(path, line, _)| (path, line)).collect();
    assert_eq!(places, expected, "{findings:?}");
    for (one, (_, _, part)) in findings.iter().zip(wanted) {
        assert!(one.doubt, "a question, not a fault: {one:?}");
        assert!(one.message.contains(part), "{}", one.message);
    }
}

#[test]
fn precautions_were_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read again the lines that this file names, correct \
         `src/model/rules/unguarded_control.rs`, then write the new version here"
    );
}

/// `docs/11-language-reference.md:722`, `:2414`, `docs/13-*.md:19` and `:38`.
#[test]
fn password_shown_as_it_is_typed_is_asked_about() {
    for field in [
        "input password { at: 9, 9 }",
        "input lock.user_password { at: 9, 9 }",
        "input answer { at: 9, 9; placeholder: \"Your password\" }",
        "input answer { at: 9, 9; label: \"Passphrase of the key\" }",
        "input code { at: 9, 9; placeholder: \"PIN code\"; agent: no }",
        "input pwd { at: 9, 9; secret: false }",
    ] {
        assert_asked(&said(field, ""), &[("s.plm", 1, "secret: true")]);
    }
}

#[test]
fn password_hidden_and_other_fields_are_right() {
    for field in [
        "input password { at: 9, 9; secret: true }",
        "input password { at: 9, 9; secret: not shown }",
        "input pin { at: 9, 9; placeholder: \"PIN code\"; agent: hidden }",
        "input query { at: 9, 9; placeholder: \"Search your passwords\" }",
        "input bluetoothPin { at: 9, 9; placeholder: \"Code\"; label: \"Pairing code\" }",
        "text password = \"\"",
        "text \"Password\" { at: 9, 9 }",
    ] {
        assert_eq!(said(field, ""), [], "{field}");
    }
}

/// A lock, with what `rule` and the logic do of `locked`.
fn lock(rule: &str, logic: &str) -> Vec<Finding> {
    let scene = format!(
        "scene S {{\n    fact locked = false\n    on press b {{ locked = true }}\n    {rule}\n    surface l {{\n        kind: lock\n        open: locked\n    }}\n}}\n"
    );
    said(&scene, logic)
}

/// `docs/11-language-reference.md:722`: the surface goes when `open:` stops being true.
#[test]
fn lock_that_nothing_opens_again_is_asked_about() {
    assert_asked(&lock("", ""), &[("s.plm", 5, "`locked`")]);
    assert_asked(&lock("", "fact.locked = true\nfact[\"locked\"] = true\n"), &[("s.plm", 5, "`locked`")]);
}

#[test]
fn lock_whose_fact_says_its_kind_is_read() {
    let scene = "fact locked: bool = false\nsurface l { kind: lock; open: locked }\n";
    assert_asked(&said(scene, ""), &[("s.plm", 2, "`locked`")]);
}

#[test]
fn lock_that_something_opens_again_is_right() {
    assert_eq!(lock("on still locked for 5s while locked { locked = false }", ""), []);
    assert_eq!(lock("on press b { locked = not locked }", ""), []);
    assert_eq!(lock("on press b { toggle locked }", ""), []);
    assert_eq!(lock("", "fact.locked = false\n"), []);
    assert_eq!(lock("", "fact[\"locked\"] = false\n"), []);
    assert_eq!(lock("", "release(\"locked\")\n"), []);
    assert_eq!(lock("", "for _, name in names do fact[name] = false end\n"), []);
    // Where the state comes from is not known.
    assert_eq!(said("surface l { kind: lock; open: session.locked }", ""), []);
}

/// `docs/11-language-reference.md:744`: the field and the button that lets a program through.
#[test]
fn answer_to_polkit_that_an_agent_can_give_is_asked_about() {
    let scene = "input answer { at: 9, 9; secret: true }\nbox allow { at: 9, 9 }\nzone box no { at: 9, 9 }\n\
                 on press allow { emit allowed }\non press no { emit refused }\n";
    let direct = "on(\"allowed\", function() sys.call(\"polkit.answer\", text.answer) end)\n\
                  on(\"refused\", function() sys.call(\"polkit.cancel\") end)\n";
    let wanted = [("s.plm", 1, "`answer`"), ("s.plm", 2, "`allow`")];
    assert_asked(&said(scene, direct), &wanted);
    let kept = "on(\"allowed\", function()\n    local typed = text[\"answer\"]\n    sys.call(\"polkit.answer\", typed)\nend)\n";
    assert_asked(&said(scene, kept), &wanted);
    let sent = "on(\"submit:answer\", function(typed) sys.call(\"polkit.answer\", typed) end)\n";
    assert_asked(&said(scene, sent), &wanted[..1]);
    let right = scene.replace("on press allow", "on press right allow");
    assert_asked(&said(&right, direct), &wanted);
    let guarded = scene
        .replace("secret: true", "secret: true; agent: no")
        .replace("allow { at: 9, 9", "allow { at: 9, 9; agent: no");
    assert_eq!(said(&guarded, direct), []);
    // Another field of the same logic.
    assert_eq!(said(scene, "on(\"allowed\", function() sys.call(\"network.connect\", \"n\", text.answer) end)\n"), []);
}

/// `docs/12-agents.md:159`: the final word over paying and deleting.
#[test]
fn final_action_that_an_agent_can_take_is_asked_about() {
    for label in ["Delete everything", "Delete all files", "Erase all", "Pay {total} €"] {
        let scene = format!("box go {{ at: 9, 9; label: \"{label}\" }}\n");
        assert_asked(&said(&scene, ""), &[("s.plm", 1, "agent: no")]);
        assert_eq!(said(&scene.replace(" }", "; agent: no }"), ""), []);
    }
    for label in ["Delete this note", "Clear all", "Show all deleted files", "Payments", "All"] {
        assert_eq!(said(&format!("box go {{ at: 9, 9; label: \"{label}\" }}\n"), ""), [], "{label}");
    }
}

/// `reply` (`platform/bluez.rs:626`): the `pairing_id` first.
#[test]
fn answer_to_a_pairing_without_its_question_is_asked_about() {
    for logic in [
        "sys.call(\"bluetooth.confirm\")\n",
        "sys.call(\"bluetooth.cancel\")\n",
        "sys.call(\"bluetooth.answer\", text.code)\n",
    ] {
        assert_asked(&said("", logic), &[("s.luau", 1, "`pairing_id`")]);
    }
    for logic in [
        "sys.call(\"bluetooth.confirm\", b.pairing_id)\n",
        "sys.call(\"bluetooth.answer\", id, text.code)\n",
        "sys.call(\"bluetooth.answer\", table.unpack(given))\n",
        "sys.call(\"bluetooth.connect\", address)\n",
    ] {
        assert_eq!(said("", logic), [], "{logic}");
    }
}

/// `docs/10-luau-logic.md:42`: the input of a program never touches its arguments.
#[test]
fn typed_password_given_as_an_argument_is_asked_about() {
    let scene = "input pw { at: 9, 9; secret: true }\ninput town { at: 9, 9 }\n";
    let unsafe_script = |logic: &str| check("unsafe-script", scene, logic);
    for logic in [
        "on(\"submit:pw\", function(typed) run(\"sudo\", { \"-S\", \"-v\", typed }, done) end)\n",
        "on(\"go\", function() run(\"tool\", { \"--password=\" .. text.pw }, done) end)\n",
        "on(\"go\", function() run(\"sh\", { \"-c\", \"tool \" .. text[\"pw\"] }, done) end)\n",
    ] {
        assert_asked(&unsafe_script(logic), &[("s.luau", 1, "`pw`")]);
    }
    for logic in [
        "on(\"submit:pw\", function(typed) run(\"sudo\", { \"-S\", \"-v\" }, done, { input = typed .. \"\\n\" }) end)\n",
        "on(\"submit:town\", function(typed) run(\"weather\", { typed }, done) end)\n",
        "on(\"other\", function(typed) run(\"tool\", { typed }, done) end)\n",
        "on(\"go\", function() run(\"tool\", { if text.pw == \"\" then \"-n\" else \"-S\" }, done) end)\n",
    ] {
        assert_eq!(unsafe_script(logic), [], "{logic}");
    }
}
