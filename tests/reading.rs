//! One run reads and cuts each file once, shares one map between the rules that judge the same
//! files, and says the same thing on one core and on several.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::ReadFile;
use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::maps::Maps;
use pleamar_lint::model::rules::{
    ActiveRule, Context, active_rules, check_read_file, check_read_together, check_together,
};
use pleamar_lint::model::source::Source;
use repository::Project;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// The rules of the `tables`, in the order of their names.
fn rules(tables: &str) -> Vec<ActiveRule> {
    active_rules(&Configuration::parse(tables).unwrap())
}

const LIBRARY: &str = "library K {
    component Chip() { size: 40, 20
        box { from: 0, 0; size: 40, 20; corner: 4 }
    }
    component One() { Chip() }
}
";
const SCENE: &str =
    "import \"k.plm\"\nscene S {\n    Chip()\n    One()\n    box { from: 5, 5; size: 40, 20; corner: 4 }\n}\n";
const FILES: [Source<'static>; 2] = [Source { path: "k.plm", text: LIBRARY }, Source { path: "s.plm", text: SCENE }];

const MAPPING: [&str; 3] = ["layer-call", "redrawn-motion", "redrawn-shape"];

fn sorted(mut findings: Vec<Finding>) -> Vec<Finding> {
    findings.sort();
    findings
}

#[test]
fn rules_of_the_same_files_share_one_map() {
    let tables: Vec<String> = MAPPING.iter().map(|name| format!("[rules.{name}]\nfiles = [\"*.plm\"]\n")).collect();
    let maps = Maps::default();
    let mut found = Vec::new();
    for rule in rules(&tables.concat()) {
        let shared = sorted(check_read_together(&rule, &FILES, &[rule.name()], &maps));
        assert_eq!(shared, sorted(check_together(&rule, &FILES, &[rule.name()])), "{}", rule.name());
        found.extend(shared);
    }
    assert_ne!(found, []);
    assert_eq!(maps.count(), 1);
}

#[test]
fn rules_of_different_files_have_their_own_map() {
    let tables = "[rules.redrawn-shape]\nfiles = [\"*.plm\"]\n\
                  [rules.other]\nkind = \"redrawn-shape\"\nfiles = [\"*.plm\"]\nexclude = [\"k.plm\"]\n";
    let maps = Maps::default();
    let mut counts = Vec::new();
    for rule in rules(tables) {
        let files: Vec<Source<'_>> = FILES.iter().copied().filter(|source| rule.reads(source.path)).collect();
        let shared = sorted(check_read_together(&rule, &files, &[rule.name()], &maps));
        assert_eq!(shared, sorted(check_together(&rule, &files, &[rule.name()])), "{}", rule.name());
        counts.push(shared.len());
    }
    assert_eq!(maps.count(), 2);
    counts.sort_unstable();
    assert_eq!(counts, [0, 1]);
}

/// The findings of each of the rules `names` on one file they all share.
fn judged_together(file: &ReadFile<'_>, names: &[&str]) -> Vec<Finding> {
    let tables: Vec<String> = names.iter().map(|name| format!("[rules.{name}]\nfiles = [\"*\"]\n")).collect();
    let context = Context { known_rules: names, references: &[] };
    sorted(check_read_file(file, &rules(&tables.concat()), context))
}

#[test]
fn a_scene_judged_by_several_rules_is_cut_once() {
    let file = ReadFile::new("s.plm", "body {\n    box { show: open; from: 12, 0 }\n}\n");
    for name in ["body-shape-property", "literal-outside-let"] {
        let alone = ReadFile::new("s.plm", file.source().text);
        judged_together(&alone, &[name]);
        assert!(alone.is_read_as_scene() && !alone.is_read_as_script(), "{name} does not use the shared tree");
    }
    let tree = std::ptr::from_ref(file.scene());
    assert_ne!(judged_together(&file, &["body-shape-property", "literal-outside-let"]), []);
    assert!(std::ptr::eq(tree, file.scene()));
}

#[test]
fn a_script_judged_by_several_rules_is_cut_once() {
    let file = ReadFile::new("a.luau", "count = 2\nlocal function run()\nend\n");
    let names = ["function-length", "luau-global", "nesting-depth"];
    for name in names {
        let alone = ReadFile::new("a.luau", file.source().text);
        judged_together(&alone, &[name]);
        assert!(alone.is_read_as_script() && !alone.is_read_as_scene(), "{name} does not use the shared tree");
    }
    let tree = std::ptr::from_ref(file.script());
    assert_ne!(judged_together(&file, &names), []);
    assert!(std::ptr::eq(tree, file.script()));
}

/// A project of several scenes and scripts, with the rules that read them as the run does.
fn project(name: &str) -> Project {
    let configuration = ["body-shape-property", "literal-outside-let"]
        .map(|rule| format!("[rules.{rule}]\nfiles = [\"**/*.plm\"]\n"))
        .into_iter()
        .chain(MAPPING.map(|rule| format!("[rules.{rule}]\nfiles = [\"**/*.plm\"]\n")))
        .chain(["function-length", "luau-global"].map(|rule| format!("[rules.{rule}]\nfiles = [\"**/*.luau\"]\n")))
        .collect::<String>()
        + "[project]\nignore = [\"old\"]\n";
    let project =
        Project::new(name, &[("k.plm", LIBRARY), ("s.plm", SCENE), (".pleamar-lint/config.toml", &configuration)]);
    for number in 0..12 {
        project.write(&format!("more/{number}.luau"), &format!("count{number} = 2\n"));
        project.write(&format!("more/{number}.plm"), SCENE);
    }
    project.write("old/s.plm", SCENE);
    project.commit();
    project
}

/// Exit code and output of the program on `project`, on the first core only when `alone`.
fn run(project: &Project, arguments: &[&str], alone: bool) -> (i32, String) {
    if !alone {
        return project.run_with(&[("LINT_CACHE", Path::new("0"))], arguments);
    }
    let program = env!("CARGO_BIN_EXE_pleamar-lint");
    let mut command = Command::new("taskset");
    command.args(["--cpu-list", "0", program]).args(arguments).arg(&project.0).env("LINT_CACHE", "0");
    let output = command.output().unwrap();
    (output.status.code().unwrap(), common::text(&output.stdout) + &common::text(&output.stderr))
}

#[test]
fn one_core_or_several_give_the_same_result() {
    let project = project("reading-cores");
    for arguments in [&["--all"][..], &["--structure"]] {
        let several = run(&project, arguments, false);
        assert_eq!(several.0, project.run(arguments).0, "with or without kept results");
        assert!(several.1.lines().count() > 1, "{several:?}");
        assert_eq!(run(&project, arguments, true), several, "{arguments:?}");
    }
}

#[test]
fn of_several_unreadable_files_the_first_by_path_is_told() {
    let project = project("reading-refused");
    for path in ["more/7.luau", "more/3.plm"] {
        fs::set_permissions(project.0.join(path), fs::Permissions::from_mode(0o000)).unwrap();
    }
    for arguments in [&["--all"][..], &["--structure"]] {
        let (code, output) = run(&project, arguments, false);
        assert_eq!(code, 2, "{output}");
        assert!(output.contains("more/3.plm") && !output.contains("more/7.luau"), "{output}");
        assert_eq!(run(&project, arguments, true), (code, output));
    }
}
