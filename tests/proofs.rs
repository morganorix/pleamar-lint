//! `--same-names`, `--same-logic`, `--same-code`: what is proven, what deviates, what is an error.
//! `--same-logic` runs the real `luau-compile` (`vendor/install.sh`, or one in `PATH`).

mod common;
#[path = "common/repository.rs"]
mod repository;

use repository::Project;
use std::fs;

const LOGIC: &str = "local one = 1\nlocal two = 2\nprint(one + two)\n";

#[test]
fn same_names_proves_a_renaming_and_shows_what_is_more() {
    let project = Project::new("names", &[("a.luau", LOGIC), ("b.plm", "let w: 1 // w\n")]);
    project.write("a.luau", &LOGIC.replace("one", "first"));
    project.write("b.plm", "let width: 1 // the width\n");
    let (code, shown) = project.run(&["--same-names", "main"]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown, "pleamar-lint: same-names proven (2 files, 0 deviations, 0 only shown)\n");
    project.write("a.luau", &LOGIC.replace("two", "one"));
    project.write("b.plm", "let w: 2\n");
    project.write("new.luau", "print(1)\n");
    let (code, shown) = project.run(&["--same-names", "main"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("a.luau:1: merged: one <- one (lines 1,3), two (lines 2,3)"), "{shown}");
    assert!(shown.contains("b.plm:1: different: lines 1->1"), "{shown}");
    assert!(shown.contains("new.luau: different: file added"), "{shown}");
    project.write(".pleamar-lint/admitted-names.txt", "a.luau one # the same value\nb.plm * # a new width\n");
    let (code, shown) = project.run(&["--same-names", "main"]);
    assert_eq!((code, shown.lines().count()), (1, 2), "{shown}");
}

#[test]
fn same_logic_compares_the_instructions_of_two_references() {
    let project = Project::new("logic", &[("a.luau", LOGIC)]);
    project.write("a.luau", &LOGIC.replace("one", "first"));
    project.commit();
    let (code, shown) = project.run(&["--same-logic", "main~1..main"]);
    assert_eq!((code, shown.lines().count()), (0, 1), "{shown}");
    project.write("a.luau", &LOGIC.replace("one + two", "one - two"));
    let (code, shown) = project.run(&["--same-logic", "main~1"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.starts_with("a.luau: different: "), "{shown}");
    fs::remove_file(project.0.join("a.luau")).unwrap();
    let (code, shown) = project.run(&["--same-logic", "main"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("a.luau: different: file removed"), "{shown}");
}

#[test]
fn same_code_accepts_comments_only() {
    let ignore = (".pleamar-lint/config.toml", "[project]\nignore = [\".tache\"]\n");
    let project = Project::new("code", &[ignore, ("a.luau", "a = 1 -- old\n"), ("bin/tool", "#!/bin/sh\necho a\n")]);
    project.write("a.luau", "-- new\na = 1\n");
    project.write("bin/tool", "#!/bin/sh\n# said\necho a\n");
    project.write(".tache/notes.luau", "b = 2\n");
    let (code, shown) = project.run(&["--same-code", "main"]);
    assert_eq!(code, 0, "{shown}");
    project.write("bin/tool", "#!/bin/sh\necho b\n");
    let (code, shown) = project.run(&["--same-code", "main"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.starts_with("bin/tool:2: different: echo a -> echo b\n"), "{shown}");
}

#[test]
fn a_git_or_tool_error_is_never_a_proof() {
    let project = Project::new("errors", &[("a.luau", LOGIC)]);
    let fails = |arguments: &[&str], said: &str| {
        let (code, shown) = project.run(arguments);
        assert_eq!((code, shown.lines().count()), (2, 1), "{shown}");
        assert!(shown.contains(said) && !shown.contains("proven"), "{shown}");
    };
    for option in ["--same-names", "--same-logic", "--same-code"] {
        fails(&[option, "nowhere"], "unknown reference");
        fails(&[option, "main..nowhere"], "unknown reference");
    }
    for other in [&["--plan"][..], &["--scope"], &["--write-baseline"], &["--same-names", "main"], &["--rename", "m"]] {
        fails(&[&["--same-code", "main"], other].concat(), "exclude each other");
    }
    fails(&["--dry-run"], "goes with");
    project.write("a.luau", "local = \n");
    fails(&["--same-logic", "main"], "luau-compile");
    fs::write(project.0.join("a.luau"), [0xff, b'\n']).unwrap();
    fails(&["--same-code", "main"], "not UTF-8");
    // No compiler: an empty tools folder, and a `PATH` that only has git.
    project.write("a.luau", LOGIC);
    let tools = project.0.join(".git/tools");
    fs::create_dir_all(&tools).unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|folder| folder.join("git"))
        .find(|candidate| candidate.is_file())
        .unwrap();
    std::os::unix::fs::symlink(git, tools.join("git")).unwrap();
    let (code, shown) =
        project.run_with(&[("PLEAMAR_LINT_VENDOR", &tools), ("PATH", &tools)], &["--same-logic", "main"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("`luau-compile` not found"), "{shown}");
}
