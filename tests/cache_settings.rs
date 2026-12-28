//! Each setting of a rule is part of what its kept results depend on: changed alone, the output is that of a run
//! without the cache, and only the files of that rule are judged again.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::core::fingerprint::fingerprint;
use repository::Project;
use std::fs;
use std::path::Path;

const CONFIG: &str = ".pleamar-lint/config.toml";

/// Two rules that look for a word, and two that share a kind but not their reference file.
const SETTINGS: &str = r#"
[rules.words]
kind = "forbidden-pattern"
files = ["*.sh"]
options = { pattern = 'bad', message = "a word" }

[rules.others]
kind = "forbidden-pattern"
files = ["*.plm"]
options = { pattern = 'wrong', message = "another" }

[rules.first]
kind = "declared-names"
files = ["*.luau"]
references = ["one.txt"]
options = { uses = 'a\((\w+)\)', declarations = 'key (\w+)', message = "first" }

[rules.second]
kind = "declared-names"
files = ["*.luau"]
references = ["two.txt"]
options = { uses = 'b\((\w+)\)', declarations = 'key (\w+)', message = "second" }
"#;

const FILES: [(&str, &str); 6] = [
    ("a.sh", "bad\n# pleamar-lint: allow others -- this rule does not read shell scripts\nother\n"),
    ("b.sh", "bad\n"),
    ("s.plm", "scene S {\n    text { text: \"wrong\" }\n}\n"),
    ("x.luau", "a(here) b(there)\n"),
    ("one.txt", "key here\n"),
    ("two.txt", "key there\n"),
];

fn project(name: &str) -> Project {
    let files: Vec<(&str, &str)> = [(CONFIG, SETTINGS)].into_iter().chain(FILES).collect();
    Project::new(name, &files)
}

/// The output of a run that uses the cache, the same as without it.
fn run(project: &Project, changed: &str) -> (i32, String) {
    let found = project.run(&["--all"]);
    assert_eq!(found, project.run_with(&[("LINT_CACHE", Path::new("0"))], &["--all"]), "{changed}");
    found
}

/// Runs `project` with `settings`, then with each change of `changes` alone, then with `settings` again. What is
/// applied outside the kept results (`report`, `level`, `enabled`, `ignore`) shows here whatever their key holds: that
/// the key of a rule holds the first three is checked beside it, in `configuration.rs`.
fn each_change_is_seen(project: &Project, settings: &str, changes: &[(&str, &str)]) {
    let before = run(project, "nothing changed");
    for (old, new) in changes {
        assert_eq!(settings.matches(old).count(), 1, "{old}");
        project.write(CONFIG, &settings.replace(old, new));
        let after = run(project, new);
        assert!(after != before && after.0 < 2, "{old} -> {new}: the output shows the change: {after:?}");
        project.write(CONFIG, settings);
        assert_eq!(run(project, old), before, "{new} -> {old}");
    }
}

#[test]
fn each_setting_changed_alone_gives_the_output_of_a_new_run() {
    let words = "[rules.words]\nkind = \"forbidden-pattern\"\n";
    let of_words = |more: &str| format!("{words}{more}\n");
    // Taken away, the rule that a comment of `a.sh` names is an unknown one there, in a file it never read.
    let (_, after) = SETTINGS.split_once("[rules.others]").unwrap();
    let others = format!("[rules.others]{}", after.split_once("[rules.first]").unwrap().0);
    each_change_is_seen(
        &project("settings-each"),
        SETTINGS,
        &[
            (words, "[rules.words]\nkind = \"duplicate\"\n"),
            ("pattern = 'bad'", "pattern = 'other'"),
            ("message = \"a word\"", "message = \"the word\""),
            ("files = [\"*.sh\"]", "files = [\"a.sh\"]"),
            (words, &of_words("exclude = [\"b.sh\"]")),
            (words, &of_words("enabled = false")),
            (words, &of_words("report = true")),
            (words, &of_words("level = \"low\"")),
            (words, &format!("[project]\nignore = [\"b.sh\"]\n\n{words}")),
            (words, &format!("[rules.whitespace]\nfiles = [\"*\"]\n\n{words}")),
            (&others, ""),
        ],
    );
}

