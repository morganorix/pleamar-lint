//! The binary: one line when green, one line per finding, one line and exit code 2 on error.

mod common;

use common::text;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, configuration: &str) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-cli-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join(".pleamar-lint")).unwrap();
        fs::write(root.join(".pleamar-lint/config.toml"), configuration).unwrap();
        Self(root)
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).args(arguments).arg(self.path()).output().unwrap()
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const WHITESPACE: &str = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n";

#[test]
fn green_run_prints_exactly_one_line() {
    let project = Project::new("green", WHITESPACE);
    project.write("bin/a.sh", "echo a\n");
    project.write("notes.txt", "\tignored\n");
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), "pleamar-lint: ok (1 file, 1 rule)\n");
    assert_eq!(text(&output.stderr), "");
}

#[test]
fn findings_are_sorted_one_per_line_with_exit_code_one() {
    let project = Project::new("findings", WHITESPACE);
    project.write("b.sh", "x \n");
    project.write("a/z.sh", "ok\n\tx\ny \n");
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stdout),
        "low:\na/z.sh:2: whitespace: tab character: write spaces instead\na/z.sh:3: whitespace: trailing space: remove it\n\
         b.sh:1: whitespace: trailing space: remove it\npleamar-lint: 3 findings (3 low; 1 rule)\n"
    );
}

#[test]
fn unknown_key_is_one_line_with_exit_code_two() {
    let project = Project::new("unknown", "[rules.whitespace]\nfiles = [\"**/*.sh\"]\nfile = [\"x\"]\n");
    let output = project.run(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(text(&output.stdout), "");
    let error = text(&output.stderr);
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.contains("config.toml:3: unknown field `file`"), "{error}");
}

#[test]
fn missing_configuration_and_bad_usage_exit_with_two() {
    let project = Project::new("missing", WHITESPACE);
    let missing = project.run(&["--config", "/nonexistent/config.toml"]);
    assert_eq!(missing.status.code(), Some(2));
    assert_eq!(text(&missing.stderr).lines().count(), 1);
    let usage = project.run(&["--fast"]);
    assert_eq!(usage.status.code(), Some(2));
    assert_eq!(text(&usage.stderr).lines().count(), 1);
}

#[test]
fn argument_that_is_not_utf8_is_one_line_with_exit_code_two() {
    let output =
        Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).arg(OsString::from_vec(b"a\xff".to_vec())).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let error = text(&output.stderr);
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.contains("argument is not valid UTF-8"), "{error}");
}

#[test]
fn utf8_argument_that_is_not_ascii_is_read() {
    let project = Project::new("accent-é", WHITESPACE);
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn starting_writes_a_configuration_once_and_the_project_is_green() {
    let project = Project::new("starting", "");
    let configuration = project.path().join(".pleamar-lint/config.toml");
    fs::remove_dir_all(project.path().join(".pleamar-lint")).unwrap();
    project.write(
        "menu.luau",
        "--!strict\n-- Says hello.\nlocal function hello(): string\n    return \"hello\"\nend\nprint(hello())\n",
    );
    let started = project.run(&["--init"]);
    assert_eq!(started.status.code(), Some(0), "{}", text(&started.stderr));
    let checked = project.run(&["--all"]);
    assert_eq!(checked.status.code(), Some(0), "{}{}", text(&checked.stdout), text(&checked.stderr));
    fs::write(&configuration, WHITESPACE).unwrap();
    let again = project.run(&["--init"]);
    assert_eq!(again.status.code(), Some(2));
    assert!(text(&again.stderr).contains("already there, nothing written"), "{}", text(&again.stderr));
    assert_eq!(fs::read_to_string(&configuration).unwrap(), WHITESPACE);
}

#[test]
fn starting_in_a_folder_that_does_not_exist_makes_nothing() {
    let project = Project::new("starting-nowhere", WHITESPACE);
    let missing = project.path().join("typo");
    let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).arg("--init").arg(&missing).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!missing.exists());
}

