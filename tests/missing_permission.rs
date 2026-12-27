//! `missing-permission`: for each thing that the engine refuses, a faulty case, a right one beside, and
//! what is only asked about. The lines named are those of pleamar 0.9.0-exp.17.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;

/// The version of the engine whose permissions the rule knows.
const ENGINE: &str = "v0.9.0-exp.17";

/// What `missing-permission` says of files, given as path then content.
fn check(files: &[(&str, &str)]) -> Vec<Finding> {
    let text = "[rules.missing-permission]\nfiles = [\"**/*\"]\n";
    let rules = active_rules(&Configuration::parse(text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

/// What it says of a scene that allows `written` and whose logic is `logic`.
fn said(written: &str, logic: &str) -> Vec<Finding> {
    check(&[("s.plm", &format!("scene Demo {{\n    permissions {{ {written} }}\n}}\n")), ("s.luau", logic)])
}

/// Asserts one fault in the logic, which says to write `advice`, and nothing once `allowed` is written.
#[track_caller]
fn assert_refused(written: &str, logic: &str, advice: &str, allowed: &str) {
    let findings = said(written, logic);
    let [one] = findings.as_slice() else { panic!("one fault for {logic}: {findings:?}") };
    assert!(!one.doubt, "a fault, not a question: {one:?}");
    assert_eq!((one.path.as_str(), one.line), ("s.luau", 1));
    assert!(one.message.contains(advice), "{}", one.message);
    assert_eq!(said(allowed, logic), [], "{allowed} allows {logic}");
}

/// Asserts one question, on `line` of `path`, which holds `part`.
#[track_caller]
fn assert_asked(findings: &[Finding], path: &str, line: usize, part: &str) {
    let [one] = findings else { panic!("one question: {findings:?}") };
    assert!(one.doubt, "a question, not a fault: {one:?}");
    assert_eq!((one.path.as_str(), one.line), (path, line));
    assert!(one.message.contains(part), "{}", one.message);
}

#[test]
fn permissions_were_read_in_the_engine_that_the_ci_takes() {
    let workflow = include_str!("../.github/workflows/check.yml");
    assert!(
        workflow.contains(&format!("PLEAMAR_TAG: {ENGINE}\n")),
        "the CI takes another engine: read `src/permissions.rs` and `src/logic_luau.rs` of pleamar again, correct \
         `src/model/facts/permissions.rs` and `src/model/facts/guarded.rs`, then write the new version here"
    );
}

/// `run` (`logic_luau.rs:1915`) and `spawn` (`:2000`), compared by `command_allowed` (`permissions.rs:196`).
#[test]
fn program_that_is_not_allowed_is_a_fault() {
    assert_refused("services: \"clock\"", "run(\"date\")\n", "add `run: \"date\"`", "run: \"date\"");
    assert_refused("run: \"date\"", "spawn(\"grim\", {}, f)\n", "add `run: \"grim\"`", "run: \"grim\"");
    assert_refused("run: \"date\"", "local tool = \"grim\"; run(tool)\n", "`run: \"grim\"`", "run: \"grim\"");
}

/// `command_refused` (`permissions.rs:208`): the words written after the program are asked for too.
#[test]
fn program_allowed_with_other_arguments_is_a_fault() {
    let logic = "run(\"git\", { \"push\" })\n";
    assert_refused("run: \"git status\"", logic, "allows only `git status`", "run: \"git push\"");
    assert_eq!(said("run: \"git\"", logic), []);
    // More arguments than what is allowed pass; those that the code does not write are asked about.
    assert_eq!(said("run: \"git status\"", "run(\"git\", { \"status\", \"-s\" })\n"), []);
    assert_asked(&said("run: \"git status\"", "run(\"git\", { given() })\n"), "s.luau", 1, "`git`");
}

/// `service_refused` (`permissions.rs:221`): listening is not commanding.
#[test]
fn service_that_is_not_allowed_is_a_fault() {
    for (written, logic, advice, allowed) in [
        ("run: \"date\"", "sys.watch(\"audio\", f)\n", "`services: \"audio\"`", "services: \"audio\""),
        ("run: \"date\"", "sys.ask(\"battery\", f)\n", "`services: \"battery\"`", "services: \"battery.*\""),
        (
            "services: \"audio\"",
            "sys.call(\"audio.volume\", 1)\n",
            "`services: \"audio.volume\"`",
            "services: \"audio.*\"",
        ),
        ("services: \"clock\"", "sound.play(\"a.ogg\")\n", "`services: \"sound", "services: \"sound.*\""),
    ] {
        assert_refused(written, logic, advice, allowed);
    }
}

/// The `service` of a scene (`logic_luau.rs:1067`) stays silent.
#[test]
fn service_of_a_scene_that_is_not_allowed_is_a_fault() {
    let scene = |allowed: &str| {
        format!(
            "scene Demo {{\n    permissions {{ services: {allowed} }}\n    service clock as now {{ time: text }}\n}}\n"
        )
    };
    let findings = check(&[("s.plm", &scene("\"audio\""))]);
    let [one] = findings.as_slice() else { panic!("one fault: {findings:?}") };
    assert!(!one.doubt && one.line == 3 && one.message.contains("`service clock` stays silent"), "{one:?}");
    assert_eq!(check(&[("s.plm", &scene("\"clock\""))]), []);
}

/// `say_allowed` (`permissions.rs:244`).
#[test]
fn scene_that_is_not_allowed_is_a_fault() {
    let logic = "sys.call(\"say\", \"bar\", \"emit open\")\n";
    assert_refused("services: \"say:menu\"", logic, "`services: \"say:bar\"`", "services: \"say:bar\"");
}

/// `host_allowed` (`permissions.rs:290`): this machine is always allowed.
#[test]
fn machine_that_is_not_allowed_is_a_fault() {
    let services = "services: \"stream\"";
    let logic = "stream.open(\"tab\", { connect = \"cam.local:8080\" })\n";
    assert_refused(services, logic, "`hosts: \"cam.local:8080\"`", &format!("{services}; hosts: \"cam.local\""));
    assert_eq!(said(services, "stream.open(\"tab\", { connect = \"127.0.0.1:8080\" })\n"), []);
}

/// `stream.open` starts what `spawn` holds, whatever way it is written.
#[test]
fn program_of_a_stream_is_compared_as_it_is_given() {
    let allowed = "services: \"stream\"; run: \"cat a\"";
    let opened = |list: &str| format!("local list = {list}\nstream.open(\"tab\", {{ spawn = list }})\n");
    let refused = said(allowed, &opened("{ \"cat\", \"b\" }"));
    assert!(refused.len() == 1 && !refused[0].doubt, "{refused:?}");
    assert_eq!(said(allowed, &opened("{ \"cat\", \"a\" }")), []);
    // What is added is not followed: the command is asked about, never affirmed.
    let added = said(allowed, &opened("{ \"cat\" }\ntable.insert(list, \"a\")"));
    assert!(added.iter().all(|one| one.doubt), "{added:?}");
    // Each of the two programs is one that may start.
    let either = said(allowed, &opened("chosen and { \"cat\", \"a\" } or { \"grim\" }"));
    assert!(either.iter().any(|one| one.message.contains("`grim`")), "{either:?}");
}

#[test]
fn call_without_parentheses_is_read() {
    assert_refused("", "run \"date\"\n", "`run: \"date\"`", "run: \"date\"");
}

/// `env_refused` (`permissions.rs:82`): only what decides the code that runs, for a scene.
#[test]
fn variable_that_is_not_allowed_is_a_fault() {
    let logic = "run(\"date\", {}, f, { env = { LD_PRELOAD = \"x.so\" } })\n";
    let findings = said("run: \"date\"", logic);
    let [one] = findings.as_slice() else { panic!("one fault: {findings:?}") };
    assert!(!one.doubt && one.message.contains("`env: \"LD_PRELOAD\"`"), "{one:?}");
    // Allowed, the same variable is asked about: it lets any code run.
    assert_asked(&said("run: \"date\"; env: \"LD_PRELOAD\"", logic), "s.plm", 2, "`env: \"LD_PRELOAD\"`");
    assert_eq!(said("run: \"date\"", "run(\"date\", {}, f, { env = { GREETING = \"x\" } })\n"), []);
}

/// CWE-250: what lets any command run (`INTERPRETERS`, `permissions.rs:37`), or any scene be ordered.
#[test]
fn permission_that_allows_anything_is_a_question() {
    assert_asked(&said("run: \"sh\"", "run(\"sh\", { \"a.sh\" })\n"), "s.plm", 2, "any command");
    assert_eq!(said("run: \"sh a.sh\"", "run(\"sh\", { \"a.sh\" })\n"), []);
    let logic = "sys.call(\"say\", \"bar\", \"emit open\")\n";
    assert_asked(&said("services: \"say:*\"", logic), "s.plm", 2, "any scene");
}

#[test]
fn service_of_a_library_that_its_scene_does_not_allow_is_a_question() {
    let library = "library Vol {\n    service audio as vol { volume: number }\n}\n";
    let scene = "import \"l.plm\"\nscene Demo {\n}\n";
    assert_asked(&check(&[("s.plm", scene), ("l.plm", library)]), "s.plm", 1, "the library `Vol`");
    let allowed = "import \"l.plm\"\nscene Demo {\n    permissions { services: \"audio\" }\n}\n";
    assert_eq!(check(&[("s.plm", allowed), ("l.plm", library)]), []);
}

#[test]
fn what_cannot_be_read_is_asked_and_never_affirmed() {
    // The permissions may be in the file that is not found.
    let scene = "scene Demo {\n    include \"lost.plm\"\n}\n";
    assert_asked(&check(&[("s.plm", scene), ("s.luau", "run(\"date\")\n")]), "s.luau", 1, "`lost.plm` is not found");
    // Two scenes share a file, and one of them allows it.
    let logic = "require(\"shared\")\n";
    let files = [
        ("a.plm", "scene A {\n    permissions { run: \"date\" }\n}\n"),
        ("a.luau", logic),
        ("b.plm", "scene B {\n}\n"),
        ("b.luau", logic),
        ("shared.luau", "run(\"date\")\n"),
    ];
    assert_asked(&check(&files), "shared.luau", 1, "`a.plm` allows it");
}

/// A probe asks whether it is allowed: the refusal is the answer that it waits for.
#[test]
fn call_whose_refusal_is_caught_is_asked_about() {
    for logic in [
        "local isAllowed = pcall(sys.ask, \"clipboard\")\n",
        "pcall(function() run(\"grim\") end)\n",
        "xpcall(function() run(\"grim\") end, print)\n",
        "xpcall(run, print, \"grim\")\n",
        "local tool = \"grim\"; pcall(run, tool)\n",
    ] {
        assert_asked(&said("run: \"date\"", logic), "s.luau", 1, "catches the refusal");
    }
    let [fault] = &said("run: \"date\"", "pcall(print)\nrun(\"grim\")\n")[..] else { panic!("one fault") };
    assert!(!fault.doubt, "{fault:?}");
}

#[test]
fn what_is_not_a_call_of_the_engine_says_nothing() {
    let nothing = "run: \"date\"";
    for logic in [
        "local function run(name) return name end\nrun(\"grim\")\n",
        "tool.run(\"grim\")\n",
        "run(given())\n",
        "-- run(\"grim\")\n",
        "local sys = {}\nsys.call(\"audio.volume\")\n",
        "focus(\"query\")\nfocus()\nif held(\"Left\") then print(1) end\n",
    ] {
        assert_eq!(said(nothing, logic), [], "{logic}");
    }
    // A logic that no scene brings has no permissions to compare.
    assert_eq!(check(&[("alone.luau", "run(\"date\")\n")]), []);
}
