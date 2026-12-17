//! Rules of a project (`tests/fixtures/project`): its crate is built when it changes, then its
//! rules run like those of the program; a crate that does not build is one line, exit code 2.

use pleamar_lint::service::project_rules::target_folder;
use std::fs;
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
    Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .args(["--all"])
        .arg(root)
        // The dependencies of the crate are those of the skill, already downloaded.
        .env("CARGO_NET_OFFLINE", "true")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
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
        text(&output.stdout).starts_with("src/Root.plm:3: no-todo: `TODO` left in the code\n"),
        "{}",
        text(&output.stdout)
    );

    // Changed crate: built again, its new message is given.
    edit(&rules, "left in the code", "still in the code");
    let output = run(&root);
    assert!(
        text(&output.stdout).starts_with("src/Root.plm:3: no-todo: `TODO` still in the code\n"),
        "{}",
        text(&output.stdout)
    );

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
    let target = target_folder(&first, &root);
    assert!(target.starts_with(root.join(".git")), "{}", target.display());
    assert_eq!(target, target_folder(&first, &root));
    assert_ne!(target, target_folder(&second, &root));

    // Outside any repository (the temporary folder of the system).
    let alone = std::env::temp_dir().join(format!("pleamar-lint-test-{}", std::process::id()));
    fs::create_dir_all(alone.join(CRATE)).unwrap();
    let target = target_folder(&alone.join(CRATE), &alone);
    fs::remove_dir_all(&alone).unwrap();
    assert!(!target.starts_with(&alone), "{}", target.display());
}
