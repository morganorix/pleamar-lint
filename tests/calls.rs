//! `file-dependency`: a missing module, files or folders in a circle, an import that serves nothing;
//! each with a right case beside the faulty one, and nothing that `layer-call` already says.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;
use repository::Project;
use std::fs;
use std::os::unix::fs::symlink;

/// Files, as path then content.
type Files<'text> = &'text [(&'text str, &'text str)];

fn check(rule: &str, files: Files<'_>) -> Vec<Finding> {
    let text = format!("[rules.{rule}]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n");
    let rules = active_rules(&Configuration::parse(&text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

fn found(files: Files<'_>) -> Vec<Finding> {
    check("file-dependency", files)
}

fn places(findings: &[Finding]) -> Vec<(&str, usize, bool)> {
    findings.iter().map(|one| (one.path.as_str(), one.line, one.doubt)).collect()
}

const SCENE: (&str, &str) = ("app/s.plm", "scene S {\n}\n");

#[test]
fn module_that_no_folder_holds_is_a_fault_with_the_place_looked_in() {
    let findings = found(&[
        SCENE,
        ("app/s.luau", "local a = require(\"part/a\")\n"),
        ("app/part/a.luau", "return require(\"b\")\n"),
    ]);
    assert_eq!(places(&findings), [("app/part/a.luau", 1, false)], "{findings:?}");
    let message = &findings[0].message;
    assert!(message.contains("`b.luau`") && message.contains("`app`"), "{message}");
}

#[test]
fn module_is_looked_for_from_the_logic_of_the_scene() {
    let logic = ("app/s.luau", "local a = require(\"part/a\")\n");
    let files = [SCENE, logic, ("app/part/a.luau", "return require(\"part/b\")\n"), ("app/part/b.luau", "return 1\n")];
    assert_eq!(found(&files), []);
}

#[test]
fn name_that_the_engine_refuses_is_a_fault_even_when_the_file_exists() {
    for module in ["../shared/b", "./b", "b.luau", "/b", "part//b", ""] {
        let logic = format!("\nrequire(\"{module}\")\n");
        let files =
            [SCENE, ("app/s.luau", logic.as_str()), ("app/b.luau", "return 1\n"), ("shared/b.luau", "return 1\n")];
        let findings = found(&files);
        assert_eq!(places(&findings), [("app/s.luau", 2, false)], "{module}: {findings:?}");
        assert!(findings[0].message.contains("refused by the engine"), "{findings:?}");
    }
}

#[test]
fn module_found_from_one_of_two_scenes_is_no_fault() {
    let files = [
        SCENE,
        ("app/s.luau", "require(\"in/a\")\n"),
        ("app/in/t.plm", "scene T {\n}\n"),
        ("app/in/t.luau", "require(\"a\")\n"),
        ("app/in/a.luau", "return require(\"b\")\n"),
        ("app/in/b.luau", "return 1\n"),
    ];
    assert_eq!(found(&files), []);
}

#[test]
fn what_cannot_be_known_of_a_module_is_not_said() {
    let logic = "local a = require(\"x/\" .. name)\npcall(function() return require(\"extra\") end)\n";
    let files = [SCENE, ("app/s.luau", logic), ("tool/alone.luau", "require(\"nowhere\")\n")];
    assert_eq!(found(&files), []);
    // The logic of a part is no start: the engine never looks from its folder.
    let part = [("in/p.plm", "part P {\n}\n"), ("in/p.luau", "require(\"in/q\")\n"), ("in/q.luau", "return 1\n")];
    assert_eq!(found(&part), []);
}

#[test]
fn module_that_exists_without_being_read_is_found_and_its_loss_is_told() {
    let table = "[rules.file-dependency]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\nexclude = [\"app/made/**\"]\n";
    let files = [
        (".pleamar-lint/config.toml", table),
        ("app/s.plm", SCENE.1),
        ("app/s.luau", "require(\"linked\")\nrequire(\"made/list\")\n"),
        ("app/made/list.luau", "return 1\n"),
        ("shared/linked.luau", "return 1\n"),
    ];
    let project = Project::new("calls-unread", &files);
    let link = project.0.join("app/linked.luau");
    symlink("../shared/linked.luau", &link).unwrap();
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    // A result kept from the first pass would hide the loss.
    fs::remove_file(link).unwrap();
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("app/s.luau:1:") && !shown.contains("app/s.luau:2:"), "{shown}");
}

#[test]
fn files_in_a_circle_are_one_fault_on_the_first_require() {
    let findings = found(&[
        SCENE,
        ("app/s.luau", "require(\"a\")\n"),
        ("app/a.luau", "\nlocal b = require(\"b\")\nlocal again = require(\"b\")\n"),
        ("app/b.luau", "local c = require(\"c\")\n"),
        ("app/c.luau", "local a = require(\"a\")\n"),
    ]);
    assert_eq!(places(&findings), [("app/a.luau", 2, false)], "{findings:?}");
    let round = "`app/a.luau` → `app/b.luau` → `app/c.luau` → `app/a.luau`";
    assert!(findings[0].message.contains(round), "{findings:?}");
}

/// `src/logic_luau.rs:2262`: a module is kept once read; one asked for later finds the other whole.
#[test]
fn a_require_that_waits_for_a_call_closes_no_circle() {
    let later = |code| {
        [SCENE, ("app/s.luau", "require(\"a\")\n"), ("app/a.luau", code), ("app/b.luau", "local a = require(\"a\")\n")]
    };
    assert_eq!(found(&later("local function f() return require(\"b\") end\nreturn f\n")), []);
    assert_eq!(found(&later("return { open = function() return require(\"b\") end }\n")), []);
    // What is around it runs at once.
    assert_eq!(found(&later("local b = require(\"b\")\nlocal function f() return b end\n")).len(), 1);
}

#[test]
fn a_function_that_its_file_calls_at_once_waits_for_nothing() {
    let around = |code| {
        [SCENE, ("app/s.luau", "require(\"a\")\n"), ("app/a.luau", code), ("app/b.luau", "local a = require(\"a\")\n")]
    };
    for code in [
        "(function() require(\"b\") end)()\n",
        "local function f() require(\"b\") end\nf()\n",
        "local f = function() require(\"b\") end\nf()\n",
        "local function f() require(\"b\") end\nlocal function g() f() end\ng()\n",
    ] {
        assert_eq!(found(&around(code)).len(), 1, "{code}");
    }
    for code in [
        "local function f() require(\"b\") end\nlocal function g() f() end\nreturn g\n",
        "local function f() require(\"b\") f() end\nreturn f\n",
        "local f = function() require(\"b\") end\nf = print\nf()\n",
        "local t = {}\nlocal function f() require(\"b\") end\nt.f()\nreturn f\n",
    ] {
        assert_eq!(found(&around(code)), [], "{code}");
    }
}

#[test]
fn two_circles_through_one_file_are_two_faults() {
    let findings = found(&[
        SCENE,
        ("app/s.luau", "require(\"a\")\n"),
        ("app/a.luau", "require(\"b\")\nrequire(\"c\")\n"),
        ("app/b.luau", "require(\"a\")\n"),
        ("app/c.luau", "require(\"a\")\n"),
    ]);
    assert_eq!(places(&findings), [("app/a.luau", 1, false), ("app/a.luau", 2, false)], "{findings:?}");
}

#[test]
fn files_that_share_a_module_are_in_no_circle() {
    let files = [
        SCENE,
        ("app/s.luau", "require(\"a\")\nrequire(\"b\")\n"),
        ("app/a.luau", "require(\"c\")\n"),
        ("app/b.luau", "require(\"c\")\n"),
        ("app/c.luau", "return 1\n"),
    ];
    assert_eq!(found(&files), []);
}

/// Two folders that require each other, by files that are in no circle.
const FOLDERS: [(&str, &str); 6] = [
    ("s.plm", "scene S {\n}\n"),
    ("s.luau", "require(\"low/a\")\n"),
    ("low/a.luau", "require(\"high/b\")\n"),
    ("high/b.luau", "return 1\n"),
    ("high/c.luau", "require(\"low/d\")\n"),
    ("low/d.luau", "return 1\n"),
];

#[test]
fn folders_in_a_circle_without_files_in_one_are_one_doubt() {
    let findings = found(&FOLDERS);
    assert_eq!(places(&findings), [("high/c.luau", 1, true)], "{findings:?}");
    assert!(findings[0].message.contains("`high` and `low` require each other"), "{findings:?}");
}

#[test]
fn folders_whose_files_are_in_a_circle_are_not_asked_about_too() {
    let mut files = FOLDERS;
    files[3].1 = "require(\"low/a\")\n";
    let findings = found(&files);
    assert_eq!(places(&findings), [("high/b.luau", 1, false)], "{findings:?}");
}

#[test]
fn folders_that_go_one_way_are_not_asked_about() {
    assert_eq!(found(&FOLDERS[..4]), []);
}

#[test]
fn three_folders_in_a_circle_are_one_doubt() {
    let findings = found(&[
        ("s.plm", "scene S {\n}\n"),
        ("s.luau", "require(\"a/one\")\n"),
        ("a/one.luau", "require(\"b/one\")\n"),
        ("b/one.luau", "return 1\n"),
        ("b/two.luau", "require(\"c/one\")\n"),
        ("c/one.luau", "return 1\n"),
        ("c/two.luau", "require(\"a/two\")\n"),
        ("a/two.luau", "return 1\n"),
    ]);
    assert_eq!(places(&findings), [("a/one.luau", 1, true)], "{findings:?}");
    assert!(findings[0].message.contains("`a` → `b` → `c` → `a`"), "{findings:?}");
}

#[test]
fn import_whose_names_are_not_read_is_a_fault() {
    let files = [
        ("s.plm", "import \"k.plm\"\nimport \"m.plm\" as m\nscene S {\n    m.Chip()\n}\n"),
        ("k.plm", "library K {\n    let WIDE = 40\n    component One() {\n        box { size: WIDE, 4 }\n    }\n}\n"),
        ("m.plm", "library M {\n    let WIDE = 20\n    component Chip() {\n    }\n}\n"),
    ];
    let findings = found(&files);
    assert_eq!(places(&findings), [("s.plm", 1, false)], "{findings:?}");
    assert!(findings[0].message.contains("`k.plm`"), "{findings:?}");
}

#[test]
fn name_read_in_another_file_of_the_scene_is_enough() {
    let files = [
        ("s.plm", "import \"k.plm\"\nscene S {\n    include \"p.plm\"\n}\n"),
        ("p.plm", "part P {\n    box { size: WIDE, 4 }\n}\n"),
        ("k.plm", "library K {\n    let WIDE = 40\n}\n"),
    ];
    assert_eq!(found(&files), []);
}

#[test]
fn import_that_hands_on_what_is_read_is_not_a_fault() {
    let files = [
        ("s.plm", "import \"all.plm\"\nscene S {\n    One()\n}\n"),
        ("all.plm", "import \"k.plm\"\nlibrary All {\n}\n"),
        ("k.plm", "library K {\n    component One() {\n    }\n}\n"),
    ];
    assert_eq!(found(&files), []);
}

#[test]
fn library_that_does_something_by_itself_is_not_judged() {
    let scene = ("s.plm", "import \"k.plm\"\nscene S {\n}\n");
    let own =
        ["fact on = false", "text label", "event go", "translations es {\n    \"a\" = \"b\"\n}", "font file \"f.ttf\""];
    for one in own {
        let library = format!("library K {{\n    let WIDE = 40\n    {one}\n}}\n");
        assert_eq!(found(&[scene, ("k.plm", &library)]), [], "{one}");
    }
    let logic = [scene, ("k.plm", "library K {\n}\n"), ("k.luau", "log(\"on\")\n")];
    assert_eq!(found(&logic), []);
}

#[test]
fn import_is_not_judged_without_all_the_files_of_the_scene() {
    let library = ("k.plm", "library K {\n    let WIDE = 40\n}\n");
    let files = [("s.plm", "import \"k.plm\"\nscene S {\n    include \"gone.plm\"\n}\n"), library];
    assert_eq!(found(&files), []);
    // No scene reaches this one.
    assert_eq!(found(&[("l.plm", "import \"k.plm\"\nlibrary L {\n}\n"), library]), []);
}

/// Two folders whose libraries import each other's, `call` being what the low one takes there.
fn imports(call: &str) -> Vec<(&'static str, String)> {
    vec![
        ("s.plm", "import \"high/a.plm\"\nimport \"low/c.plm\"\nscene S {\n    A()\n    C()\n}\n".to_owned()),
        (
            "high/a.plm",
            "import \"../low/b.plm\"\nlibrary LA {\n    component A() {\n        B()\n    }\n}\n".to_owned(),
        ),
        ("low/b.plm", "library LB {\n    component B() {\n    }\n}\n".to_owned()),
        (
            "low/c.plm",
            format!("import \"../high/d.plm\"\nlibrary LC {{\n    component C() {{\n        {call}\n    }}\n}}\n"),
        ),
        ("high/d.plm", "library LD {\n    let WIDE = 40\n    component D() {\n    }\n}\n".to_owned()),
    ]
}

#[test]
fn folders_whose_scenes_import_each_other_are_one_finding_among_the_rules() {
    let of = |rule: &str, call: &str| {
        let files = imports(call);
        let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (*path, text.as_str())).collect();
        places(&check(rule, &files)).len()
    };
    let value = "box { size: WIDE, 4 }";
    assert_eq!((of("file-dependency", value), of("layer-call", value)), (1, 0));
    assert_eq!((of("file-dependency", "D()"), of("layer-call", "D()")), (0, 1));
}
