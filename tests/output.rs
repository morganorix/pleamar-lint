//! `--help`, `--version` and `--format text|json|github` (`docs/output.md`).

mod common;
#[path = "common/repository.rs"]
mod repository;

use common::text;
use repository::Project;
use std::path::Path;
use std::process::{Command, Output};

/// Runs the program from `folder`.
fn run_in(folder: &Path, arguments: &[&str]) -> (i32, String, String) {
    shown(&Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).current_dir(folder).args(arguments).output().unwrap())
}

fn shown(output: &Output) -> (i32, String, String) {
    (output.status.code().unwrap(), text(&output.stdout), text(&output.stderr))
}

const ONE_LOW: &str = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n";

/// A medium rule whose message holds every character the two machine formats must escape.
const AWKWARD: &str = "[rules.awkward]\nkind = \"forbidden-pattern\"\nfiles = [\"**/*.sh\"]\n\
    options = { pattern = 'TODO', message = \"\\\"é\\\" 100% a\\\\b:c,d\\te\\r\\nf\\u0001\" }\n";

/// One faulty file, one doubt, one rule in report mode.
fn mixed(name: &str) -> Project {
    let configuration = format!(
        "{ONE_LOW}[rules.undeclared-write]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n\
         [rules.later]\nkind = \"forbidden-pattern\"\nreport = true\nfiles = [\"**/*.sh\"]\n\
         options = {{ pattern = 'echo', message = \"later\" }}\n"
    );
    Project::new(
        name,
        &[
            (".pleamar-lint/config.toml", configuration.as_str()),
            ("a.plm", "fact b = 1\n"),
            ("a.luau", "fact[\"w\" .. n] = 1\n"),
            ("a.sh", "echo \n"),
        ],
    )
}

#[test]
fn help_needs_no_project_and_never_touches_the_project_rules() {
    let project = Project::new(
        "help-alone",
        &[(".pleamar-lint/config.toml", "not toml ["), (".pleamar-lint/rules/Cargo.toml", "broken [")],
    );
    for arguments in [["--help"], ["-h"]] {
        let (code, output, errors) = run_in(&project.0, &arguments);
        assert_eq!((code, errors.as_str()), (0, ""), "{output}");
        assert!(output.starts_with("usage: pleamar-lint "), "{output}");
    }
    let (code, _, errors) = run_in(&project.0, &["--help", "/no/such/folder"]);
    assert_eq!((code, errors.as_str()), (0, ""));
}

#[test]
fn version_is_that_of_cargo() {
    let expected = format!("pleamar-lint {}\n", env!("CARGO_PKG_VERSION"));
    for argument in ["--version", "-V"] {
        let (code, output, errors) = run_in(Path::new("/"), &[argument]);
        assert_eq!((code, output.as_str(), errors.as_str()), (0, expected.as_str(), ""));
    }
}

#[test]
fn help_and_version_win_over_the_other_options() {
    for arguments in [
        &["--unknown", "--help"][..],
        &["--format", "xml", "-h"],
        &["--scope", "--write-baseline", "--help", "a", "b"],
        &["--config", "--help"],
        &["--version", "--help"],
    ] {
        let (code, output, errors) = run_in(Path::new("/"), arguments);
        assert_eq!((code, errors.as_str()), (0, ""), "{arguments:?} {output}");
        assert!(output.starts_with("usage: "), "{arguments:?} {output}");
    }
    let (code, output, _) = run_in(Path::new("/"), &["--init", "--format", "-V"]);
    assert_eq!(code, 0);
    assert!(output.starts_with("pleamar-lint "), "{output}");
}

/// The lines of the help that describe `name`: those whose first column holds it.
fn described<'a>(help: &'a str, name: &str) -> Vec<&'a str> {
    help.lines()
        .filter(|line| {
            let first = line.trim_start().split("  ").next().unwrap_or_default();
            first.split([' ', ',', '=']).any(|word| word == name)
        })
        .collect()
}

