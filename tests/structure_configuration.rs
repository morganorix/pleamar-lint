//! `--structure` judges the configuration of the project: information, never a fault.

mod common;

use common::text;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Project(PathBuf);

impl Project {
    fn new(name: &str, configuration: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-review-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let mut all = files.to_vec();
        if !configuration.is_empty() {
            all.push((".pleamar-lint/config.toml", configuration));
        }
        for (path, content) in all {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        Self(root)
    }

    fn run(&self, arguments: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).args(arguments).arg(&self.0).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    }

    fn map(&self) -> String {
        self.run(&["--structure"])
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const SCENE: &str = "scene App {\n  include \"part/a.plm\"\n}\n";
const PART: &str = "part A {\n  box { color: #ff0000 }\n  box { color: #ff0000 }\n  box { color: #ff0000 }\n}\n";
const PLAIN: &str = "scene App {\n  box { }\n}\n";

/// The lines told about the configuration.
fn told(map: &str) -> String {
    let mut lines = map.lines().skip_while(|line| !line.starts_with("configuration"));
    let mut found = vec![lines.next().unwrap_or_else(|| panic!("{map}"))];
    found.extend(lines.take_while(|line| line.starts_with("  ")));
    found.join("\n")
}

fn at(line: usize) -> String {
    format!(".pleamar-lint/config.toml:{line}:")
}

#[test]
fn an_ignored_file_that_a_scene_reaches_is_told_and_opens_the_answers() {
    let ignored =
        Project::new("reached", "[project]\nignore = [\"part\"]\n", &[("app.plm", SCENE), ("part/a.plm", PART)]);
    let map = ignored.map();
    assert!(map.contains("1 files ignored by the configuration, 1 of them reached by a scene"), "{map}");
    assert!(map.contains("summary: values: to check"), "{map}");
    assert!(!map.contains("colour present") && !map.contains("colour not needed"), "{map}");
    assert!(map.contains("before step 1:"), "{map}");
    assert!(told(&map).contains(&at(2)), "{map}");
    assert!(map.contains("nothing to propose until values, `to check`, is checked"), "{map}");
    assert!(map.contains("  to check first: take the files that a scene reaches out of `ignore`"), "{map}");
}

#[test]
fn an_ignored_file_that_nothing_reaches_changes_nothing() {
    let files = [("app.plm", SCENE), ("part/a.plm", PART), ("vendor/b.plm", PART)];
    let project = Project::new("unreached", "[project]\nignore = [\"vendor\"]\n", &files);
    let map = project.map();
    assert!(map.contains("1 files ignored by the configuration, 0 of them reached by a scene"), "{map}");
    assert!(map.contains("summary: values: absent"), "{map}");
    assert!(!map.contains("before step 1:"), "{map}");
    assert!(!told(&map).contains("ignore"), "{map}");
    assert!(!map.contains("nothing to propose until "), "{map}");
}

#[test]
fn an_ignored_scene_is_counted_and_opens_the_answer_of_the_project() {
    let files = [("app.plm", PLAIN), ("other/b.plm", PLAIN)];
    let project = Project::new("scene", "[project]\nignore = [\"other\"]\n", &files);
    let map = project.map();
    assert!(map.contains("1 files ignored by the configuration, 1 of them reached"), "{map}");
    assert!(map.contains("summary: values: to check"), "{map}");
}

#[test]
fn an_ignored_scene_of_a_hidden_folder_is_a_tool_file_and_changes_nothing() {
    let files = [("app.plm", PLAIN), (".tools/trial.plm", PLAIN)];
    let project = Project::new("hidden", "[project]\nignore = [\".tools\"]\n", &files);
    let map = project.map();
    assert!(map.contains("1 files ignored by the configuration, 0 of them reached"), "{map}");
    assert!(!map.contains("to check, ") && !map.contains("summary: values: to check"), "{map}");
    assert_eq!(told(&map).lines().count(), 1, "{map}");
}

#[test]
fn a_rule_turned_off_is_told_and_one_left_on_is_not() {
    let off = "[rules.whitespace]\nenabled = false\nfiles = [\"**/*.plm\"]\n";
    let map = Project::new("off", off, &[("app.plm", PLAIN)]).map();
    assert!(told(&map).contains(&at(2)), "{map}");
    let on = "[rules.whitespace]\nenabled = true\nfiles = [\"**/*.plm\"]\n";
    let map = Project::new("on", on, &[("app.plm", PLAIN)]).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
}

#[test]
fn a_rule_that_reads_no_file_or_excludes_all_is_told() {
    let configuration = "[rules.whitespace]\nfiles = [\"src/**/*.plm\"]\n[rules.body-shape-property]\nfiles = [\"*.plm\"]\nexclude = [\"app.plm\"]\n[rules.captured-name]\nfiles = [\"*.plm\"]\nexclude = [\"b.plm\"]\n";
    let project = Project::new("empty", configuration, &[("app.plm", PLAIN)]);
    let told = told(&project.map());
    assert!(told.contains(&at(2)) && told.contains(&at(5)), "{told}");
    assert!(!told.contains("captured-name"), "{told}");
}

#[test]
fn the_faults_noted_in_the_baseline_are_counted_by_rule() {
    let configuration = "[rules.whitespace]\nfiles = [\"*.plm\"]\n[rules.captured-name]\nfiles = [\"*.plm\"]\n";
    let baseline = "[[entry]]\nrule = \"whitespace\"\nfile = \"app.plm\"\nline = \"x\"\ncount = 3\n";
    let files = [("app.plm", PLAIN), (".pleamar-lint/baseline.toml", baseline)];
    let told = told(&Project::new("baseline", configuration, &files).map());
    assert!(told.contains(&at(1)) && told.contains("3 faults"), "{told}");
    assert!(!told.contains("captured-name"), "{told}");
}

#[test]
fn a_limit_beyond_twice_the_default_is_told_and_twice_is_not() {
    let configuration =
        |depth: usize| format!("[rules.nesting-depth]\nfiles = [\"*.luau\"]\noptions = {{ max_depth = {depth} }}\n");
    let files = [("app.plm", PLAIN), ("a.luau", "local a = 1\n")];
    let map = Project::new("deep", &configuration(7), &files).map();
    assert!(told(&map).contains(&at(3)), "{map}");
    let map = Project::new("twice", &configuration(6), &files).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
}

#[test]
fn an_allowed_value_that_is_repeated_is_told_as_a_doubt() {
    let scene = "scene App {\n  text \"a\" { size: 13 }\n  text \"b\" { size: 13 }\n  text \"c\" { size: 13 }\n}\n";
    let configuration = |value: &str| {
        format!("[rules.literal-outside-let]\nfiles = [\"*.plm\"]\noptions = {{ allowed = [\"{value}\"] }}\n")
    };
    let map = Project::new("allowed", &configuration("13"), &[("app.plm", scene)]).map();
    assert!(told(&map).contains(&at(3)) && told(&map).contains("may"), "{map}");
    let map = Project::new("other", &configuration("2"), &[("app.plm", scene)]).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
}

#[test]
fn a_message_naming_a_file_that_is_not_there_is_told() {
    let configuration = |file: &str| {
        format!(
            "[rules.colors]\nkind = \"forbidden-pattern\"\nfiles = [\"*.plm\"]\noptions = {{ pattern = 'x', message = \"use {file}\" }}\n"
        )
    };
    let files = [("app.plm", PLAIN), ("src/theme.plm", "library Theme {\n}\n")];
    let map = Project::new("gone", &configuration("src/colors.plm"), &files).map();
    assert!(told(&map).contains(&at(4)) && told(&map).contains("src/colors.plm"), "{map}");
    let map = Project::new("there", &configuration("theme.plm"), &files).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
}

#[test]
fn a_comment_keeps_a_remark_only_counted_but_never_what_is_ignored() {
    let configuration = "[project]\n# third party\nignore = [\"part\"]\n# not wanted here\n[rules.whitespace]\nenabled = false\nfiles = [\"*.plm\"]\n[rules.captured-name]\nenabled = false # later\nfiles = [\"*.plm\"]\n[rules.body-shape-property]\nenabled = false\nfiles = [\"*.plm\"]\n";
    let project = Project::new("kept", configuration, &[("app.plm", SCENE), ("part/a.plm", PART)]);
    let told = told(&project.map());
    assert!(told.contains(&at(3)) && told.contains(&at(12)), "{told}");
    assert!(!told.contains(&at(6)) && !told.contains(&at(9)), "{told}");
    assert!(told.contains("2 kept on purpose, with a comment"), "{told}");
}

#[test]
fn ten_remarks_at_most_the_gravest_first() {
    let rule =
        |number: usize| format!("[rules.r{number}]\nkind = \"whitespace\"\nenabled = false\nfiles = [\"*.plm\"]\n");
    let mut configuration: String = (0..11).map(rule).collect();
    configuration.push_str("[project]\nignore = [\"part\"]\n");
    let project = Project::new("many", &configuration, &[("app.plm", SCENE), ("part/a.plm", PART)]);
    let told = told(&project.map());
    assert!(told.contains("and 2 more"), "{told}");
    assert!(told.lines().nth(1).unwrap().contains("ignore"), "{told}");
}

#[test]
fn without_a_configuration_one_line_says_so() {
    let map = Project::new("none", "", &[("app.plm", PLAIN)]).map();
    assert_eq!(told(&map), "configuration: no .pleamar-lint/config.toml", "{map}");
    assert!(!map.contains("files ignored"), "{map}");
}

#[test]
fn the_written_starting_configuration_gets_no_reproach() {
    let files = [("app.plm", PLAIN), ("a.luau", "local a = 1\n"), ("run.sh", "#!/bin/sh\n")];
    let project = Project::new("init", "", &files);
    project.run(&["--init"]);
    let told_full = told(&project.map());
    assert_eq!(told_full.lines().count(), 1, "{told_full}");
    let project = Project::new("init-no-script", "", &files[..2]);
    project.run(&["--init"]);
    let told = told(&project.map());
    assert!(told.contains("nothing to read") && told.contains(".sh"), "{told}");
    assert!(!told.contains("Fix:"), "{told}");
}

#[test]
fn json_says_the_same_and_the_project_is_not_written() {
    let configuration = "[rules.whitespace]\nenabled = false\nfiles = [\"*.plm\"]\n";
    let project = Project::new("json", configuration, &[("app.plm", PLAIN)]);
    let json = project.run(&["--structure", "--format", "json"]);
    assert!(json.contains("\"configuration\":{") && json.contains("\"line\":2"), "{json}");
    assert_eq!(project.map(), project.map());
    assert_eq!(fs::read_to_string(project.0.join(".pleamar-lint/config.toml")).unwrap(), configuration);
}

/// The line of `told` that holds `part`.
fn line_with<'text>(told: &'text str, part: &str) -> &'text str {
    told.lines().find(|line| line.contains(part)).unwrap_or_else(|| panic!("{part} not in {told}"))
}

