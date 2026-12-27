//! `--fix`: what is corrected, what is never touched, the proof before writing, the writing.
//! `luau-lsp` and `pleamar` are small scripts; `luau-compile` is the real one, as for `--same-logic`.

mod common;
#[path = "common/executable.rs"]
mod executable;
#[path = "common/repository.rs"]
mod repository;

use executable::write_executable;
use repository::Project;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

const RULES: &str = "[rules.whitespace]\nfiles = [\"**/*.luau\", \"**/*.plm\", \"**/*.sh\", \"**/*.md\"]\n";
const CONFIGURATION: &str = ".pleamar-lint/config.toml";

fn read(project: &Project, path: &str) -> String {
    fs::read_to_string(project.0.join(path)).unwrap()
}

fn project(name: &str, files: &[(&str, &str)]) -> Project {
    let mut all = vec![(CONFIGURATION, RULES)];
    all.extend_from_slice(files);
    Project::new(&format!("fix-{name}"), &all)
}

fn script(project: &Project, path: &str, content: &str) {
    write_executable(&project.0.join(path), content);
}

/// A project whose `luau-types` reports, like `luau-lsp`, the lines that hold two statements.
fn split_project(name: &str, source: &str) -> (Project, PathBuf) {
    let rules = "[rules.luau-types]\nfiles = [\"src/*.luau\"]\n[rules.luau-types.options]\nscene = \"menu.plm\"\nask_strict = false\n[rules.whitespace]\nfiles = [\"src/*.luau\"]\n";
    let project =
        Project::new(&format!("fix-{name}"), &[(CONFIGURATION, rules), ("src/a.luau", source), ("menu.plm", "x\n")]);
    let tools = PathBuf::from(format!("{}.tools", project.0.display()));
    let lsp = "#!/bin/sh\nfor argument; do last=$argument; done\n\
               grep -nE 'local .* local |\\) [a-z]+\\(|end [a-z]+ =|1 [a-z]+ =' \"$last\" | cut -d: -f1 | while read -r number; do\n\
               echo \"$last($number,1): SameLineStatement: A new statement is on the same line\"; done\nexit 0\n";
    for (tool, content) in [("luau-lsp", lsp), ("pleamar", "#!/bin/sh\ncat \"$2\"\n")] {
        write_executable(&tools.join(tool), content);
    }
    // This folder replaces `vendor/<platform>/`: without the link, only a `luau-compile` of `PATH` would be found.
    let platform = format!("vendor/{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join(platform).join("luau-compile");
    let link = tools.join("luau-compile");
    if compiler.is_file() && !link.exists() {
        symlink(compiler, link).unwrap();
    }
    (project, tools)
}

fn run_split(project: &Project, tools: &Path, arguments: &[&str]) -> (i32, String) {
    let pleamar = tools.join("pleamar");
    project.run_with(&[("PLEAMAR_LINT_VENDOR", tools), ("PLEAMAR", &pleamar)], arguments)
}

#[test]
fn trailing_spaces_are_removed_and_a_second_pass_changes_nothing() {
    let project = project(
        "trailing",
        &[("a.luau", "local a = 1  \nreturn a\t\n"), ("b.plm", "box {  \n}\n"), ("c.sh", "#!/bin/sh\necho a \n   \n")],
    );
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.starts_with("pleamar-lint: fixed: 5 faults in 3 files\npleamar-lint: ok"), "{shown}");
    assert_eq!(read(&project, "a.luau"), "local a = 1\nreturn a\n");
    assert_eq!(read(&project, "b.plm"), "box {\n}\n");
    assert_eq!(read(&project, "c.sh"), "#!/bin/sh\necho a\n\n");
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.starts_with("pleamar-lint: fixed: 0 faults in 0 files\n"), "{shown}");
}

#[test]
fn texts_keep_their_trailing_spaces() {
    let luau = "local a = [[x  \ny]]\nlocal b = [=[x  \n]=]\nlocal c = `x \\\ny`\nreturn a, b, c\n";
    let shell = "#!/bin/sh\ncat <<EOF\nbody  \nEOF\necho \"two  \nlines\" 'and  \nmore'\necho a\\ \n";
    let plm = "text \"two  \nlines\" {\n}\n";
    let project = project("texts", &[("a.luau", luau), ("b.sh", shell), ("c.plm", plm)]);
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 1, "{shown}");
    assert_eq!(read(&project, "a.luau"), luau);
    assert_eq!(read(&project, "b.sh"), shell);
    assert_eq!(read(&project, "c.plm"), plm);
}

