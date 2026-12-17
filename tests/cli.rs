//! The binary: one line when green, one line per finding, one line and exit code 2 on error.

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

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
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
        "a/z.sh:2: whitespace: tab character\na/z.sh:3: whitespace: trailing space\n\
         b.sh:1: whitespace: trailing space\npleamar-lint: 3 findings (1 rule)\n"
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
    assert_eq!(text(&output.stdout).lines().count(), 2);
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