/// Every literal that `parse` and `information` accept, read from their source: a new option
/// without its line in the help fails here.
#[test]
fn the_help_has_one_line_per_option_and_per_variable() {
    let source = include_str!("../src/controller/arguments.rs");
    let body = source.split("#[cfg(test)]").next().unwrap();
    let mut names: Vec<&str> = body
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .filter(|literal| {
            (literal.starts_with('-') || literal.starts_with("LINT")) && !literal.contains(' ') && literal.len() > 1
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    for expected in ["--format", "--same-code", "-V", "-h", "LINT", "LINT_ADD"] {
        assert!(names.contains(&expected), "{expected} not read from the source: {names:?}");
    }
    let (_, help, _) = run_in(Path::new("/"), &["--help"]);
    for name in names {
        assert_eq!(described(&help, name).len(), 1, "{name}:\n{help}");
    }
    for code in ["0", "1", "2"] {
        assert!(!described(&help, code).is_empty(), "exit code {code}:\n{help}");
    }
}

#[test]
fn unknown_or_missing_format_is_a_usage_error_citing_the_three() {
    for arguments in [&["--format", "xml"][..], &["--format"]] {
        let (code, output, errors) = run_in(Path::new("/"), arguments);
        assert_eq!((code, output.as_str()), (2, ""), "{errors}");
        assert_eq!(errors.lines().count(), 1, "{errors}");
        assert!(errors.starts_with("pleamar-lint: error: `--format` takes text, json or github"), "{errors}");
    }
}

#[test]
fn json_and_github_only_go_with_a_check() {
    let others: [&[&str]; 8] = [
        &["--init"],
        &["--rename", "map"],
        &["--same-names", "main"],
        &["--same-logic", "main"],
        &["--same-code", "main"],
        &["--scope"],
        &["--plan"],
        &["--write-baseline"],
    ];
    for format in ["json", "github"] {
        for other in others {
            let arguments = [other, &["--format", format]].concat();
            let (code, output, errors) = run_in(Path::new("/"), &arguments);
            assert_eq!((code, output.as_str()), (2, ""), "{arguments:?} {errors}");
            assert!(errors.contains("`--format json` and `--format github`"), "{arguments:?} {errors}");
        }
    }
}

#[test]
fn text_format_is_the_default_to_the_character() {
    let project = mixed("format-text");
    let root = &project.0.display().to_string();
    for arguments in [&["--all"][..], &["--scope"], &["--plan"], &["--bad"]] {
        let plain = run_in(&project.0, &[arguments, &[root]].concat());
        let chosen = run_in(&project.0, &[arguments, &["--format", "text", root]].concat());
        assert_eq!(plain, chosen, "{arguments:?}");
    }
}

#[test]
fn json_of_a_green_run_is_one_object_and_a_line_end() {
    let project = Project::new("json-green", &[(".pleamar-lint/config.toml", ONE_LOW), ("a.sh", "echo a\n")]);
    let (code, output, errors) = run_in(&project.0, &["--all", "--format", "json"]);
    let expected = format!(
        "{{\"format_version\":1,\"version\":\"{}\",\"complete\":true,\"errors\":[],\"findings\":[],\
         \"doubts\":[],\"reported\":[],\"summary\":{{\"files\":1,\"rules\":1,\"baselined\":0}}}}\n",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!((code, output, errors.as_str()), (0, expected, ""));
}

#[test]
fn json_holds_findings_doubts_and_reported_and_escapes_everything() {
    let configuration = format!("{AWKWARD}{ONE_LOW}");
    let project =
        Project::new("json-escape", &[(".pleamar-lint/config.toml", configuration.as_str()), ("é \"q\".sh", "TODO\n")]);
    let (code, output, errors) = run_in(&project.0, &["--all", "--format", "json"]);
    assert_eq!((code, errors.as_str()), (1, ""), "{output}");
    let finding = r#""findings":[{"path":"é \"q\".sh","line":1,"rule":"awkward","level":"medium","message":"\"é\" 100% a\\b:c,d\te\r\nf\u0001: `TODO`"}]"#;
    assert!(output.contains(finding), "{output}");
    assert_eq!(output.lines().count(), 1, "{output}");

    let project = mixed("json-mixed");
    let (code, output, _) = run_in(&project.0, &["--all", "--format", "json"]);
    assert_eq!(code, 1, "{output}");
    for part in [
        r#""findings":[{"path":"a.sh","line":1,"rule":"whitespace","level":"low","message":"trailing space: remove it"}]"#,
        r#""doubts":[{"path":"a.luau","line":1,"rule":"undeclared-write","level":"critical","message":""#,
        r#""reported":[{"path":"a.sh","line":1,"rule":"later","level":"medium","message":"later: `echo`"}]"#,
    ] {
        assert!(output.contains(part), "{part}\n{output}");
    }
}

#[test]
fn json_summary_gives_the_baseline_and_the_scope_of_a_partial_run() {
    let project =
        Project::new("json-scope", &[(".pleamar-lint/config.toml", ONE_LOW), ("a.sh", "x \n"), ("b.sh", "y\n")]);
    assert_eq!(project.run(&["--write-baseline"]).0, 0);
    project.commit();
    // On `main` itself everything is checked: a partial run needs another branch.
    project.git(&["switch", "--quiet", "-c", "topic"]);
    let (code, output, _) = run_in(&project.0, &["--all", "--format", "json"]);
    assert_eq!(code, 0, "{output}");
    assert!(output.ends_with("\"summary\":{\"files\":2,\"rules\":1,\"baselined\":1}}\n"), "{output}");
    project.write("b.sh", "z\n");
    let (code, output, _) = run_in(&project.0, &["--format", "json"]);
    assert_eq!(code, 0, "{output}");
    assert!(output.contains("\"scope\":{\"changed\":1,\"dependents\":0,\"added\":0}"), "{output}");
}

/// A project where one rule finds a fault and another cannot run.
fn broken_tool(name: &str, format: &str, shell: &str) -> (i32, String, String) {
    let configuration = format!("{ONE_LOW}[rules.shell-check]\nfiles = [\"*.sh\"]\n");
    let project = Project::new(name, &[(".pleamar-lint/config.toml", configuration.as_str()), ("a.sh", shell)]);
    let nowhere = project.0.join("no-tools");
    shown(
        &Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
            .args(["--all", "--format", format])
            .current_dir(&project.0)
            .env("PLEAMAR_LINT_VENDOR", &nowhere)
            .env("PATH", &nowhere)
            .output()
            .unwrap(),
    )
}

#[test]
fn a_rule_that_cannot_run_makes_the_output_incomplete_with_exit_code_two() {
    let (code, output, _) = broken_tool("json-tool", "json", "x \n");
    assert_eq!(code, 2, "{output}");
    assert!(output.contains("\"complete\":false,\"errors\":[\"rule `shell-check`: "), "{output}");
    assert!(output.contains("\"rule\":\"whitespace\""), "{output}");

    let (code, output, _) = broken_tool("github-tool", "github", "x \n");
    assert_eq!(code, 2, "{output}");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 3, "{output}");
    assert!(lines[0].starts_with("::error file=a.sh,line=1,title=whitespace::"), "{output}");
    assert!(lines[1].starts_with("::warning::rule `shell-check`: "), "{output}");
    assert!(lines[2].starts_with("pleamar-lint: 1 finding ("), "{output}");

    // Never a green line when a rule did not run.
    let (code, output, _) = broken_tool("github-tool-clean", "github", "x\n");
    assert_eq!(code, 2, "{output}");
    assert!(!output.contains("pleamar-lint: ok"), "{output}");
}

#[test]
fn configuration_and_usage_errors_stay_on_the_error_output() {
    let project = Project::new("json-config", &[(".pleamar-lint/config.toml", "nope = 1\n")]);
    for format in ["json", "github"] {
        let (code, output, errors) = run_in(&project.0, &["--format", format]);
        assert_eq!((code, output.as_str()), (2, ""), "{errors}");
        assert!(errors.starts_with("pleamar-lint: error: "), "{errors}");
    }
}

#[test]
fn github_annotates_faults_and_doubts_then_gives_the_summary_of_text() {
    let project = mixed("github-mixed");
    let (code, output, errors) = run_in(&project.0, &["--all", "--format", "github"]);
    assert_eq!((code, errors.as_str()), (1, ""), "{output}");
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 4, "{output}");
    assert_eq!(lines[0], "::error file=a.sh,line=1,title=whitespace::trailing space: remove it");
    assert!(lines[1].starts_with("::warning file=a.luau,line=1,title=undeclared-write::"), "{output}");
    let (_, plain, _) = run_in(&project.0, &["--all"]);
    assert!(lines[2].starts_with("pleamar-lint: 1 finding"), "{output}");
    assert_eq!(lines[3], "pleamar-lint: 1 in report (later 1): --plan");
    assert!(plain.ends_with(&format!("{}\n{}\n", lines[2], lines[3])), "{plain}");
}

#[test]
fn github_escapes_messages_and_properties() {
    let project = Project::new("github-escape", &[(".pleamar-lint/config.toml", AWKWARD), ("a,b:c%.sh", "TODO\n")]);
    let (code, output, _) = run_in(&project.0, &["--all", "--format", "github"]);
    assert_eq!(code, 1, "{output}");
    assert_eq!(
        output.lines().next().unwrap(),
        "::error file=a%2Cb%3Ac%25.sh,line=1,title=awkward::\"é\" 100%25 a\\b:c,d\te%0D%0Af\u{fffd}: `TODO`"
    );
}

#[test]
fn github_paths_start_from_the_current_folder() {
    let project = Project::new("github-sub", &[("app/.pleamar-lint/config.toml", ONE_LOW), ("app/bin/a.sh", "x \n")]);
    let absolute = project.0.join("app");
    for root in ["app", "./app/", &absolute.display().to_string()] {
        let (_, output, errors) = run_in(&project.0, &["--all", "--format", "github", root]);
        assert!(output.starts_with("::error file=app/bin/a.sh,line=1,"), "{root}: {output}{errors}");
    }
    let (_, output, _) = run_in(&absolute, &["--all", "--format", "github"]);
    assert!(output.starts_with("::error file=bin/a.sh,"), "{output}");
}
