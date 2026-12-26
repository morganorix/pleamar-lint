//! What is kept between runs gives the same output as a new run, and is dropped as soon as an answer it
//! rests on changes, on the disk included.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::core::fingerprint::fingerprint;
use repository::Project;
use std::fs;
use std::path::{Path, PathBuf};

/// A module that git ignores: no rule reads it, but `file-dependency` asks whether it is there.
const IGNORED: [(&str, &str); 4] = [
    (".pleamar-lint/config.toml", "[rules.file-dependency]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n"),
    (".gitignore", "made.luau\n"),
    ("app/s.plm", "scene S {\n}\n"),
    ("app/s.luau", "local made = require(\"made\")\nprint(made)\n"),
];

/// A logic that git ignores: no rule reads it, but `unused-permission` asks whether it is there.
const IGNORED_LOGIC: [(&str, &str); 3] = [
    (".pleamar-lint/config.toml", "[rules.unused-permission]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n"),
    (".gitignore", "s.luau\n"),
    ("app/s.plm", "permissions { run: \"grim\" }\nscene S {\n}\n"),
];

/// The kept results whose text holds `word`.
fn kept_with(project: &Project, word: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(project.0.join(".git/pleamar-lint/clean")).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    paths.filter(|path| fs::read_to_string(path).unwrap().contains(word)).collect()
}

/// Writes `old` as `new` in the kept result `path`, under a right checksum: shown, it proves that no rule ran.
fn rewrite(path: &Path, old: &str, new: &str) {
    let text = fs::read_to_string(path).unwrap();
    let body = text.split_once('\n').unwrap().1.replace(old, new);
    fs::write(path, format!("{}\n{body}", fingerprint(body.as_bytes()))).unwrap();
}

/// The output of a run that uses the cache, the same as without it.
fn run(project: &Project, arguments: &[&str]) -> (i32, String) {
    let found = project.run(arguments);
    assert_eq!(found, project.run_with(&[("LINT_CACHE", Path::new("0"))], arguments), "the cache changes nothing");
    found
}

#[test]
fn a_file_that_no_rule_reads_changes_the_result_when_it_comes_and_goes() {
    let project = Project::new("cache-asked", &IGNORED);
    let absent = run(&project, &["--all"]);
    assert!(absent.0 == 1 && absent.1.contains("file-dependency"), "{absent:?}");
    assert_eq!(run(&project, &["--all"]), absent);

    project.write("app/made.luau", "return 1\n");
    let present = run(&project, &["--all"]);
    assert_eq!(present.0, 0, "{present:?}");
    assert_eq!(run(&project, &["--all"]), present);

    fs::remove_file(project.0.join("app/made.luau")).unwrap();
    assert_eq!(run(&project, &["--all"]), absent);
}

#[test]
fn a_logic_that_no_rule_reads_changes_the_question_when_it_comes_and_goes() {
    let project = Project::new("cache-permission", &IGNORED_LOGIC);
    let absent = run(&project, &["--all"]);
    assert!(absent.1.contains("unused-permission"), "{absent:?}");

    project.write("app/s.luau", "run(\"grim\")\n");
    let present = run(&project, &["--all"]);
    assert_ne!(present, absent);
    assert_eq!(run(&project, &["--all"]), present);

    fs::remove_file(project.0.join("app/s.luau")).unwrap();
    assert_eq!(run(&project, &["--all"]), absent);
}

#[test]
fn a_rule_that_asked_about_other_files_does_not_run_again_while_the_answers_hold() {
    let project = Project::new("cache-reused", &IGNORED);
    let (_, shown) = project.run(&["--all"]);
    let kept = kept_with(&project, "s.luau");
    let [path] = kept.as_slice() else { panic!("one kept result: {kept:?}") };
    rewrite(path, "made", "kept");
    let (code, again) = project.run(&["--all"]);
    assert_eq!((code, shown.contains("kept"), again.contains("kept")), (1, false, true), "{again}");
}

#[test]
fn an_entry_of_another_form_is_not_believed() {
    let project = Project::new("cache-form", &IGNORED);
    let shown = project.run(&["--all"]);
    let forms = [("doubt = ", "was = "), ("[asked]", "[before]"), ("file-dependency", "unknown-rule")];
    for (old, new) in forms {
        let kept = kept_with(&project, "s.luau");
        let [path] = kept.as_slice() else { panic!("one kept result: {kept:?}") };
        rewrite(path, old, new);
        assert!(fs::read_to_string(path).unwrap().contains(new), "{old} is written");
        assert_eq!(project.run(&["--all"]), shown, "{old}");
        assert!(!fs::read_to_string(path).unwrap().contains(new), "{old} is written again");
    }
}

#[test]
fn kept_faults_reach_the_baseline_and_the_failures_as_new_ones_do() {
    let settings = "[rules.whitespace]\nfiles = [\"*.sh\"]\n";
    let files = [(".pleamar-lint/config.toml", settings), ("a.sh", "true \n"), ("b.sh", "true\n")];
    let project = Project::new("cache-baseline", &files);
    let failures = [("LINT_FAILURES", Path::new("1"))];
    let found = run(&project, &["--all"]);
    assert_eq!(found.0, 1, "{found:?}");
    let again = project.run_with(&failures, &["--all"]);
    assert!(again.0 == 1 && again.1.contains("a.sh:1: whitespace"), "{again:?}");

    // What was kept is what is shown, and what the failures are read from.
    let kept = kept_with(&project, "whitespace");
    let [path] = kept.as_slice() else { panic!("one kept result: {kept:?}") };
    let whole = fs::read_to_string(path).unwrap();
    rewrite(path, "trailing", "kept");
    for shown in [project.run(&["--all"]), project.run_with(&failures, &["--all"])] {
        assert!(shown.0 == 1 && shown.1.contains("kept"), "{shown:?}");
    }
    fs::write(path, whole).unwrap();

    // Once noted, the faults are silent; settled, their entry is stale.
    assert_eq!(project.run(&["--write-baseline"]).0, 0);
    assert_eq!(run(&project, &["--all"]).0, 0);
    assert_eq!(run(&project, &["--all"]).0, 0);
    project.write("a.sh", "true\n");
    let stale = run(&project, &["--all"]);
    assert_eq!(stale.0, 1, "{stale:?}");
    assert_eq!(run(&project, &["--all"]), stale);
}