/// Runs the binary with an output nobody reads any more.
fn run_with_closed_output(project: &Project) -> Output {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .arg(project.path())
        .stdout(writer)
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

#[test]
fn closed_output_does_not_panic() {
    let project = Project::new("closed", WHITESPACE);
    project.write("a.sh", "x \n");
    let output = run_with_closed_output(&project);
    assert_eq!(text(&output.stderr), "");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn open_output_receives_the_findings() {
    let project = Project::new("open", WHITESPACE);
    project.write("a.sh", "x \n");
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(text(&output.stdout).lines().count(), 3);
}

#[test]
fn reference_pattern_without_file_is_one_line_with_exit_code_two() {
    let configuration = "[rules.springs]\nkind = \"declared-names\"\nfiles = [\"*.plm\"]\nreferences = [\"Motion.plm\"]\n\
                         options = { uses = '~(\\w+)', declarations = 'spring (\\w+)', message = \"unknown spring\" }\n";
    let project = Project::new("reference", configuration);
    project.write("a.plm", "prop a = 0 ~calm\n");
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(2));
    let error = text(&output.stderr);
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.contains("rule `springs`: reference pattern `Motion.plm` matches no file"), "{error}");
}

const NAMES: &str = "[rules.naming]\nkind = \"name-style\"\nreport = true\nfiles = [\"**/*.plm\"]\n\
    options = { declaration = '^\\s*fact\\s+([A-Za-z_]\\w*)', style = \"camelCase\", message = \"fact: camelCase\" }\n\
    [rules.abbreviation]\nreport = true\nfiles = [\"**/*.plm\"]\n\
    options = { declaration = '^\\s*fact\\s+([A-Za-z_]\\w*)', message = \"abbreviation\" }\n";

#[test]
fn rules_in_report_mode_give_one_line_and_exit_code_zero() {
    let project = Project::new("report", &format!("{WHITESPACE}{NAMES}"));
    project.write("a.plm", "fact page_height = 1\nfact btn_row = 2\nfact fine = 3\n");
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "pleamar-lint: ok (1 file, 3 rules)\npleamar-lint: 3 in report (naming 2, abbreviation 1): --plan\n"
    );
}

#[test]
fn same_rule_without_report_shows_its_faults_and_exits_with_one() {
    let blocking = NAMES.replace("report = true\n", "");
    let project = Project::new("blocking", &blocking);
    project.write("a.plm", "fact page_height = 1\n");
    let output = project.run(&["--all"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stdout),
        "low:\na.plm:1: naming: fact: camelCase: `page_height` (proposed `pageHeight`)\npleamar-lint: 1 finding (1 low; 2 rules)\n"
    );
}

#[test]
fn rules_in_report_mode_stay_out_of_the_baseline_and_a_clean_run_says_nothing() {
    let project = Project::new("report-baseline", NAMES);
    project.write("a.plm", "fact page_height = 1\n");
    let written = project.run(&["--write-baseline"]);
    assert_eq!(written.status.code(), Some(0), "{}", text(&written.stderr));
    let baseline = fs::read_to_string(project.path().join(".pleamar-lint/baseline.toml")).unwrap();
    assert!(!baseline.contains("naming"), "{baseline}");
    project.write("a.plm", "fact pageHeight = 1\n");
    assert_eq!(text(&project.run(&["--all"]).stdout), "pleamar-lint: ok (1 file, 2 rules)\n");
}

#[test]
fn plan_writes_markdown_changes_nothing_and_exits_with_zero() {
    let project = Project::new("plan", &format!("{WHITESPACE}{NAMES}"));
    project.write("b.plm", "fact page_height = 1\n");
    project.write("a.plm", "fact page_height = 1\nfact btn = 2\nx: page_height\n");
    project.write("c.sh", "echo a \n");
    let output = project.run(&["--plan"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let plan = text(&output.stdout);
    assert!(plan.contains("| abbreviation | 1 | 1 |\n| naming | 2 | 2 |"), "{plan}");
    assert!(plan.contains("## a.plm\n"), "{plan}");
    assert!(plan.contains("| 1 | naming | `page_height` | `pageHeight` | 2 |"), "{plan}");
    assert!(plan.contains("| 2 | abbreviation | `btn` | `button` | 1 |"), "{plan}");
    assert!(!plan.contains("c.sh"), "{plan}");
    assert_eq!(fs::read_to_string(project.path().join("a.plm")).unwrap().lines().count(), 3);
    assert!(!project.path().join(".pleamar-lint/baseline.toml").exists());
}

#[test]
fn plan_is_refused_with_scope_and_with_write_baseline() {
    let project = Project::new("plan-refused", NAMES);
    for other in ["--scope", "--write-baseline"] {
        let output = project.run(&["--plan", other]);
        assert_eq!(output.status.code(), Some(2), "{other}");
        assert_eq!(text(&output.stdout), "");
    }
}
