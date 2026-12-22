//! `--rename`: each refusal, nothing written after one, a second pass that changes nothing.

mod common;
#[path = "common/repository.rs"]
mod repository;

use repository::Project;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

const FILES: [(&str, &str); 5] = [
    ("src/a.luau", "local ab, cd = 1, 2\n"),
    ("b.sh", "echo ab\n"),
    (".tache/notes.md", "ab\n"),
    (".claude/notes.md", "ab\n"),
    (".pleamar-lint/config.toml", "[project]\nignore = [\".tache\", \".claude\"]\n"),
];

fn read(project: &Project, path: &str) -> String {
    fs::read_to_string(project.0.join(path)).unwrap()
}

/// The map is kept in git's folder, so that it is not itself renamed.
fn run(project: &Project, map: &str, more: &[&str]) -> (i32, String) {
    project.write(".git/map", map);
    let path = project.0.join(".git/map").display().to_string();
    project.run(&[&["--rename", path.as_str()], more].concat())
}

#[test]
fn each_refusal_writes_nothing() {
    let project = Project::new("refusals", &FILES);
    for (map, said) in [
        ("ab xy\nonly\n", ":2: refused: unreadable line"),
        ("ab xy\n1a b\n", ":2: refused: unreadable line"),
        ("ab xy\nab zz\n", ":2: refused: `ab` has two new names"),
        ("ab cd\n", "src/a.luau: refused: `ab` -> `cd`, but `cd` is already there"),
        ("ab xy\ncd xy src/*\n", "src/a.luau: refused: `cd` and `ab` would both become `xy`"),
    ] {
        let (code, shown) = run(&project, map, &[]);
        assert_eq!((code, shown.lines().count()), (1, 2), "{shown}");
        assert!(shown.contains(said) && shown.ends_with("1 refusal, nothing written\n"), "{shown}");
        for (path, content) in FILES {
            assert_eq!(read(&project, path), content);
        }
    }
}

#[test]
fn names_are_replaced_once_and_permissions_links_and_notes_stay() {
    let project = Project::new("rename", &FILES);
    let script = project.0.join("b.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();
    symlink("b.sh", project.0.join("link.sh")).unwrap();
    let (code, shown) = run(&project, "ab xy # comment\n", &["--dry-run"]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(shown, "pleamar-lint: 2 replacements in 2 files (dry run, nothing written)\n");
    assert_eq!(read(&project, "b.sh"), "echo ab\n");
    let (code, shown) = run(&project, "ab xy\n", &[]);
    assert_eq!((code, shown.as_str()), (0, "pleamar-lint: 2 replacements in 2 files\n"));
    assert_eq!(
        (read(&project, "b.sh"), read(&project, "src/a.luau")),
        ("echo xy\n".into(), "local xy, cd = 1, 2\n".into())
    );
    assert_eq!(fs::metadata(&script).unwrap().permissions().mode() & 0o777, 0o750);
    assert!(fs::symlink_metadata(project.0.join("link.sh")).unwrap().is_symlink());
    assert_eq!((read(&project, ".tache/notes.md"), read(&project, ".claude/notes.md")), ("ab\n".into(), "ab\n".into()));
    let (code, shown) = run(&project, "ab xy\n", &[]);
    assert_eq!((code, shown.as_str()), (0, "pleamar-lint: 0 replacements in 0 files\n"));
}

#[test]
fn a_missing_map_is_an_error() {
    let project = Project::new("no-map", &FILES);
    let (code, shown) = project.run(&["--rename", "/nowhere/map"]);
    assert_eq!(code, 2, "{shown}");
}

#[test]
fn a_map_that_chains_names_warns() {
    let project = Project::new("chained", &[("a.luau", "ab, cd = 1, 2\n")]);
    let (code, shown) = run(&project, "ab cd\ncd ef\n", &[]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.starts_with("pleamar-lint: warning: the map has 1 name both old and new"), "{shown}");
    assert_eq!(read(&project, "a.luau"), "cd, ef = 1, 2\n");
}

#[test]
fn a_folder_that_cannot_be_read_stops_the_renaming() {
    let project = Project::new("closed", &FILES);
    let folder = project.0.join("src");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o600)).unwrap();
    let (code, shown) = run(&project, "ab xy\n", &[]);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(code, 2, "{shown}");
    assert_eq!((read(&project, "b.sh"), read(&project, "src/a.luau")), ("echo ab\n".into(), FILES[0].1.into()));
}
