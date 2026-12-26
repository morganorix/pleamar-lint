//! Projects that are not the menu: other folders, tabulations, accented names, scripts outside `bin/`.

mod common;
#[path = "common/repository.rs"]
mod repository;

use repository::Project;
use std::fs;
use std::path::Path;
use std::process::Command;

fn read(project: &Project, path: &str) -> String {
    fs::read_to_string(project.0.join(path)).unwrap()
}

fn rename(project: &Project, map: &str) -> (i32, String) {
    project.write(".git/map", map);
    let path = project.0.join(".git/map").display().to_string();
    project.run(&["--rename", path.as_str()])
}

fn same_code(before: &str, after: &str, path: &str) -> (i32, String) {
    let name: String = format!("proof-{path}-{}", before.len() * 1000 + after.len()).replace(['/', '.'], "-");
    let project = Project::new(&name, &[(path, before)]);
    project.write(path, after);
    project.run(&["--same-code", "main"])
}

/// The expected findings were written by hand from the files of `tests/fixtures/witness`.
#[test]
fn the_witness_project_gives_the_findings_written_by_hand() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/witness");
    let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .args(["--all", "--each"])
        .arg(&root)
        .env("LINT_CACHE", "0")
        .output()
        .unwrap();
    let shown = common::text(&output.stdout) + &common::text(&output.stderr);
    let found: Vec<&str> = shown
        .lines()
        // Findings only: neither the level titles nor the closing line.
        .filter(|line| line.contains(": ") && !line.starts_with("pleamar"))
        .collect();
    let long = |line: usize, name: &str| {
        format!(
            "lib/formes.luau:{line}: function-length: `{name}` holds 3 lines (2 at most): cut it into smaller functions"
        )
    };
    let expected = [
        long(4, "premiere"),
        long(10, "M.zweite"),
        long(16, "M:tercera"),
        long(22, "M.quatrieme"),
        long(28, "fuenfte"),
        long(35, "sexta"),
        "lib/kommentare.luau:1: comment-language: comment is not in English: translate it".to_owned(),
        "lib/kommentare.luau:3: comment-language: comment is not in English: translate it".to_owned(),
        "ui/écran.plm:4: literal-outside-let: number outside let: 10px 2deg: give it a name with `let`, and write the name here".to_owned(),
        "ui/écran.plm:5: literal-outside-let: number outside let: 50% 3: give it a name with `let`, and write the name here".to_owned(),
        "tools/salue:2: whitespace: trailing space: remove it".to_owned(),
        "tools/salue:4: whitespace: trailing tab character: remove it".to_owned(),
    ];
    let mut expected: Vec<&str> = expected.iter().map(String::as_str).collect();
    let mut found = found;
    expected.sort_unstable();
    found.sort_unstable();
    assert_eq!(found, expected, "{shown}");
}

#[test]
fn a_name_stops_at_the_letters_of_every_alphabet() {
    // The second word is written with a combining accent (`e` then U+0301).
    let text = "réseau re\u{301}seau seau seauя\n";
    let project = Project::new("alphabets", &[("a.luau", text)]);
    let (code, shown) = rename(&project, "seau bucket\n");
    assert_eq!(code, 0, "{shown}");
    assert_eq!(read(&project, "a.luau"), "réseau re\u{301}seau bucket seauя\n");
    let (code, shown) = rename(&project, "re\u{301}seau net\nréseau web\n");
    assert_eq!(code, 0, "{shown}");
    assert_eq!(read(&project, "a.luau"), "web net bucket seauя\n");
}

#[test]
fn a_renaming_names_the_text_files_it_does_not_read() {
    let files = [("a.luau", "ab\n"), ("c.lua", "ab\n"), ("d.js", "abc\n"), ("e.yaml", "k: ab\n")];
    let project = Project::new("unread", &files);
    let (code, shown) = rename(&project, "ab xy\n");
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("warning: not read, an old name is in: c.lua, e.yaml\n"), "{shown}");
    assert_eq!((read(&project, "c.lua"), read(&project, "a.luau")), ("ab\n".into(), "xy\n".into()));
}

#[test]
fn scripts_are_known_by_extension_or_first_line_not_by_folder() {
    for path in ["tools/run", "x.bash"] {
        let (code, shown) = same_code("#!/bin/sh\necho a\n", "#!/bin/sh\necho b\n", path);
        assert_eq!(code, 1, "{path}: {shown}");
    }
    let (code, shown) = same_code("a\n", "b\n", "bin/data");
    assert_eq!(code, 0, "{shown}");
}