#[test]
fn references_exchanged_between_two_rules_are_seen() {
    let project = project("settings-references");
    let before = run(&project, "nothing changed");
    assert!(!before.1.contains("x.luau"), "{before:?}");
    let exchanged = SETTINGS.replace("one.txt", "three.txt").replace("two.txt", "one.txt").replace("three", "two");
    project.write(CONFIG, &exchanged);
    let after = run(&project, "references exchanged");
    assert!(after.1.contains("x.luau:1: first") && after.1.contains("x.luau:1: second"), "{after:?}");
}

#[test]
fn an_order_of_the_layers_is_seen() {
    let settings = "[rules.layer-call]\nfiles = [\"**/*.plm\"]\n\n[[rules.layer-call.options.orders]]\nfolder = \"v\"\n\
                    stages = [\"high\", \"low\"]\n";
    let project = Project::new(
        "settings-order",
        &[
            (CONFIG, settings),
            ("v/high/card.plm", "library Cards {\n    component Card() {\n    }\n}\n"),
            ("v/low/row.plm", "library Rows {\n    component Row() {\n        Card()\n    }\n}\n"),
            ("s.plm", "import \"v/high/card.plm\"\nimport \"v/low/row.plm\"\nscene S {\n    Row()\n}\n"),
        ],
    );
    each_change_is_seen(&project, settings, &[("\"high\", \"low\"", "\"low\", \"high\"")]);
}

#[test]
fn the_place_of_an_installed_folder_is_seen() {
    let settings = "[rules.file-dependency]\nfiles = [\"**/*.plm\"]\n";
    let scene = "scene S {\n  image i = file \"img/a.png\"\n}\n";
    let files = [(CONFIG, settings), ("widgets/s.plm", scene), ("shell/img/a.png", ""), ("other/b", "")];
    let project = Project::new("settings-installed", &files);
    let installed = |to: &str| format!("[[project.installed]]\nfrom = \"widgets\"\nto = \"{to}\"\n\n[rules");
    each_change_is_seen(&project, settings, &[("[rules", &installed("shell"))]);
    let elsewhere = settings.replace("[rules", &installed("other"));
    project.write(CONFIG, &elsewhere);
    each_change_is_seen(&project, &elsewhere, &[("\"other\"", "\"shell\"")]);
}

/// Writes `kept` in place of the message in each kept result: shown, it proves that no rule ran.
fn mark(project: &Project) {
    for entry in fs::read_dir(project.0.join(".git/pleamar-lint/clean")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        let body = text.split_once('\n').unwrap().1.replace("a word", "kept").replace("another", "kept");
        fs::write(path, format!("{}\n{body}", fingerprint(body.as_bytes()))).unwrap();
    }
}

/// The files whose kept result is shown.
fn served(project: &Project) -> Vec<String> {
    let (_, shown) = project.run(&["--all"]);
    let lines = shown.lines().filter(|line| line.contains("kept"));
    lines.map(|line| line.split(':').next().unwrap().to_owned()).collect()
}

#[test]
fn only_the_files_of_a_changed_rule_are_judged_again() {
    let project = project("settings-only");
    project.run(&["--all"]);
    mark(&project);
    assert_eq!(served(&project), ["a.sh", "b.sh", "s.plm"]);

    // A comment, and the same settings written otherwise.
    project
        .write(CONFIG, &format!("# why\n{}", SETTINGS.replace("files = [\"*.sh\"]", "files = [\n  '*.sh', # all\n]")));
    assert_eq!(served(&project), ["a.sh", "b.sh", "s.plm"]);

    project.write(CONFIG, &SETTINGS.replace("pattern = 'bad'", "pattern = 'ba.'"));
    assert_eq!(served(&project), ["s.plm"]);

    // `a.sh` alone is written again.
    project.write(CONFIG, SETTINGS);
    project.write("a.sh", "bad\nbad\n");
    assert_eq!(served(&project), ["b.sh", "s.plm"]);
}