#[test]
fn an_indentation_tab_is_left() {
    let project = project("tab", &[("a.luau", "do\n\tprint(1)  \nend\n")]);
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 1, "{shown}");
    assert_eq!(read(&project, "a.luau"), "do\n\tprint(1)\nend\n");
    assert!(shown.contains("a.luau:2: whitespace: tab character: write spaces instead\n"), "{shown}");
}

#[test]
fn a_stale_exception_is_removed_and_a_used_one_stays() {
    let luau = "-- pleamar-lint: allow whitespace -- stale\nlocal a = 1 -- pleamar-lint: allow whitespace -- stale\n\
                local b = 2 -- kept note -- pleamar-lint: allow whitespace -- stale\n\
                -- pleamar-lint: allow whitespace -- used\nlocal c = 3 \nreturn a, b, c\n";
    let project = project(
        "allow",
        &[
            ("a.luau", luau),
            ("b.sh", "#!/bin/sh\necho a # pleamar-lint: allow whitespace -- stale\n"),
            ("c.plm", "// pleamar-lint: allow whitespace -- stale\nbox {}\n"),
        ],
    );
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(
        read(&project, "a.luau"),
        "local a = 1\nlocal b = 2 -- kept note\n-- pleamar-lint: allow whitespace -- used\nlocal c = 3 \nreturn a, b, c\n"
    );
    assert_eq!(read(&project, "b.sh"), "#!/bin/sh\necho a\n");
    assert_eq!(read(&project, "c.plm"), "box {}\n");
}

#[test]
fn statements_of_one_line_are_split_where_it_is_sure() {
    let source = "local function f()\n    local a = 1 local b = 2\n    print(a) print(b)\n    if a then a = 1 b = 2 end\n    return f\nend\nreturn f\n";
    let (project, tools) = split_project("split", &source.replace('\n', "\r\n"));
    let (code, shown) = run_split(&project, &tools, &["--fix", "--all"]);
    let expected = "local function f()\n    local a = 1\n    local b = 2\n    print(a)\n    print(b)\n    if a then a = 1 b = 2 end\n    return f\nend\nreturn f\n";
    assert_eq!(read(&project, "src/a.luau"), expected.replace('\n', "\r\n"), "{shown}");
    assert_eq!(code, 1, "the body on one line stays reported: {shown}");
    let (_, shown) = run_split(&project, &tools, &["--fix", "--all"]);
    assert!(shown.starts_with("pleamar-lint: fixed: 0 faults in 0 files\n"), "{shown}");
    fs::remove_dir_all(&tools).unwrap();
}

#[test]
fn a_line_freed_of_its_exception_is_split_in_the_same_pass() {
    let source = "print(1) print(2) -- pleamar-lint: allow whitespace -- old\nprint(3) print(4)\n";
    let (project, tools) = split_project("freed", source);
    let (code, shown) = run_split(&project, &tools, &["--fix", "--all"]);
    assert_eq!(read(&project, "src/a.luau"), "print(1)\nprint(2)\nprint(3)\nprint(4)\n", "{shown}");
    assert_eq!(code, 0, "{shown}");
    let (_, shown) = run_split(&project, &tools, &["--fix", "--all"]);
    assert!(shown.starts_with("pleamar-lint: fixed: 0 faults in 0 files\n"), "{shown}");
    fs::remove_dir_all(&tools).unwrap();
}

#[test]
fn a_line_under_a_removed_exception_line_is_split_in_the_same_pass() {
    let source = "-- pleamar-lint: allow whitespace -- old\nprint(1) print(2)\n";
    let (project, tools) = split_project("under", source);
    let (code, shown) = run_split(&project, &tools, &["--fix", "--all"]);
    assert_eq!(read(&project, "src/a.luau"), "print(1)\nprint(2)\n", "{shown}");
    assert_eq!(code, 0, "{shown}");
    fs::remove_dir_all(&tools).unwrap();
}

