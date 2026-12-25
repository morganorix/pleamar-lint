//! Default output: findings are sorted, repeated ones written once, and alike ones grouped;
//! `--each` writes one line per finding (`model::arrangement`).

mod common;
#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::finding::{Finding, Report};
use pleamar_lint::model::level::Levels;
use pleamar_lint::view::report::levelled_lines;
use repository::Project;

fn finding(path: &str, line: usize, rule: &'static str, message: &str) -> Finding {
    Finding { path: path.to_owned(), line, rule, message: message.to_owned(), source: String::new(), doubt: false }
}

fn doubt(path: &str, line: usize, rule: &'static str, message: &str) -> Finding {
    Finding { doubt: true, ..finding(path, line, rule, message) }
}

fn lines(findings: Vec<Finding>, doubts: Vec<Finding>) -> Vec<String> {
    let report = Report { findings, doubts, file_count: 2, rule_count: 1, ..Report::default() };
    levelled_lines(&report, &Levels::default())
}

#[test]
fn alike_findings_of_two_files_make_one_group_with_intervals() {
    let found = vec![
        finding("b.sh", 9, "whitespace", "tab character"),
        finding("a.sh", 3, "whitespace", "tab character"),
        finding("a.sh", 1, "whitespace", "tab character"),
        finding("a.sh", 2, "whitespace", "tab character"),
        finding("a.sh", 7, "whitespace", "tab character"),
    ];
    assert_eq!(
        lines(found, Vec::new()),
        [
            "medium:",
            "a.sh:1: whitespace: tab character (5 places, 2 files)",
            "  a.sh: 1-3, 7",
            "  b.sh: 9",
            "pleamar-lint: 5 findings (5 medium; 1 rule)",
        ]
    );
}

#[test]
fn messages_differing_by_a_name_group_and_show_it() {
    let found = vec![
        finding("a.sh", 1, "naming", "name `x_y`"),
        finding("a.sh", 4, "naming", "name `z_w`"),
        finding("a.sh", 5, "naming", "name `z_w`"),
    ];
    assert_eq!(
        lines(found, Vec::new())[1..3],
        ["a.sh:1: naming: name … (3 places, 1 file)", "  a.sh: 1 `x_y`, 4-5 `z_w`"]
    );
}

#[test]
fn several_findings_of_one_line_give_its_number_once() {
    let found =
        ["a_b", "c_d", "e_f", "g_h"].map(|name| finding("a.sh", 6, "naming", &format!("name `{name}`"))).to_vec();
    assert_eq!(
        lines(found, Vec::new())[1..3],
        ["a.sh:6: naming: name … (4 places, 1 file)", "  a.sh: 6 `a_b` `c_d` `e_f` `g_h`"]
    );
}

#[test]
fn a_code_alone_makes_the_group() {
    let found = vec![
        finding("a.sh", 1, "shell-check", "SC2154 foo is referenced but not assigned."),
        finding("a.sh", 2, "shell-check", "SC2154 bar is referenced but not assigned."),
        finding("a.sh", 3, "shell-check", "SC2154 baz is referenced but not assigned."),
        finding("a.sh", 4, "shell-check", "SC2086 Double quote."),
    ];
    assert_eq!(
        lines(found, Vec::new())[1..4],
        [
            "a.sh:1: shell-check: SC2154 … is referenced but not assigned. (3 places, 1 file)",
            "  a.sh: 1 foo, 2 bar, 3 baz",
            "a.sh:4: shell-check: SC2086 Double quote.",
        ]
    );
}

#[test]
fn further_varying_parts_are_announced() {
    let found = vec![
        finding("a.sh", 1, "size", "12 lines in `a`"),
        finding("a.sh", 2, "size", "13 lines in `b`"),
        finding("a.sh", 3, "size", "14 lines in `c`"),
    ];
    assert_eq!(
        lines(found, Vec::new()),
        [
            "medium:",
            "a.sh:1: size: … lines in … (3 places, 1 file)",
            "  a.sh: 1 12, 2 13, 3 14",
            "pleamar-lint: 3 findings (3 medium; 1 rule)",
            "pleamar-lint: other varying parts not shown: --each",
        ]
    );
}

#[test]
fn an_exact_repeat_is_written_once_and_still_counted() {
    let found = vec![finding("a.sh", 1, "whitespace", "tab character"); 3];
    assert_eq!(
        lines(found, Vec::new()),
        [
            "medium:",
            "a.sh:1: whitespace: tab character",
            "pleamar-lint: 3 findings (3 medium; 1 rule, 2 repeated written once)",
        ]
    );
}

#[test]
fn two_findings_are_not_grouped() {
    let found = vec![finding("a.sh", 1, "whitespace", "tab"), finding("a.sh", 2, "whitespace", "tab")];
    assert_eq!(lines(found, Vec::new())[1..3], ["a.sh:1: whitespace: tab", "a.sh:2: whitespace: tab"]);
}

#[test]
fn a_group_that_is_not_shorter_is_not_made() {
    let found = vec![
        finding("a.sh", 1, "whitespace", "tab"),
        finding("b.sh", 1, "whitespace", "tab"),
        finding("c.sh", 1, "whitespace", "tab"),
    ];
    assert_eq!(
        lines(found, Vec::new())[1..4],
        ["a.sh:1: whitespace: tab", "b.sh:1: whitespace: tab", "c.sh:1: whitespace: tab"]
    );
}

