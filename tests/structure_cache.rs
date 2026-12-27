//! `--structure` keeps what it answered, and never gives it back for another project: each element
//! of the key is changed in turn.

mod common;
#[path = "common/program_copy.rs"]
mod program_copy;
#[path = "common/repository.rs"]
mod repository;

use common::text;
use pleamar_lint::core::fingerprint::fingerprint;
use program_copy::copy_program;
use repository::Project;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// Written over every kept answer: a run that prints it gave back what was kept.
const PLANTED: &str = "planted\n";

const SCENE: &str = "scene App {\n  include \"part/a.plm\"\n  A { }\n}\n";
const PART: &str = "part A {\n  box { color: #ff0000 }\n  box { color: #ff0000 }\n  box { color: #ff0000 }\n}\n";
const CONFIGURATION: &str = "[project]\nignore = [\"old\"]\n";

fn project(name: &str) -> Project {
    let files = [
        ("app.plm", SCENE),
        ("part/a.plm", PART),
        ("old/s.plm", "scene Old {\n  box { }\n}\n"),
        (".pleamar-lint/config.toml", CONFIGURATION),
    ];
    Project::new(&format!("structure-cache-{name}"), &files)
}

/// The standard output of a `--structure` that must succeed.
fn answer(project: &Project, arguments: &[&str], kept: bool) -> String {
    answer_of(Path::new(env!("CARGO_BIN_EXE_pleamar-lint")), project, arguments, kept)
}

fn answer_of(program: &Path, project: &Project, arguments: &[&str], kept: bool) -> String {
    let mut command = Command::new(program);
    command.arg("--structure").args(arguments).arg(&project.0).env_remove("LINT_CACHE");
    if !kept {
        command.env("LINT_CACHE", "0");
    }
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    text(&output.stdout)
}

fn folder(project: &Project) -> PathBuf {
    project.0.join(".git/pleamar-lint/structure")
}

fn entries(project: &Project) -> usize {
    fs::read_dir(folder(project)).map_or(0, Iterator::count)
}

/// Replaces every kept answer with [`PLANTED`], whole and well checked.
fn plant(project: &Project) {
    assert!(entries(project) > 0, "nothing was kept");
    for entry in fs::read_dir(folder(project)).unwrap() {
        fs::write(entry.unwrap().path(), format!("{}\n{PLANTED}", fingerprint(PLANTED.as_bytes()))).unwrap();
    }
}

/// Keeps an answer, makes the `change`, and requires a new and exact answer.
fn changes(project: &Project, change: impl FnOnce()) {
    let before = answer(project, &[], true);
    plant(project);
    assert_eq!(answer(project, &[], true), PLANTED, "the answer was not kept");
    change();
    let after = answer(project, &[], true);
    assert_ne!(after, PLANTED);
    assert_ne!(after, before);
    assert_eq!(after, answer(project, &[], false));
}

#[test]
fn an_unchanged_project_gets_the_kept_answer_in_each_form() {
    let project = project("forms");
    let told = answer(&project, &[], true);
    let json = answer(&project, &["--format", "json"], true);
    assert!(json.starts_with('{') && !told.starts_with('{'), "{json}\n{told}");
    assert_eq!(answer(&project, &[], true), told);
    assert_eq!(answer(&project, &["--format", "json"], true), json);
    assert_eq!(entries(&project), 2);
    plant(&project);
    assert_eq!(answer(&project, &[], true), PLANTED);
    assert_eq!(answer(&project, &["--format", "json"], true), PLANTED);
    project.git(&["diff", "--exit-code"]);
    assert_eq!(
        text(&Command::new("git").arg("-C").arg(&project.0).args(["status", "--porcelain"]).output().unwrap().stdout),
        ""
    );
}

#[test]
fn a_date_alone_keeps_the_answer() {
    let project = project("date");
    answer(&project, &[], true);
    plant(&project);
    let file = fs::File::options().write(true).open(project.0.join("app.plm")).unwrap();
    file.set_modified(SystemTime::now() - Duration::new(3600, 0)).unwrap();
    assert_eq!(answer(&project, &[], true), PLANTED);
}

#[test]
fn a_changed_program_answers_again() {
    let project = project("program");
    let copies = std::env::temp_dir().join(format!("pleamar-lint-structure-copies-{}", std::process::id()));
    fs::create_dir_all(&copies).unwrap();
    let (first, second) = (copies.join("first"), copies.join("second"));
    copy_program(&first, "1");
    copy_program(&second, "2");
    answer_of(&first, &project, &[], true);
    plant(&project);
    assert_eq!(answer_of(&first, &project, &[], true), PLANTED);
    let other = answer_of(&second, &project, &[], true);
    fs::remove_dir_all(&copies).unwrap();
    assert_eq!(other, answer(&project, &[], false));
}

#[test]
fn a_changed_scene_answers_again() {
    let project = project("content");
    changes(&project, || project.write("part/a.plm", &PART.replace("part A", "part Renamed")));
}

#[test]
fn a_changed_ignored_scene_answers_again() {
    let project = project("ignored-content");
    project.write("app.plm", &SCENE.replace("part/a.plm", "old/b.plm"));
    project.write("old/b.plm", PART);
    changes(&project, || project.write("old/b.plm", &format!("include \"s.plm\"\n{PART}")));
}