#[test]
fn a_line_cut_in_part_is_not_counted_as_corrected() {
    let source = "print(1) print(2) type Number = number\nreturn 1\n";
    let (project, tools) = split_project("part", source);
    let (_, shown) = run_split(&project, &tools, &["--fix", "--all"]);
    assert_eq!(read(&project, "src/a.luau"), "print(1)\nprint(2) type Number = number\nreturn 1\n", "{shown}");
    assert!(shown.starts_with("pleamar-lint: fixed: 0 faults in 1 file\n"), "{shown}");
    fs::remove_dir_all(&tools).unwrap();
}

#[test]
fn an_exception_line_under_another_exception_stays() {
    // Without the second line, the first exception would silence the third.
    let source = "local a = 1 -- pleamar-lint: allow whitespace -- used \n\
                  -- pleamar-lint: allow whitespace -- stale\nreturn a\n";
    let project = project("stacked", &[("a.luau", source)]);
    let (_, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(read(&project, "a.luau"), source, "{shown}");
}

#[test]
fn a_named_file_that_no_rule_reads_is_said() {
    let project = project("unread", &[("a.txt", "x \n")]);
    let named = project.0.join("a.txt").display().to_string();
    let (code, shown) = project.run(&["--fix", &named]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.starts_with("pleamar-lint: not fixed: a.txt: no rule reads it\n"), "{shown}");
}

#[test]
fn a_file_that_cannot_be_written_does_not_stop_the_others() {
    let project = project("locked", &[("a/a.plm", "box {} \n"), ("b.plm", "box {} \n")]);
    let folder = project.0.join("a");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
    let (code, shown) = project.run(&["--fix", "--all"]);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("not fixed: a/a.plm: "), "{shown}");
    assert!(shown.contains("fixed: 1 fault in 1 file\n"), "{shown}");
    assert_eq!(read(&project, "b.plm"), "box {}\n");
}

#[test]
fn dry_run_shows_the_difference_and_writes_nothing() {
    let project = project("dry", &[("a.luau", "local a = 1  \nreturn a\n")]);
    let (code, shown) = project.run(&["--fix", "--dry-run", "--all"]);
    assert_eq!(code, 1, "{shown}");
    assert_eq!(
        shown,
        "--- a/a.luau\n+++ b/a.luau\n@@ -1,2 +1,2 @@\n-local a = 1  \n+local a = 1\n return a\n\
         pleamar-lint: fixed: 1 fault in 1 file (dry run, nothing written)\n"
    );
    assert_eq!(read(&project, "a.luau"), "local a = 1  \nreturn a\n");
}

