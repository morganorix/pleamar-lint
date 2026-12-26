//! `--format github` and `--format json` receive the groups of the arrangement (`docs/output.md`).

mod common;
#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::arrangement::Detail;
use pleamar_lint::model::finding::{Finding, Report};
use pleamar_lint::model::format::Format;
use pleamar_lint::model::level::Levels;
use pleamar_lint::model::scope::Summary;
use pleamar_lint::view::choice::output_of;
use pleamar_lint::view::output::Check;
use repository::Project;
use std::path::Path;
use std::process::Command;

const CONFIGURATION: &str = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\nlevel = \"low\"\n\
    [rules.urgent]\nkind = \"forbidden-pattern\"\nlevel = \"critical\"\nfiles = [\"**/*.sh\"]\n\
    options = { pattern = 'BOOM', message = \"boom\" }\n";

/// A project holding the configuration then `files`, all of them under `folder` (`""`: the root).
fn prepared(name: &str, folder: &str, files: &[(&str, &str)]) -> Project {
    let all: Vec<(String, &str)> = std::iter::once((".pleamar-lint/config.toml", CONFIGURATION))
        .chain(files.iter().copied())
        .map(|(path, content)| (Path::new(folder).join(path).display().to_string(), content))
        .collect();
    let borrowed: Vec<(&str, &str)> = all.iter().map(|(path, content)| (path.as_str(), *content)).collect();
    Project::new(name, &borrowed)
}

fn run(name: &str, format: &str, files: &[(&str, &str)]) -> String {
    let project = prepared(name, "", files);
    let (code, shown) = project.run(&["--all", "--format", format]);
    assert_eq!(code, 1, "{shown}");
    // The project is given as an argument: its folder is before each path of `github`.
    shown.replace(&format!("{}/", project.0.display()), "")
}

#[test]
fn alike_findings_make_one_annotation_with_their_places() {
    let shown = run("formats-group", "github", &[("a.sh", "x \ny \nz \n"), ("b.sh", "z \n")]);
    assert_eq!(
        shown.lines().next().unwrap(),
        "::error file=a.sh,line=1,title=whitespace::trailing space: remove it (4 findings, 2 files)%0A  a.sh: 1-3%0A  b.sh: 1",
        "{shown}"
    );
    assert_eq!(shown.lines().filter(|line| line.starts_with("::error")).count(), 1, "{shown}");
}

#[test]
fn a_critical_fault_comes_before_twenty_light_ones() {
    // Twenty files: one annotation each, too few in a file to be grouped.
    let names: Vec<String> = (10..30).map(|number| format!("a{number}.sh")).collect();
    let mut files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x \n")).collect();
    files.push(("z.sh", "BOOM\n"));
    let shown = run("formats-level", "github", &files);
    assert!(shown.starts_with("::error file=z.sh,line=1,title=urgent::"), "{shown}");
}

#[test]
fn a_message_too_long_says_how_many_places_it_leaves_out() {
    // Every other line, so that no range shortens the list.
    let content = "x \ny\n".repeat(2000);
    let shown = run("formats-cut", "github", &[("a.sh", &content)]);
    let annotation = shown.lines().next().unwrap();
    let message = annotation.split_once("title=whitespace::").unwrap().1.replace("%0A", "\n");
    assert!(message.len() <= 4096 && message.len() > 4000, "{}", message.len());
    let (listed, note) = message.rsplit_once('\n').unwrap();
    let written = listed.split_once("a.sh: ").unwrap().1.split(", ").count();
    assert_eq!(note, format!("{} places not shown", 2000 - written));
}

#[test]
fn json_numbers_the_findings_of_a_group_and_changes_nothing_else() {
    let shown = run("formats-json", "json", &[("a.sh", "x \ny \nz \nBOOM\n")]);
    let object = |line: usize, rule: &str, level: &str, message: &str| {
        format!(
            "{{\"path\":\"a.sh\",\"line\":{line},\"rule\":\"{rule}\",\"level\":\"{level}\",\"message\":\"{message}\"}}"
        )
    };
    let grouped = |line| object(line, "whitespace", "low", "trailing space: remove it").replace('}', ",\"group\":1}");
    let findings = [grouped(1), grouped(2), grouped(3), object(4, "urgent", "critical", "boom: `BOOM`")];
    assert!(shown.contains(&format!("\"findings\":[{}],", findings.join(","))), "{shown}");
    let before = [1, 2, 3].map(|line| object(line, "whitespace", "low", "trailing space: remove it"));
    assert!(
        shown.replace(",\"group\":1", "").contains(&format!("\"findings\":[{},{}],", before.join(","), findings[3])),
        "{shown}"
    );
}

