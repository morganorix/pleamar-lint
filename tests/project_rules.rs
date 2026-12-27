//! Rules of a project (`tests/fixtures/project`): its crate is built when it changes, then its
//! rules run like those of the program; a crate that does not build is one line, exit code 2.

mod common;

use common::text;
use pleamar_lint::service::project_rules::target_folder;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Folder of the crate of rules, relative to the project root.
const CRATE: &str = ".pleamar-lint/rules";

/// Copy of the example project, kept between runs: its git folder holds the build of the crate,
/// which the first run makes whole (a few minutes) and the next ones only when it changed.
fn project() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("project-rules");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project");
    copy(&fixture, &root);
    // The copy is elsewhere: the crate finds the skill by its absolute path.
    let manifest = root.join(CRATE).join("Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap().replace("../../../../..", env!("CARGO_MANIFEST_DIR"));
    fs::write(&manifest, text).unwrap();
    if !root.join(".git").exists() {
        assert!(Command::new("git").arg("-C").arg(&root).args(["init", "-q"]).status().unwrap().success());
    }
    root
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn run(root: &Path) -> Output {
    run_as(root, &["--all"])
}

fn run_as(root: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .args(arguments)
        .arg(root)
        // The dependencies of the crate are those of the skill, already downloaded.
        .env("CARGO_NET_OFFLINE", "true")
        .env("LINT_TRUST", "1")
        .output()
        .unwrap()
}

fn edit(path: &Path, from: &str, to: &str) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from} not in {}", path.display());
    fs::write(path, text.replace(from, to)).unwrap();
}

/// The four steps share one build: in separate tests they would build the crate in parallel.
#[test]
fn project_rule_finds_is_silent_is_rebuilt_and_breaks_in_one_line() {
    let root = project();
    let page = root.join("src/Root.plm");
    let rules = root.join(CRATE).join("main.rs");

    // Correct file: green, one line.
    let output = run(&root);
    assert_eq!(output.status.code(), Some(0), "{}{}", text(&output.stdout), text(&output.stderr));
    assert_eq!(text(&output.stdout).lines().count(), 1, "{}", text(&output.stdout));

    // Faulty file: the rule of the project finds it, in the format of every rule.
    edit(&page, "label: \"Hello\"", "label: \"Hello\" // TODO");
    let output = run(&root);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    assert!(
        text(&output.stdout).starts_with("medium:\nsrc/Root.plm:3: no-todo: `TODO` left in the code\n"),
        "{}",
        text(&output.stdout)
    );

    // The binary of the project prints the form asked for, with the rule of the project in it.
    let output = run_as(&root, &["--all", "--format", "json"]);
    let shown = text(&output.stdout);
    assert_eq!((output.status.code(), shown.lines().count()), (Some(1), 1), "{shown}{}", text(&output.stderr));
    assert!(shown.starts_with("{\"format_version\":1,"), "{shown}");
    assert!(
        shown.contains("\"path\":\"src/Root.plm\",\"line\":3,\"rule\":\"no-todo\",\"level\":\"medium\""),
        "{shown}"
    );
    let output = run_as(&root, &["--all", "--format", "github"]);
    let shown = text(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{shown}{}", text(&output.stderr));
    assert!(shown.starts_with("::error file="), "{shown}");
    assert!(shown.contains("src/Root.plm,line=3,title=no-todo::`TODO` left in the code\n"), "{shown}");

    // Changed crate: built again, its new message is given.
    edit(&rules, "left in the code", "still in the code");
    let output = run(&root);
    assert!(
        text(&output.stdout).starts_with("medium:\nsrc/Root.plm:3: no-todo: `TODO` still in the code\n"),
        "{}",
        text(&output.stdout)
    );

    // Rules built against a linter that does not know `--format`: said in words that help.
    let old = "fn main() -> ExitCode { if true { eprintln!(\"pleamar-lint: error: unknown option `--format`; usage: x\"); \
               return ExitCode::from(2) }";
    edit(&rules, "fn main() -> ExitCode {", old);
    let output = run_as(&root, &["--all", "--format", "json"]);
    let error = text(&output.stderr);
    assert_eq!((output.status.code(), text(&output.stdout).as_str()), (Some(2), ""), "{error}");
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.contains("built against an older pleamar-lint that does not know `--format`"), "{error}");
    edit(&rules, old, "fn main() -> ExitCode {");
    let old = old.replace("--format", "--fix");
    edit(&rules, "fn main() -> ExitCode {", &old);
    let output = run_as(&root, &["--fix", "--all"]);
    let error = text(&output.stderr);
    assert!(error.contains("built against an older pleamar-lint that does not know `--fix`"), "{error}");
    edit(&rules, &old, "fn main() -> ExitCode {");

    // Rules that panic: one line, exit code 2, not the 101 of the panic.
    edit(&rules, "fn main() -> ExitCode {", "fn main() -> ExitCode { if true { panic!(\"boom\") }");
    let output = run(&root);
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{error}");
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.starts_with("pleamar-lint: error: project rules: "), "{error}");
    edit(&rules, "fn main() -> ExitCode { if true { panic!(\"boom\") }", "fn main() -> ExitCode {");

    // Broken crate: one line, exit code 2.
    edit(&rules, "fn main() -> ExitCode {", "fn main() -> ExitCode { broken");
    let output = run(&root);
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{error}");
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.starts_with("pleamar-lint: error: project rules: build failed: error"), "{error}");
}

