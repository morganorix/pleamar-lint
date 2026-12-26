//! `unused-name` through the program: baseline, report mode, `--plan` and a partial check.

mod common;

#[path = "common/repository.rs"]
mod repository;

use repository::Project;

const RULE: &str = "[rules.unused-name]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n";

fn project(name: &str, rule: &str) -> Project {
    let files = [
        (".pleamar-lint/config.toml", rule),
        ("a.plm", "let gap = 8\nlet used = 2\nbox { w: used }\n"),
        ("b.plm", "box { w: 1 }\n"),
    ];
    Project::new(&format!("unused-{name}"), &files)
}

const FAULT: &str = "a.plm:1: unused-name: `let gap` is declared and nothing cites it: remove it, or use it";

#[test]
fn unused_name_is_noted_in_the_baseline() {
    let project = project("baseline", RULE);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains(FAULT), "{shown}");
    assert_eq!(project.run(&["--write-baseline"]).0, 0);
    assert_eq!(project.run(&["--all"]).0, 0);
}

#[test]
fn unused_name_in_report_mode_is_listed_by_the_plan_only() {
    let project = project("report", &format!("{RULE}report = true\n"));
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("1 in report (unused-name 1)"), "{shown}");
    let (code, plan) = project.run(&["--plan"]);
    assert_eq!(code, 0, "{plan}");
    assert!(plan.contains("unused-name"), "{plan}");
}

#[test]
fn unused_name_partial_check_reads_all_the_files() {
    let project = project("partial", RULE);
    // The only citation of `gap` is on `main`, in a file that the branch does not change.
    project.write("b.plm", "box { w: gap }\n");
    project.commit();
    project.git(&["checkout", "--quiet", "-b", "topic"]);
    project.write("a.plm", "let gap = 8\nlet used = 2\nlet dead = 1\nbox { w: used }\n");
    let (code, shown) = project.run(&["--scope"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("a.plm") && !shown.contains("b.plm"), "{shown}");
    let (code, shown) = project.run(&[]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("a.plm:3: unused-name"), "{shown}");
    assert!(!shown.contains("`let gap`"), "{shown}");
}