#[test]
fn ignoring_every_file_that_a_rule_reads_is_told() {
    let configuration = "[project]\nignore = [\"**/*.luau\"]\n[rules.luau-global]\nfiles = [\"**/*.luau\"]\n";
    let files = [("app.plm", PLAIN), ("a.luau", "local a = 1\n")];
    let map = Project::new("ignored-all", configuration, &files).map();
    let line = line_with(&told(&map), "luau-global").to_owned();
    assert!(line.contains(&at(2)) && line.contains("`ignore` leaves out all"), "{map}");
    assert!(!map.contains("the project has no"), "{map}");
    let part = configuration.replace("**/*.luau\"]\n[rules", "b.luau\"]\n[rules");
    let files = [("app.plm", PLAIN), ("a.luau", "local a = 1\n"), ("b.luau", "local b = 1\n")];
    let map = Project::new("ignored-some", &part, &files).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
}

#[test]
fn an_absent_extension_that_the_starting_configuration_does_not_write_is_told() {
    let configuration = |ends: &str| format!("[rules.captured-name]\nfiles = [{ends}]\n");
    let files = [("app.plm", PLAIN)];
    let map = Project::new("lua", &configuration("\"**/*.lua\""), &files).map();
    assert!(line_with(&told(&map), "captured-name").contains(&at(2)), "{map}");
    let map = Project::new("lua-beside", &configuration("\"**/*.plm\", \"**/*.lua\""), &files).map();
    assert!(line_with(&told(&map), "`.lua`").contains(&at(2)), "{map}");
    let map = Project::new("luau", &configuration("\"**/*.plm\", \"**/*.luau\""), &files).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
    let map = Project::new("luau-only", &configuration("\"**/*.luau\""), &files).map();
    assert!(told(&map).contains("nothing to read") && !told(&map).contains("Fix:"), "{map}");
}