/// Two copies of a crate in one repository (two worktrees) never share a build folder; one crate
/// keeps its own; without git, the build is outside the project.
#[test]
fn each_crate_has_its_own_build_folder_outside_the_project() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("project-rules-folders");
    let first = root.join("first").join(CRATE);
    let second = root.join("second").join(CRATE);
    fs::create_dir_all(&first).unwrap();
    fs::create_dir_all(&second).unwrap();
    assert!(Command::new("git").arg("-C").arg(&root).args(["init", "-q"]).status().unwrap().success());
    let target = target_folder(&first, &root).unwrap();
    assert!(target.starts_with(root.join(".git")), "{}", target.display());
    assert_eq!(target, target_folder(&first, &root).unwrap());
    assert_ne!(target, target_folder(&second, &root).unwrap());

    // Outside any repository (the temporary folder of the system).
    let alone = std::env::temp_dir().join(format!("pleamar-lint-test-{}", std::process::id()));
    fs::create_dir_all(alone.join(CRATE)).unwrap();
    let target = target_folder(&alone.join(CRATE), &alone).unwrap();
    fs::remove_dir_all(&alone).unwrap();
    assert!(!target.starts_with(&alone), "{}", target.display());
}

/// Without git, a cache folder open to others may hold the binary of someone else: nothing is run.
#[test]
fn cache_folder_open_to_others_is_one_line_with_exit_code_two() {
    let root = std::env::temp_dir().join(format!("pleamar-lint-open-{}", std::process::id()));
    let project = root.join("project");
    fs::create_dir_all(project.join(CRATE)).unwrap();
    fs::write(project.join(".pleamar-lint/config.toml"), "").unwrap();
    fs::write(project.join(CRATE).join("Cargo.toml"), "").unwrap();
    let cache = root.join("cache/pleamar-lint");
    fs::create_dir_all(&cache).unwrap();
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o777)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .arg(&project)
        .env("XDG_CACHE_HOME", root.join("cache"))
        .env("LINT_TRUST", "1")
        .output()
        .unwrap();
    fs::remove_dir_all(&root).unwrap();
    let error = text(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{error}");
    assert_eq!(error.lines().count(), 1, "{error}");
    assert!(error.starts_with("pleamar-lint: error: project rules: cache folder "), "{error}");
}