#[test]
fn indentation_counts_in_python_and_the_text_of_a_here_document_in_shell() {
    let unproven = [
        ("a.py", "if a:\n    b()\n    c()\n", "if a:\n    b()\nc()\n"),
        ("a.py", "x = \"\"\"\n# one\n\"\"\"\n", "x = \"\"\"\n# two\n\"\"\"\n"),
        ("a.sh", "cat <<END\n# one\nEND\n", "cat <<END\n# two\nEND\n"),
        ("a.sh", "cat <<-'END'\n\t a\n\tEND\n", "cat <<-'END'\n\ta\n\tEND\n"),
        ("a.sh", "x='\n# one\n'\n", "x='\n# two\n'\n"),
        ("a.sh", "echo \"a # b\n\"\n", "echo \"a # c\n\"\n"),
        ("a.sh", "a \\\nb\n", "a \\\n# said\nb\n"),
        ("a.sh", "x=\"$(echo \"a # b\")\"\n", "x=\"$(echo \"a # c\")\"\n"),
        ("a.sh", "x=\"$(\n echo \"\n# b\" )\"\n", "x=\"$(\n echo \"\n# c\" )\"\n"),
        ("a.sh", "x=\"$(case a in a) echo \"a # b\";; esac)\"\n", "x=\"$(case a in a) echo \"a # c\";; esac)\"\n"),
        ("a.sh", "x=\"`echo \\\"a # b\\\"`\"\n", "x=\"`echo \\\"a # c\\\"`\"\n"),
        ("a.sh", "x=\"${y:-it's}\" z='a # b'\n", "x=\"${y:-it's}\" z='a # c'\n"),
        ("a.sh", "x=${y/ #a/}\n", "x=${y/ #b/}\n"),
        ("a.sh", "echo $(date)#a\n", "echo $(date)#b\n"),
        ("a.sh", "echo a\\\n#b\n", "echo a\\\n#c\n"),
        ("a.sh", "cat <<'A B'\n# one\nA B\n", "cat <<'A B'\n# two\nA B\n"),
        ("a.fish", "echo 'it\\'s # b'\n", "echo 'it\\'s # c'\n"),
        ("a.py", "x = f\"{d[\"a # b\"]}\"\n", "x = f\"{d[\"a # c\"]}\"\n"),
        ("tool", "#!/usr/bin/env node\n// one\n", "#!/usr/bin/env node\n// two\n"),
    ];
    for (path, before, after) in unproven {
        let (code, shown) = same_code(before, after, path);
        assert_eq!(code, 1, "{before:?} -> {after:?}: {shown}");
    }
    let proven = [
        ("a.sh", "x=\"$(echo \"${#a}\")\" # it's one\ny=1 # b\n", "x=\"$(echo \"${#a}\")\" # two\ny=1\n"),
        ("a.sh", "x=$(\n  a # one\n)\n", "x=$(\n  a # two\n)\n"),
        ("a.sh", "case a in\na) b ;; # it's one\nesac\n", "case a in\na) b ;;\nesac\n"),
        ("a.fish", "echo `a (b) # it's one\n", "echo `a (b)\n"),
        ("a.py", "x = f\"{d['a']} {{\"  # it's one\n", "x = f\"{d['a']} {{\"\n"),
        ("b.py", "# one\nif a:\n    b()  # c\n", "if a:\n\n    # two\n    b()\n"),
        (
            "b.sh",
            "# it's one\ncat <<END\nx\nEND\n# two\necho $# \"<<<\" a\n",
            "cat <<END\nx\nEND\necho $# \"<<<\" a # said\n",
        ),
    ];
    for (path, before, after) in proven {
        let (code, shown) = same_code(before, after, path);
        assert_eq!(code, 0, "{before:?} -> {after:?}: {shown}");
    }
}

#[test]
fn ignored_paths_are_never_read_by_the_check_the_renaming_and_the_proofs() {
    let files = [
        (".pleamar-lint/config.toml", "[project]\nignore = [\"out\"]\n[rules.whitespace]\nfiles = [\"**/*.luau\"]\n"),
        ("a.luau", "ab = 1\n"),
        ("out/b.luau", "ab = 1 \n"),
    ];
    let project = Project::new("ignore", &files);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    let (code, shown) = rename(&project, "ab xy\n");
    assert_eq!(code, 0, "{shown}");
    assert_eq!(read(&project, "out/b.luau"), "ab = 1 \n");
    project.write("a.luau", "ab = 1 -- said\n");
    project.write("out/b.luau", "ab = 2\n");
    let (code, shown) = project.run(&["--same-code", "main"]);
    assert_eq!(code, 0, "{shown}");
}

#[test]
fn all_leaves_out_what_git_ignores() {
    let files = [
        (".pleamar-lint/config.toml", "[rules.whitespace]\nfiles = [\"**/*.luau\"]\n"),
        (".gitignore", "node_modules/\n*.tmp.luau\n"),
        ("a.luau", "a = 1\n"),
    ];
    let project = Project::new("git-ignored", &files);
    project.write("node_modules/b.luau", "b \n");
    project.write("c.tmp.luau", "c \n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, shown.contains("ok (1 file,")), (0, true), "{shown}");
    fs::remove_dir_all(project.0.join(".git")).unwrap();
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
}

#[test]
fn tabulations_are_refused_unless_allowed() {
    for (options, code_expected) in [("", 1), ("options = { tabs = true }\n", 0)] {
        let configuration = format!("[rules.whitespace]\nfiles = [\"*.luau\"]\n{options}");
        let project = Project::new(
            &format!("tabs-{code_expected}"),
            &[(".pleamar-lint/config.toml", &configuration), ("a.luau", "\ta = 1\n")],
        );
        let (code, shown) = project.run(&["--all"]);
        assert_eq!(code, code_expected, "{shown}");
    }
}