/// Takes every right of `path` away.
fn lock(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn an_ignored_folder_or_file_that_cannot_be_read_is_noted() {
    let files = [("app.plm", PLAIN), ("vendor/shut/b.plm", PLAIN), ("vendor/c.plm", PLAIN), ("d.plm", PLAIN)];
    let project = Project::new("shut", "[project]\nignore = [\"vendor\", \"d.plm\"]\n", &files);
    assert!(!project.map().contains("cannot be read"));
    let (folder, file) = (project.0.join("vendor/shut"), project.0.join("d.plm"));
    lock(&folder, 0o000);
    lock(&file, 0o000);
    let map = project.map();
    lock(&folder, 0o755);
    lock(&file, 0o644);
    let told = told(&map);
    assert!(line_with(&told, "vendor/shut").contains("cannot be read"), "{map}");
    assert!(line_with(&told, "d.plm").contains("cannot be read"), "{map}");
    // What can be read is still counted.
    assert!(map.contains("2 files ignored by the configuration"), "{map}");
}

#[test]
fn an_ignored_file_that_only_an_aside_scene_reaches_opens_no_answer() {
    let trial = SCENE.replace("part/", "../part/");
    let files = [("app.plm", PLAIN), ("tests/t.plm", trial.as_str()), ("part/a.plm", PART)];
    let map = Project::new("aside", "[project]\nignore = [\"part\"]\n", &files).map();
    assert!(map.contains("1 of them reached by a scene"), "{map}");
    let told = told(&map);
    assert!(line_with(&told, "set aside").contains("note:"), "{map}");
    assert!(!told.contains("to check") && !told.contains("Fix:"), "{map}");
    assert!(!map.contains("summary: values: to check"), "{map}");
}

#[test]
fn an_analysed_scene_that_reaches_a_hidden_folder_still_counts() {
    let scene = SCENE.replace("part/", ".tools/");
    let files = [("app.plm", scene.as_str()), (".tools/a.plm", PART)];
    let map = Project::new("hidden-reached", "[project]\nignore = [\".tools\"]\n", &files).map();
    assert!(map.contains("1 of them reached by a scene"), "{map}");
    assert!(map.contains("summary: values: to check"), "{map}");
}

#[test]
fn the_end_of_a_pattern_or_a_path_outside_names_no_file() {
    let configuration = |message: &str| {
        format!(
            "[rules.colors]\nkind = \"forbidden-pattern\"\nfiles = [\"*.plm\"]\noptions = {{ pattern = 'x', message = '{message}' }}\n"
        )
    };
    let message = "*Test.luau [a-z]x.plm {a,b}.plm x*y.plm /etc/a.plm ~/a.plm src/*/a.plm a{b,c}d.plm";
    let map = Project::new("pattern-end", &configuration(message), &[("app.plm", PLAIN)]).map();
    assert_eq!(told(&map).lines().count(), 1, "{map}");
    let map = Project::new("named", &configuration("see (colors.plm)."), &[("app.plm", PLAIN)]).map();
    assert!(told(&map).contains("colors.plm"), "{map}");
}

#[test]
fn an_exclude_that_takes_nine_files_in_ten_is_told_with_both_numbers() {
    let configuration = "[rules.whitespace]\nfiles = [\"*.plm\"]\nexclude = [\"x*.plm\"]\n";
    let project = |name: &str, excluded: usize, kept: usize| {
        let names: Vec<String> = (0..excluded)
            .map(|number| format!("x{number}.plm"))
            .chain((0..kept).map(|number| format!("k{number}.plm")))
            .collect();
        let files: Vec<(&str, &str)> = names.iter().map(|path| (path.as_str(), PLAIN)).collect();
        told(&Project::new(name, configuration, &files).map())
    };
    let found = project("nine", 9, 1);
    assert!(line_with(&found, &at(3)).contains("9 of its 10 files"), "{found}");
    assert_eq!(project("eight", 8, 2).lines().count(), 1);
    assert_eq!(project("few", 8, 0).lines().count(), 2, "all excluded stays told");
    assert_eq!(project("under-ten", 8, 1).lines().count(), 1);
}

#[test]
fn a_noted_rule_that_is_gone_gets_no_invented_line() {
    let configuration = "# chosen\n[rules.whitespace]\nfiles = [\"*.plm\"]\n";
    let baseline = "[[entry]]\nrule = \"old-rule\"\nfile = \"app.plm\"\nline = \"x\"\ncount = 2\n";
    let files = [("app.plm", PLAIN), (".pleamar-lint/baseline.toml", baseline)];
    let project = Project::new("gone-rule", configuration, &files);
    let map = project.map();
    let line = line_with(&told(&map), "old-rule").to_owned();
    assert!(line.contains("no longer in the configuration") && !line.contains("config.toml:"), "{map}");
    let json = project.run(&["--structure", "--format", "json"]);
    assert!(json.contains("\"line\":null"), "{json}");
}

#[test]
fn json_gives_the_ignored_files_of_each_scene() {
    let project =
        Project::new("json-ignored", "[project]\nignore = [\"part\"]\n", &[("app.plm", SCENE), ("part/a.plm", PART)]);
    let json = project.run(&["--structure", "--format", "json"]);
    assert!(json.contains("\"ignored\":[\"part/a.plm\"]"), "{json}");
    let plain = Project::new("json-plain", "", &[("app.plm", PLAIN)]).run(&["--structure", "--format", "json"]);
    assert!(plain.contains("\"ignored\":[]"), "{plain}");
}

#[test]
fn no_remark_but_the_ignored_files_goes_before_the_steps() {
    let configuration = "[rules.whitespace]\nenabled = false\nfiles = [\"*.plm\"]\n";
    let scene = "scene App {\n  box { color: #ff0000 }\n  box { color: #ff0000 }\n  box { color: #ff0000 }\n}\n";
    let map = Project::new("order", configuration, &[("app.plm", scene)]).map();
    let (before, after) = map.split_once("\ninstruction, step 1").unwrap_or_else(|| panic!("{map}"));
    assert!(!before.contains("turned off") && !before.contains("before step 1"), "{map}");
    assert!(after.contains("turned off"), "{map}");
}

#[test]
fn an_ignored_file_of_a_hidden_folder_counts_only_when_an_analysed_scene_reaches_it() {
    let shell = "[project]\nignore = [\".claude\"]\n[rules.shell-check]\nfiles = [\"**/*.sh\"]\n";
    let files = [("app.plm", PLAIN), (".claude/verify.sh", "#!/bin/sh\n")];
    let found = told(&Project::new("hidden-script", shell, &files).map());
    assert!(found.contains("the project has no .sh file") && !found.contains("Fix:"), "{found}");
    let shown = shell.replace(".claude", "tools");
    let files = [("app.plm", PLAIN), ("tools/verify.sh", "#!/bin/sh\n")];
    let found = told(&Project::new("shown-script", &shown, &files).map());
    assert!(line_with(&found, "shell-check").contains("`ignore` leaves out all 1 file"), "{found}");
    let reached = "[project]\nignore = [\".tools\"]\n[rules.whitespace]\nfiles = [\".tools/*.plm\"]\n";
    let scene = SCENE.replace("part/", ".tools/");
    let files = [("app.plm", scene.as_str()), (".tools/a.plm", PART)];
    let found = told(&Project::new("hidden-read", reached, &files).map());
    assert!(line_with(&found, "rule `whitespace`").contains("leaves out all 1 file"), "{found}");
}

#[test]
fn a_comment_keeps_the_remark_that_ignore_takes_every_file_of_a_rule() {
    let configuration =
        "[project]\n# generated\nignore = [\"**/*.luau\"]\n[rules.luau-global]\nfiles = [\"**/*.luau\"]\n";
    let files = [("app.plm", PLAIN), ("a.luau", "local a = 1\n")];
    let found = told(&Project::new("kept-all", configuration, &files).map());
    assert!(!found.contains("leaves out all") && found.contains("1 kept on purpose"), "{found}");
    let bare = configuration.replace("# generated\n", "");
    let found = told(&Project::new("bare-all", &bare, &files).map());
    assert!(line_with(&found, "leaves out all").contains(&at(2)), "{found}");
}

#[test]
fn an_absent_extension_is_seen_at_the_end_of_any_pattern() {
    let configuration = |end: &str| format!("[rules.captured-name]\nfiles = [\"*.plm\", \"src/**/*.{end}\"]\n");
    let files = [("app.plm", PLAIN), ("lib/a.kt", "")];
    let found = told(&Project::new("deep-lua", &configuration("lua"), &files).map());
    assert!(line_with(&found, "`.lua`").contains(&at(2)), "{found}");
    let found = told(&Project::new("deep-kt", &configuration("kt"), &files).map());
    assert_eq!(found.lines().count(), 1, "{found}");
}

#[test]
fn a_path_that_starts_with_a_variable_names_no_file() {
    let configuration = |message: &str| {
        format!(
            "[rules.colors]\nkind = \"forbidden-pattern\"\nfiles = [\"*.plm\"]\noptions = {{ pattern = 'x', message = '{message}' }}\n"
        )
    };
    let message = "$HOME/a.plm ${X}/a.plm $DIR.plm";
    let found = told(&Project::new("variable", &configuration(message), &[("app.plm", PLAIN)]).map());
    assert_eq!(found.lines().count(), 1, "{found}");
    let found = told(&Project::new("no-variable", &configuration("HOME/a.plm"), &[("app.plm", PLAIN)]).map());
    assert!(found.contains("HOME/a.plm"), "{found}");
}

#[test]
fn a_noted_rule_that_is_there_or_belongs_to_the_program_is_never_said_gone() {
    let configuration = "[rules.whitespace]\nfiles = [\"*.plm\"]\n";
    let entry = |rule: &str| format!("[[entry]]\nrule = \"{rule}\"\nfile = \"app.plm\"\nline = \"x\"\ncount = 2\n");
    let baseline = ["whitespace", "exception", "baseline", "old-rule"].map(entry).concat();
    let files = [("app.plm", PLAIN), (".pleamar-lint/baseline.toml", baseline.as_str())];
    let found = told(&Project::new("still-there", configuration, &files).map());
    for rule in ["whitespace", "exception", "baseline"] {
        let line = line_with(&found, &format!("rule `{rule}`"));
        assert!(line.contains("2 faults noted") && !line.contains("no longer"), "{found}");
    }
    assert!(line_with(&found, "rule `old-rule`").contains("no longer in the configuration"), "{found}");
}

/// What is told when the only files that answer to `patterns` are ignored ones of a hidden folder.
fn told_of_hidden_scripts(name: &str, patterns: &str, comment: &str) -> String {
    told_of_hidden_scripts_under(name, patterns, comment, "")
}

/// The same, with `options` written after the patterns of the rule.
fn told_of_hidden_scripts_under(name: &str, patterns: &str, comment: &str, options: &str) -> String {
    let configuration =
        format!("[project]\n{comment}ignore = [\".claude\"]\n[rules.shell-check]\nfiles = [{patterns}]\n{options}");
    let files = [("app.plm", PLAIN), (".claude/a.sh", "#!/bin/sh\n"), (".claude/b.sh", "#!/bin/sh\n")];
    told(&Project::new(name, &configuration, &files).map())
}

#[test]
fn a_pattern_answered_only_by_hidden_ignored_files_is_told_as_ignored() {
    let found = told_of_hidden_scripts("hidden-named", "\".claude/*.sh\"", "");
    let line = line_with(&found, "shell-check");
    assert!(line.contains(&at(2)) && line.contains("`ignore` leaves out all 2 files"), "{found}");
    assert!(!found.contains("matches no file"), "{found}");
}

#[test]
fn a_starting_pattern_beside_another_one_is_told_as_ignored() {
    let found = told_of_hidden_scripts("hidden-beside", "\"**/*.sh\", \"bin/*\"", "");
    let line = line_with(&found, "shell-check");
    assert!(line.contains(&at(2)) && line.contains("`ignore` leaves out all 2 files"), "{found}");
    assert!(!found.contains("matches no file"), "{found}");
}

#[test]
fn a_comment_keeps_the_remark_about_hidden_ignored_files() {
    let found = told_of_hidden_scripts("hidden-kept", "\".claude/*.sh\"", "# tools\n");
    assert!(!found.contains("shell-check") && found.contains("1 kept on purpose"), "{found}");
}

#[test]
fn starting_patterns_answered_only_by_hidden_ignored_files_are_only_noted() {
    let found = told_of_hidden_scripts("hidden-starting", "\"**/*.sh\"", "");
    assert!(found.contains("the project has no .sh file") && !found.contains("Fix:"), "{found}");
}

#[test]
fn a_pattern_that_nothing_answers_is_told_even_with_ignored_files() {
    let found = told_of_hidden_scripts("hidden-nothing", "\".claude/*.py\"", "");
    assert!(line_with(&found, "shell-check").contains("matches no file"), "{found}");
}

#[test]
fn hidden_ignored_files_that_exclude_takes_away_are_told_as_excluded() {
    let exclude = "exclude = [\".claude/*.sh\"]\n";
    let found = told_of_hidden_scripts_under("hidden-excluded", "\".claude/*.sh\"", "", exclude);
    let line = line_with(&found, "shell-check");
    assert!(
        line.contains(&at(5)) && line.contains("`exclude` of rule `shell-check` takes away all its 2 files"),
        "{found}"
    );
    assert!(!found.contains("matches no file"), "{found}");
}

#[test]
fn the_kinds_that_no_rule_has_are_told_apart_from_the_remarks() {
    let configuration = "[rules.own]\nkind = \"nesting-depth\"\nfiles = [\"*.plm\"]\n\
        [rules.whitespace]\nenabled = false\nfiles = [\"*.plm\"]\n";
    let project = Project::new("unnamed-kinds", configuration, &[("app.plm", PLAIN)]);
    let map = project.map();
    let said = line_with(&map, "kinds of rules that .pleamar-lint/config.toml does not name");
    assert!(said.contains("`missing-permission`, ") && said.contains("`accessible-control`, "), "{said}");
    // Named by `kind`, or turned off on purpose.
    assert!(!said.contains("nesting-depth") && !said.contains("whitespace"), "{said}");
    let json = project.run(&["--structure", "--format", "json"]);
    assert!(json.contains("\"unnamed_kinds\":[\"abbreviation\",\"accessible-control\","), "{json}");
    let without = Project::new("unnamed-kinds-none", "", &[("app.plm", PLAIN)]).map();
    assert!(!without.contains("kinds of rules that"), "{without}");
}