/// `--format github` on the project of `files`, all of them under `folder`, run from the folder above.
fn run_below(name: &str, folder: &str, files: &[(&str, &str)]) -> String {
    let project = prepared(name, folder, files);
    let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .args(["--all", "--format", "github", folder])
        .current_dir(&project.0)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn the_folder_of_the_root_is_before_each_path_of_a_group() {
    let shown = run_below("formats-folder", "sub", &[("a.sh", "x \ny \nz \n"), ("b.sh", "z \n")]);
    assert_eq!(
        shown.lines().next().unwrap(),
        "::error file=sub/a.sh,line=1,title=whitespace::trailing space: remove it (4 findings, 2 files)\
         %0A  sub/a.sh: 1-3%0A  sub/b.sh: 1",
        "{shown}"
    );
}

#[test]
fn the_folder_counts_in_the_longest_message() {
    let folder = "a-subfolder-with-a-rather-long-name";
    // Many files: the folder is before each, far more than the room a cut leaves.
    let names: Vec<String> = (100..300).map(|number| format!("a{number}.sh")).collect();
    let content = "x \ny\n".repeat(10);
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), content.as_str())).collect();
    let shown = run_below("formats-folder-cut", folder, &files);
    let annotation = shown.lines().next().unwrap();
    let message = annotation.split_once("title=whitespace::").unwrap().1.replace("%0A", "\n");
    assert!(message.len() <= 4096 && message.len() > 3900, "{}", message.len());
    let (listed, note) = message.rsplit_once('\n').unwrap();
    let mut written = 0;
    for line in listed.lines().skip(1) {
        let places = line.strip_prefix(&format!("  {folder}/a")).unwrap();
        written += places.split_once(": ").unwrap().1.split(", ").count();
    }
    assert_eq!(note, format!("{} places not shown", 2000 - written));
}

/// The lines of `report` in `format`.
fn printed(format: Format, report: &Report) -> Vec<String> {
    let check = Check {
        report,
        summary: &Summary::Asked,
        levels: &Levels::default(),
        detail: Detail::Grouped,
        fixed: None,
        errors: &[],
    };
    output_of(format, String::new()).printed(&check).output
}

/// A light finding of `whitespace` at `line` of `path`.
fn found(path: &str, line: usize) -> Finding {
    let message = "trailing space: remove it".to_owned();
    Finding {
        path: path.to_owned(),
        line,
        rule: "whitespace",
        message,
        source: String::new(),
        doubt: false,
        options: Vec::new(),
    }
}

#[test]
fn github_writes_a_repeated_finding_once_and_says_how_many_were() {
    let report = Report { findings: vec![found("a.sh", 1); 3], file_count: 1, rule_count: 1, ..Report::default() };
    let shown = printed(Format::Github, &report);
    assert_eq!(
        shown,
        [
            "::error file=a.sh,line=1,title=whitespace::trailing space: remove it",
            "pleamar-lint: 3 findings (3 medium; 1 rule, 2 repeated written once)",
        ]
    );
}

#[test]
fn json_group_numbers_go_on_over_the_three_arrays() {
    let three = |path| vec![found(path, 1), found(path, 2), found(path, 3)];
    let report =
        Report { findings: three("a.sh"), doubts: three("b.sh"), reported: three("c.sh"), ..Report::default() };
    let shown = printed(Format::Json, &report).concat();
    let numbers: Vec<&str> = shown.split("\"group\":").skip(1).map(|rest| rest.split('}').next().unwrap()).collect();
    assert_eq!(numbers, ["1", "1", "1", "2", "2", "2", "3", "3", "3"], "{shown}");
}
