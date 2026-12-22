//! The targeted scope, the cache and the retry of failures, on small git repositories built here.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const CONFIGURATION: &str = r#"
[rules.whitespace]
files = ["**/*.plm", "**/*.luau"]

[rules.literal-outside-let]
files = ["src/**/*.plm"]
options = { allowed = ["0"] }

[[scope.links]]
from = "src/Page/*.plm"
also = ["menu.plm"]
"#;

/// A throwaway repository: `main` holds the project, the current branch is `topic`.
struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-scope-{name}-{}", std::process::id()));
        let project = Self(root);
        project.write(".pleamar-lint/config.toml", CONFIGURATION);
        project.write("menu.plm", "include \"src/Page/Home.plm\"\n");
        project.write("src/Page/Home.plm", "box {\n    w: gap\n}\n");
        project.write("src/Tokens.plm", "let gap = 8\n");
        project.write("src/Row.plm", "component Row(a: text) {\n    w: gap\n}\n");
        project.write("src/List.plm", "Row(\"x\")\n");
        project.write("src/Feature.luau", "local Feature = {}\nfunction Feature:openPage()\nend\nreturn Feature\n");
        project.write("src/Caller.luau", "local f = ...\nf:openPage()\n");
        project.write("src/Other.plm", "box { w: 0 }\n");
        project.git(&["init", "--quiet", "--initial-branch=main"]);
        project.commit();
        project.git(&["checkout", "--quiet", "-b", "topic"]);
        project
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn git(&self, arguments: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.invalid"])
            .args(arguments)
            .status()
            .unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    fn commit(&self) {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--message=state"]);
    }

    fn run_binary(&self, binary: &str, arguments: &[&str], variables: &[(&str, &str)]) -> Output {
        let mut command = Command::new(binary);
        for name in ["LINT", "LINT_BASE", "LINT_ADD", "LINT_CACHE", "LINT_FAILURES"] {
            command.env_remove(name);
        }
        command.args(arguments).arg(&self.0).envs(variables.iter().copied()).output().unwrap()
    }

    fn run(&self, variables: &[(&str, &str)]) -> String {
        shown(&self.run_binary(env!("CARGO_BIN_EXE_pleamar-lint"), &[], variables))
    }

    fn scope(&self) -> String {
        shown(&self.run_binary(env!("CARGO_BIN_EXE_pleamar-lint"), &["--scope"], &[]))
    }

    fn cached_results(&self) -> usize {
        fs::read_dir(self.0.join(".git/pleamar-lint/clean")).map_or(0, Iterator::count)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shown(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

#[test]
fn a_changed_page_brings_its_link_only() {
    let project = Project::new("page");
    project.write("src/Page/Home.plm", "box {\n    h: gap\n}\n");
    assert_eq!(project.scope(), "menu.plm\nsrc/Page/Home.plm\n");
    assert_eq!(project.run(&[]), "pleamar-lint: ok (2 files, 2 rules; scope: 2 files (1 changed, 1 dependent))\n");
}

#[test]
fn a_changed_token_brings_the_files_citing_it() {
    let project = Project::new("token");
    project.write("src/Tokens.plm", "let gap = 9\n");
    assert_eq!(project.scope(), "src/Page/Home.plm\nsrc/Row.plm\nsrc/Tokens.plm\n");
}

#[test]
fn a_changed_component_header_brings_its_callers() {
    let project = Project::new("component");
    project.write("src/Row.plm", "component Row(a: text, b: text = \"\") {\n    w: gap\n}\n");
    assert_eq!(project.scope(), "src/List.plm\nsrc/Row.plm\n");
}

#[test]
fn a_removed_function_and_a_deleted_file_bring_their_users() {
    let project = Project::new("function");
    project.write("src/Feature.luau", "local Feature = {}\nreturn Feature\n");
    assert_eq!(project.scope(), "src/Caller.luau\nsrc/Feature.luau\n");
    fs::remove_file(project.0.join("src/Tokens.plm")).unwrap();
    assert!(project.scope().contains("src/Row.plm"), "{}", project.scope());
}

#[test]
fn faults_of_the_scope_are_found_and_others_only_by_a_full_run() {
    let project = Project::new("faults");
    project.git(&["checkout", "--quiet", "main"]);
    project.write("src/Other.plm", "box { w: 7 }\n");
    project.write("src/List.plm", "Row(\"x\") \n");
    project.commit();
    project.git(&["checkout", "--quiet", "-B", "topic"]);
    project.write("src/Row.plm", "component Row(a: text, b: number = 0) {\n    w: 3\n}\n");
    let targeted = project.run(&[]);
    assert!(targeted.contains("src/Row.plm:2: literal-outside-let"), "{targeted}");
    assert!(targeted.contains("src/List.plm:1: whitespace"), "{targeted}");
    assert!(!targeted.contains("Other.plm"), "{targeted}");
    let full = project.run(&[("LINT", "all")]);
    assert!(full.contains("src/Other.plm:1: literal-outside-let"), "{full}");
    assert!(!full.contains("scope:"), "{full}");
}

#[test]
fn added_files_join_the_scope_and_a_wrong_name_is_refused() {
    let project = Project::new("added");
    assert_eq!(project.run(&[]), "pleamar-lint: ok (0 files, 2 rules; scope: 0 files (0 changed, 0 dependents))\n");
    assert_eq!(
        project.run(&[("LINT_ADD", "src/Other.plm")]),
        "pleamar-lint: ok (1 file, 2 rules; scope: 1 file (0 changed, 0 dependents, 1 added))\n"
    );
    assert!(project.run(&[("LINT_ADD", "src/Absent.plm")]).contains("error: `LINT_ADD`"));
}

#[test]
fn everything_is_checked_and_said_when_the_scope_cannot_be_trusted() {
    let project = Project::new("everything");
    let on_base = project.run(&[("LINT_BASE", "topic")]);
    assert!(on_base.contains("scope: all (on the base branch `topic`)"), "{on_base}");
    let unknown = project.run(&[("LINT_BASE", "nowhere")]);
    assert!(unknown.contains("scope: all (git failed: unknown reference `nowhere`)"), "{unknown}");
    let without_git = project.run(&[("PATH", "/nonexistent")]);
    assert!(without_git.contains("scope: all (git failed: "), "{without_git}");
    project.write(".pleamar-lint/note", "x\n");
    let configured = project.run(&[]);
    assert!(configured.contains("scope: all (.pleamar-lint/ changed since main)"), "{configured}");
}

#[test]
fn clean_results_are_cached_until_something_changes() {
    let project = Project::new("cache");
    let all = [("LINT_BASE", "topic")];
    project.run(&[("LINT_BASE", "topic"), ("LINT_CACHE", "0")]);
    assert_eq!(project.cached_results(), 0);
    let first = project.run(&all);
    let cached = project.cached_results();
    assert!(cached > 0);
    assert_eq!(project.run(&all), first);
    assert_eq!(project.cached_results(), cached);
    project.write("src/Other.plm", "box { w: 7 }\n");
    assert!(project.run(&all).contains("src/Other.plm:1: literal-outside-let"));
}

#[test]
fn another_binary_or_configuration_ignores_the_cache_and_says_so() {
    let project = Project::new("binary");
    project.write("src/Other.plm", "box { w: 0 }\n\n");
    project.run(&[]);
    let copy = project.0.join(".git/other-binary");
    fs::copy(env!("CARGO_BIN_EXE_pleamar-lint"), &copy).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&copy)
        .and_then(|mut file| std::io::Write::write_all(&mut file, b"x"))
        .unwrap();
    let other = shown(&project.run_binary(&copy.display().to_string(), &[], &[]));
    assert!(other.contains("scope: all (binary changed since the last run, cache ignored)"), "{other}");
    let external = project.0.join(".git/external.toml");
    fs::write(&external, CONFIGURATION).unwrap();
    let location = external.display().to_string();
    let arguments = ["--config", &location];
    fs::write(&external, format!("{CONFIGURATION}\n")).unwrap();
    let changed = shown(&project.run_binary(&copy.display().to_string(), &arguments, &[]));
    assert!(changed.contains("configuration changed since the last run, cache ignored"), "{changed}");
}

#[test]
fn only_the_failed_rules_run_again_on_the_failed_files() {
    let project = Project::new("failures");
    project.write("src/Other.plm", "box { w: 7 }\n");
    project.run(&[("LINT", "all")]);
    let again = project.run(&[("LINT_FAILURES", "1")]);
    assert!(again.contains("src/Other.plm:1: literal-outside-let"), "{again}");
    assert!(again.contains("pleamar-lint: 1 finding (1 medium; 1 rule)"), "{again}");
    project.write("src/Other.plm", "box { w: 0 }\n");
    let fixed = project.run(&[("LINT_FAILURES", "1")]);
    assert!(fixed.starts_with("pleamar-lint: ok (1 file, 1 rule"), "{fixed}");
}

#[test]
fn a_file_clean_for_some_rules_is_still_judged_by_the_others() {
    let project = Project::new("partial");
    project.git(&["checkout", "--quiet", "main"]);
    project.write(
        ".pleamar-lint/config.toml",
        &CONFIGURATION.replacen("[rules.whitespace]\n", "[rules.whitespace]\nreferences = [\"src/Tokens.plm\"]\n", 1),
    );
    project.write("src/Other.plm", "box { w: 7 }\n");
    project.commit();
    project.git(&["checkout", "--quiet", "-B", "topic"]);
    project.write("src/Tokens.plm", "let gap = 9\n");
    let targeted = project.run(&[]);
    assert!(!targeted.contains("Other.plm"), "{targeted}");
    let full = project.run(&[("LINT", "all")]);
    assert!(full.contains("src/Other.plm:1: literal-outside-let"), "{full}");
}

#[test]
fn retry_after_a_green_run_runs_every_rule() {
    let project = Project::new("green");
    project.run(&[]);
    project.write("src/Other.plm", "box { w: 7 }\n");
    let again = project.run(&[("LINT_FAILURES", "1")]);
    assert!(again.contains("src/Other.plm:1: literal-outside-let"), "{again}");
}

#[test]
fn a_wrong_added_name_is_refused_in_a_full_run_too() {
    let project = Project::new("added-all");
    let refused = project.run(&[("LINT", "all"), ("LINT_ADD", "src/Absent.plm")]);
    assert!(refused.contains("error: `LINT_ADD`"), "{refused}");
}
