//! `--format github` and `--format json` receive the groups of the arrangement (`docs/output.md`).

mod common;
#[path = "common/repository.rs"]
mod repository;

use repository::Project;

const CONFIGURATION: &str = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\nlevel = \"low\"\n\
    [rules.urgent]\nkind = \"forbidden-pattern\"\nlevel = \"critical\"\nfiles = [\"**/*.sh\"]\n\
    options = { pattern = 'BOOM', message = \"boom\" }\n";

fn run(name: &str, format: &str, files: &[(&str, &str)]) -> String {
    let mut all = vec![(".pleamar-lint/config.toml", CONFIGURATION)];
    all.extend_from_slice(files);
    let project = Project::new(name, &all);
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
        "::error file=a.sh,line=1,title=whitespace::trailing space (4 findings, 2 files)%0A  a.sh: 1-3%0A  b.sh: 1",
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
    let grouped = |line| object(line, "whitespace", "low", "trailing space").replace('}', ",\"group\":1}");
    let findings = [grouped(1), grouped(2), grouped(3), object(4, "urgent", "critical", "boom: `BOOM`")];
    assert!(shown.contains(&format!("\"findings\":[{}],", findings.join(","))), "{shown}");
    let before = [1, 2, 3].map(|line| object(line, "whitespace", "low", "trailing space"));
    assert!(
        shown.replace(",\"group\":1", "").contains(&format!("\"findings\":[{},{}],", before.join(","), findings[3])),
        "{shown}"
    );
}