#[test]
fn faults_and_doubts_of_one_message_never_mix() {
    let found = vec![finding("a.sh", 1, "naming", "name `a`"), finding("a.sh", 2, "naming", "name `b`")];
    let asked = (3..=5).map(|line| doubt("a.sh", line, "naming", "name `c`")).collect();
    assert_eq!(
        lines(found, asked),
        [
            "medium:",
            "a.sh:1: naming: name `a`",
            "a.sh:2: naming: name `b`",
            "to verify (medium): a.sh:3: naming: name `c` (3 places, 1 file)",
            "  a.sh: 3-5",
            "pleamar-lint: 2 findings (2 medium; 1 rule, 3 to verify)",
        ]
    );
}

#[test]
fn a_group_takes_the_place_of_its_first_finding_inside_its_level() {
    let configured = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n[rules.later]\nkind = \"forbidden-pattern\"\n\
                      level = \"critical\"\nfiles = [\"**/*.sh\"]\noptions = { pattern = 'BAD', message = \"bad\" }\n";
    let project = Project::new(
        "grouping-levels",
        &[(".pleamar-lint/config.toml", configured), ("a.sh", "a \nBAD\nb \nc \nd \n")],
    );
    let (code, output) = project.run(&["--all"]);
    assert_eq!(code, 1);
    assert_eq!(
        output,
        "critical:\na.sh:2: later: bad: `BAD`\nlow:\na.sh:1: whitespace: trailing space (4 places, 1 file)\n  a.sh: 1, 3-5\n\
         pleamar-lint: 5 findings (1 critical, 4 low; 2 rules)\n"
    );
}

#[test]
fn every_finding_is_found_in_the_grouped_output() {
    let mut found = Vec::new();
    for index in 0..120 {
        let path = ["a.sh", "b.sh", "c.sh"][index % 3];
        let message = match index % 4 {
            0 => "tab character".to_owned(),
            1 => format!("name `n{index}`"),
            2 => format!("SC2154 v{} is not assigned.", index % 7),
            _ => format!("{index} lines"),
        };
        let rule = if index % 4 == 1 { "naming" } else { "whitespace" };
        found.push(finding(path, index / 2 + 1, rule, &message));
    }
    let output = lines(found.clone(), Vec::new());
    assert_eq!(output, lines(found.clone(), Vec::new()));
    let mut written = std::collections::BTreeSet::new();
    for line in &output {
        if let Some(places) = line.strip_prefix("  ") {
            let (path, places) = places.split_once(": ").unwrap();
            for entry in places.split(", ") {
                let numbers = entry.split(' ').next().unwrap();
                let (first, last) = numbers.split_once('-').unwrap_or((numbers, numbers));
                for number in first.parse::<usize>().unwrap()..=last.parse().unwrap() {
                    written.insert((path.to_owned(), number));
                }
            }
        } else if !line.contains(" places, ")
            && let Some((path, rest)) = line.split_once(':')
            && let Some((number, _)) = rest.split_once(':')
            && let Ok(number) = number.parse::<usize>()
        {
            written.insert((path.to_owned(), number));
        }
    }
    for one in found {
        assert!(written.contains(&(one.path.clone(), one.line)), "{}:{} is missing in {output:#?}", one.path, one.line);
    }
}

#[test]
fn thirteen_thousand_findings_are_arranged_quickly() {
    let found = (0..13_000)
        .map(|index| finding(&format!("f{}.sh", index % 50), index + 1, "naming", &format!("name `n{index}`")))
        .collect();
    let start = std::time::Instant::now();
    let output = lines(found, Vec::new());
    let taken = start.elapsed();
    println!("13000 findings: {taken:?}, {} lines", output.len());
    assert!(taken.as_millis() < 2000, "{taken:?}");
}

#[test]
fn each_writes_one_line_per_finding_as_before() {
    let project = Project::new(
        "grouping-each",
        &[(".pleamar-lint/config.toml", "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n"), ("a.sh", "a \nb \nc \nd \n")],
    );
    assert_eq!(
        project.run(&["--all", "--each"]),
        (
            1,
            "low:\na.sh:1: whitespace: trailing space\na.sh:2: whitespace: trailing space\n\
             a.sh:3: whitespace: trailing space\na.sh:4: whitespace: trailing space\n\
             pleamar-lint: 4 findings (4 low; 1 rule)\n"
                .to_owned()
        )
    );
}

#[test]
fn each_is_refused_where_the_format_is() {
    let project = Project::new("grouping-refused", &[("a.sh", "\n")]);
    for arguments in [
        &["--each", "--scope"][..],
        &["--each", "--write-baseline"],
        &["--each", "--plan"],
        &["--each", "--init"],
        &["--each", "--rename", "map"],
        &["--each", "--same-names", "main"],
        &["--each", "--fix", "--dry-run"],
        &["--each", "--format", "json"],
        &["--each", "--format", "github"],
        &["--each", "--structure"],
    ] {
        let (code, output) = project.run(arguments);
        assert_eq!(code, 2, "{arguments:?} {output}");
        assert!(output.contains("--each"), "{arguments:?} {output}");
    }
}