#[test]
fn an_added_file_answers_again() {
    let project = project("added");
    changes(&project, || project.write("part/b.plm", &PART.replace("part A", "part B")));
}

#[test]
fn a_removed_file_answers_again() {
    let project = project("removed");
    project.write("part/b.plm", &PART.replace("part A", "part B"));
    changes(&project, || fs::remove_file(project.0.join("part/b.plm")).unwrap());
}

#[test]
fn a_renamed_file_answers_again() {
    let project = project("renamed");
    changes(&project, || fs::rename(project.0.join("part/a.plm"), project.0.join("part/c.plm")).unwrap());
}

#[test]
fn a_file_that_git_now_ignores_answers_again() {
    let project = project("git-ignored");
    project.write("part/b.plm", &PART.replace("part A", "part B"));
    changes(&project, || project.write(".gitignore", "part/b.plm\n"));
}

#[test]
fn a_new_manifest_of_a_library_answers_again() {
    let project = project("library");
    project.write("app.plm", "scene App {\n  include \"part/card.plm\"\n}\n");
    project.write("part/card.plm", "component Card() {\n  box { }\n}\n");
    changes(&project, || project.write("part/pleamar-lib", ""));
}

#[test]
fn a_changed_configuration_answers_again() {
    let project = project("configuration");
    changes(&project, || project.write(".pleamar-lint/config.toml", "[project]\nignore = [\"part\"]\n"));
    changes(&project, || fs::remove_file(project.0.join(".pleamar-lint/config.toml")).unwrap());
}

#[test]
fn a_changed_option_of_a_rule_answers_again() {
    let project = project("option");
    let rule = "[rules.function-length]\nfiles = [\"**/*.luau\"]\n[rules.function-length.options]\nmax_lines = ";
    project.write(".pleamar-lint/config.toml", &format!("{CONFIGURATION}{rule}40\n"));
    changes(&project, || project.write(".pleamar-lint/config.toml", &format!("{CONFIGURATION}{rule}40000\n")));
}

#[test]
fn an_added_ignored_file_that_is_not_a_scene_answers_again() {
    let project = project("ignored-file");
    changes(&project, || project.write("old/x.txt", ""));
}

#[test]
fn another_path_of_the_same_configuration_answers_again() {
    let project = project("path");
    project.write("other.toml", CONFIGURATION);
    let other = project.0.join("other.toml").display().to_string();
    let first = answer(&project, &[], true);
    plant(&project);
    let second = answer(&project, &["--config", &other], true);
    assert!(second.contains("other.toml") && second != first, "{second}");
    assert_eq!(second, answer(&project, &["--config", &other], false));
}

#[test]
fn a_file_that_can_no_longer_be_read_answers_again() {
    let project = project("unread");
    let shut = project.0.join("old/s.plm");
    changes(&project, || fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap());
}

#[test]
fn an_empty_folder_that_can_no_longer_be_read_answers_again() {
    let project = project("shut");
    let shut = project.0.join("old/empty");
    fs::create_dir(&shut).unwrap();
    changes(&project, || fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap());
    // The project is deleted at the end: its folders must open again.
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_changed_baseline_answers_again() {
    let project = project("baseline");
    // Present from the start: only its text changes, not the list of files.
    project.write(".pleamar-lint/baseline.toml", "");
    changes(&project, || project.write(".pleamar-lint/baseline.toml", "not a baseline ["));
}

#[test]
fn without_the_cache_nothing_is_read_nor_written() {
    let project = project("off");
    let told = answer(&project, &[], false);
    assert!(!project.0.join(".git/pleamar-lint").exists());
    answer(&project, &[], true);
    plant(&project);
    assert_eq!(answer(&project, &[], false), told);
    let kept = fs::read_dir(folder(&project)).unwrap().next().unwrap().unwrap().path();
    assert!(fs::read_to_string(kept).unwrap().ends_with(PLANTED));
}

#[test]
fn without_git_nothing_is_kept() {
    let project = project("no-git");
    fs::remove_dir_all(project.0.join(".git")).unwrap();
    assert_eq!(answer(&project, &[], true), answer(&project, &[], false));
    assert!(!project.0.join(".git").exists());
}

#[test]
fn a_broken_kept_answer_is_as_absent() {
    let project = project("broken");
    let told = answer(&project, &[], true);
    for entry in fs::read_dir(folder(&project)).unwrap() {
        fs::write(entry.unwrap().path(), "0\nplanted\n").unwrap();
    }
    assert_eq!(answer(&project, &[], true), told);
}

#[test]
fn a_run_in_error_is_not_kept() {
    let project = project("error");
    project.write(".pleamar-lint/config.toml", "[project\n");
    assert_eq!(project.run(&["--structure"]).0, 2);
    project.write(".pleamar-lint/config.toml", CONFIGURATION);
    fs::set_permissions(project.0.join("app.plm"), fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(project.run(&["--structure"]).0, 2);
    assert_eq!(entries(&project), 0);
}

#[test]
fn kept_answers_do_not_pile_up() {
    let project = project("limit");
    fs::create_dir_all(folder(&project)).unwrap();
    for number in 0..=50 {
        fs::write(folder(&project).join(number.to_string()), "").unwrap();
    }
    answer(&project, &[], true);
    // Four fifths of the limit are left, and the new answer.
    assert_eq!(entries(&project), 41);
}