#[test]
fn dry_run_keeps_the_ends_of_windows_lines() {
    let useless = "local a = 1 -- pleamar-lint: allow whitespace -- old";
    let project = project("dry-windows", &[("a.luau", &format!("{useless}\r\nreturn a\r\n"))]);
    let (code, shown) = project.run(&["--fix", "--dry-run", "--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains(&format!("-{useless}\r\n+local a = 1\r\n return a\r\n")), "{shown:?}");
}

#[test]
fn wrong_options_are_refused() {
    let project = project("usage", &[]);
    for arguments in [
        &["--dry-run"][..],
        &["--fix", "--write-baseline"],
        &["--fix", "--plan"],
        &["--fix", "--scope"],
        &["--fix", "--rename", "map"],
        &["--fix", "--same-code", "HEAD"],
        &["--fix", "absent.luau"],
        &["--fix", "--dry-run", "--format", "json"],
        &["--fix", "--dry-run", "--format", "github"],
    ] {
        let (code, shown) = project.run(arguments);
        assert_eq!(code, 2, "{arguments:?}: {shown}");
        assert!(shown.contains("--fix") || shown.contains("absent.luau"), "{arguments:?}: {shown}");
    }
}

#[test]
fn a_file_that_cannot_be_proven_is_left_with_its_reason() {
    let project = project("unproven", &[("a.md", "title  \n"), ("b.luau", "return 1 \n")]);
    let empty = project.0.join(".git/path");
    fs::create_dir_all(&empty).unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|folder| folder.join("git"))
        .find(|git| git.is_file());
    symlink(git.unwrap(), empty.join("git")).unwrap();
    let (code, shown) = project.run_with(&[("PATH", &empty), ("PLEAMAR_LINT_VENDOR", &empty)], &["--fix", "--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("pleamar-lint: not fixed: a.md: no proof for this kind of file\n"), "{shown}");
    assert!(
        shown.contains("pleamar-lint: not fixed: b.luau: ") && shown.contains("`luau-compile` not found"),
        "{shown}"
    );
    assert_eq!((read(&project, "a.md"), read(&project, "b.luau")), ("title  \n".to_owned(), "return 1 \n".to_owned()));
}

#[test]
fn a_file_changed_since_it_was_read_is_left() {
    let project = project("changed", &[("a.luau", "return 1 \n")]);
    let tools = project.0.join(".git/tools");
    let target = project.0.join("a.luau");
    script(
        &project,
        ".git/tools/luau-compile",
        &format!("#!/bin/sh\necho 'return 2 ' > '{}'\necho RETURN\n", target.display()),
    );
    let (code, shown) = project.run_with(&[("PLEAMAR_LINT_VENDOR", &tools)], &["--fix", "--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("not fixed: a.luau: changed since it was read"), "{shown}");
    assert_eq!(read(&project, "a.luau"), "return 2 \n");
}

#[test]
fn permissions_links_and_line_ends_are_kept() {
    let project = project("kept", &[("b.sh", "#!/bin/sh\r\necho a # pleamar-lint: allow whitespace -- stale\r\n")]);
    fs::set_permissions(project.0.join("b.sh"), fs::Permissions::from_mode(0o750)).unwrap();
    symlink("b.sh", project.0.join("link.sh")).unwrap();
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(read(&project, "b.sh"), "#!/bin/sh\r\necho a\r\n");
    assert_eq!(fs::metadata(project.0.join("b.sh")).unwrap().permissions().mode() & 0o777, 0o750);
    assert!(fs::symlink_metadata(project.0.join("link.sh")).unwrap().is_symlink());
    let link = project.0.join("link.sh").display().to_string();
    let (_, shown) = project.run(&["--fix", &link]);
    assert!(fs::symlink_metadata(project.0.join("link.sh")).unwrap().is_symlink(), "{shown}");
}

#[test]
fn baselined_and_reported_faults_are_left_unless_the_file_is_named() {
    let project = project("noted", &[("a.luau", "local a = 1 \n"), ("b.luau", "return 1\n")]);
    let (code, shown) = project.run(&["--write-baseline"]);
    assert_eq!(code, 0, "{shown}");
    project.write("b.luau", "return 1 \n");
    let (code, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(
        (read(&project, "a.luau"), read(&project, "b.luau")),
        ("local a = 1 \n".to_owned(), "return 1\n".to_owned())
    );
    project.write(CONFIGURATION, &format!("{RULES}report = true\n"));
    project.write("b.luau", "return 1 \n");
    let (_, shown) = project.run(&["--fix", "--all"]);
    assert_eq!(read(&project, "b.luau"), "return 1 \n", "{shown}");
    let named = project.0.join("b.luau").display().to_string();
    let (code, shown) = project.run(&["--fix", &named]);
    assert_eq!((code, read(&project, "b.luau").as_str()), (0, "return 1\n"), "{shown}");
}

#[test]
fn named_files_are_the_only_ones_corrected() {
    let project = project("named", &[("a.luau", "return 1 \n"), ("b.luau", "return 1 \n")]);
    let named = project.0.join("a.luau").display().to_string();
    let (code, shown) = project.run(&["--fix", &named]);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(
        (read(&project, "a.luau"), read(&project, "b.luau")),
        ("return 1\n".to_owned(), "return 1 \n".to_owned())
    );
}

#[test]
fn the_json_object_counts_what_was_fixed() {
    let project = project("json", &[("a.luau", "return 1 \n")]);
    let (code, shown) = project.run(&["--fix", "--all", "--format", "json"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.starts_with("{\"format_version\":1,"), "{shown}");
    assert!(shown.contains("\"fixed\":{\"faults\":1,\"files\":1}"), "{shown}");
}
