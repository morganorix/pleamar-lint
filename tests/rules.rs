//! Each rule through the whole file check (rules, then exceptions): a faulty case found at its
//! exact line, a correct case silent, and an exception with its reason silent.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{ActiveRule, active_rules, check_file};

const CONFIGURATION: &str = r#"
[rules.whitespace]
files = ["**/*.plm", "**/*.luau", "**/*.sh"]

[rules.literal-outside-let]
files = ["src/**/*.plm"]
options = { allowed = ["0", "1", "2", "0.5"] }

[rules.luau-global]
files = ["src/**/*.luau", "menu.luau"]
"#;

fn rules() -> Vec<ActiveRule> {
    active_rules(&Configuration::parse(CONFIGURATION).unwrap())
}

/// `(line, rule)` of every finding of `text` read as the file `path`.
fn found(path: &str, text: &str) -> Vec<(usize, &'static str)> {
    let mut findings: Vec<Finding> = check_file(path, text, &rules());
    findings.sort();
    findings.into_iter().map(|finding| (finding.line, finding.rule)).collect()
}

#[test]
fn whitespace_faulty_is_found() {
    assert_eq!(found("bin/run.sh", "echo a\n\techo b\necho c \n"), [(2, "whitespace"), (3, "whitespace")]);
}

#[test]
fn whitespace_correct_is_silent() {
    assert_eq!(found("bin/run.sh", "echo a\n    echo b\n"), []);
}

#[test]
fn whitespace_exception_is_silent() {
    let text = "# pleamar-lint: allow whitespace -- heredoc needs a tab\n\techo b\n";
    assert_eq!(found("bin/run.sh", text), []);
}

#[test]
fn literal_outside_let_faulty_is_found() {
    let text = "let gap = 8\nbox {\n    width: 12\n    height: 50%\n}\n";
    assert_eq!(found("src/View/a.plm", text), [(3, "literal-outside-let"), (4, "literal-outside-let")]);
}

#[test]
fn literal_outside_let_correct_is_silent() {
    let text = "let gap = 8\nspring soft = 300, 20\nbox {\n    width: gap * 2\n    duration: 250ms\n    text: \"42\" // 42\n}\n";
    assert_eq!(found("src/View/a.plm", text), []);
}

#[test]
fn literal_outside_let_exception_is_silent() {
    let text =
        "grid {\n    columns: 8  // pleamar-lint: allow literal-outside-let -- the language wants a literal\n}\n";
    assert_eq!(found("src/View/a.plm", text), []);
}

#[test]
fn luau_global_faulty_is_found() {
    let text = "local a = 1\ncount = 2\nfunction run()\nend\n_G.x = 1\n";
    assert_eq!(found("src/Core/a.luau", text), [(2, "luau-global"), (3, "luau-global"), (5, "luau-global")]);
}

#[test]
fn luau_global_correct_is_silent() {
    let text = "local count = 2\nlocal function run()\n    inner = 1\nend\n-- total = 3\n";
    assert_eq!(found("menu.luau", text), []);
}

#[test]
fn luau_global_exception_is_silent() {
    let text = "-- pleamar-lint: allow luau-global -- engine entry point\nfunction on_start()\nend\n";
    assert_eq!(found("menu.luau", text), []);
}

#[test]
fn exception_without_reason_or_with_unknown_rule_is_a_finding() {
    let text = "-- pleamar-lint: allow luau-global\nfunction on_start()\nend\nlocal a = 1 -- pleamar-lint: allow tabs -- why\n";
    assert_eq!(found("menu.luau", text), [(1, "exception"), (2, "luau-global"), (4, "exception")]);
}

#[test]
fn rule_reads_only_its_files() {
    assert_eq!(found("tests/a.plm", "box { width: 12 }\n"), []);
    assert_eq!(found("README.md", "\tx\n"), []);
}

/// `(line, rule)` of the findings of an extension-less script read by `whitespace`.
fn found_in_script(text: &str) -> Vec<(usize, &'static str)> {
    let configuration = Configuration::parse("[rules.whitespace]\nfiles = [\"bin/*\"]\n").unwrap();
    check_file("bin/run", text, &active_rules(&configuration))
        .into_iter()
        .map(|finding| (finding.line, finding.rule))
        .collect()
}

#[test]
fn shebang_script_exception_is_silent() {
    let text = "#!/bin/sh\n# pleamar-lint: allow whitespace -- alignment\n\techo a\n";
    assert_eq!(found_in_script(text), []);
}

#[test]
fn script_without_shebang_has_no_exception() {
    let text = "true\n# pleamar-lint: allow whitespace -- alignment\n\techo a\n";
    assert_eq!(found_in_script(text), [(3, "whitespace")]);
}
