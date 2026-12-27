//! Levels of seriousness: the default of each rule, the `level` setting, and the output sorted by level.

mod common;
#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::LineFinding;
use pleamar_lint::model::level::Level;
use pleamar_lint::model::rule::Rule;
use pleamar_lint::model::rules::kind_names;
use repository::Project;
use std::collections::BTreeSet;

/// Every kind of rule with the options it requires, under its own name.
const EVERY_KIND: &str = r#"
[rules.abbreviation]
files = ["*"]
options = { declaration = '(a)', message = "m" }
[rules.body-shape-property]
files = ["*"]
[rules.captured-name]
files = ["*"]
[rules.comment-language]
files = ["*"]
options = { comment = "//" }
[rules.declared-names]
files = ["*"]
references = ["r"]
options = { uses = '(a)', declarations = '(a)', message = "m" }
[rules.duplicate]
files = ["*"]
options = { pattern = 'a', message = "m" }
[rules.forbidden-pattern]
files = ["*"]
options = { pattern = 'a', message = "m" }
[rules.function-length]
files = ["*"]
[rules.header-comment]
files = ["*"]
options = { declaration = 'a', comment = "//", message = "m" }
[rules.injected-command]
files = ["*"]
[rules.literal-outside-let]
files = ["*"]
[rules.luau-global]
files = ["*"]
[rules.luau-types]
files = ["*"]
options = { scene = "menu.plm" }
[rules.name-style]
files = ["*"]
options = { declaration = '(a)', style = "camelCase", message = "m" }
[rules.nesting-depth]
files = ["*"]
[rules.same-value]
files = ["*"]
options = { values = [{ file = "a", pattern = '(a)' }, { file = "b", pattern = '(b)' }], message = "m" }
[rules.scene-check]
files = ["*"]
[rules.shell-check]
files = ["*"]
[rules.similar-code]
files = ["*"]
[rules.undeclared-write]
files = ["*"]
[rules.unused-name]
files = ["*"]
[rules.unused-permission]
files = ["*"]
[rules.missing-permission]
files = ["*"]
[rules.refused-argument]
files = ["*"]
[rules.unknown-name]
files = ["*"]
[rules.accessible-control]
files = ["*"]
[rules.missing-keyboard]
files = ["*"]
[rules.idle-property]
files = ["*"]
[rules.unguarded-control]
files = ["*"]
[rules.unsafe-script]
files = ["*"]
[rules.unsent-event]
files = ["*"]
[rules.file-dependency]
files = ["*"]
[rules.layer-call]
files = ["*"]
[rules.redrawn-motion]
files = ["*"]
[rules.redrawn-shape]
files = ["*"]
[rules.suspicious-code]
files = ["*"]
[rules.whitespace]
files = ["*"]
[rules.written-secret]
files = ["*"]
"#;

#[test]
fn levels_go_from_critical_to_low() {
    assert!(Level::Critical < Level::High && Level::High < Level::Medium && Level::Medium < Level::Low);
    let names: Vec<&str> =
        [Level::Critical, Level::High, Level::Medium, Level::Low].iter().map(|one| one.name()).collect();
    assert_eq!(names, ["critical", "high", "medium", "low"]);
}

#[test]
fn a_rule_without_its_own_level_is_medium() {
    struct Own;
    impl Rule for Own {
        fn check(&self, _: &str) -> Vec<LineFinding> {
            Vec::new()
        }
    }
    assert_eq!(Own.level(), Level::Medium);
}

#[test]
fn each_kind_of_the_program_has_its_default_level() {
    let configuration = Configuration::parse(EVERY_KIND).unwrap();
    assert_eq!(configuration.names().into_iter().collect::<BTreeSet<_>>(), kind_names(), "a kind is missing here");
    let expected: [(Level, &[&str]); 4] = [
        (Level::Critical, &["injected-command", "undeclared-write", "unsafe-script", "unsent-event", "written-secret"]),
        (
            Level::High,
            &[
                "body-shape-property",
                "captured-name",
                "declared-names",
                "luau-global",
                "luau-types",
                "scene-check",
                "shell-check",
                "suspicious-code",
                "unguarded-control",
            ],
        ),
        (
            Level::Medium,
            &[
                "accessible-control",
                "duplicate",
                "file-dependency",
                "forbidden-pattern",
                "function-length",
                "idle-property",
                "layer-call",
                "literal-outside-let",
                "missing-keyboard",
                "missing-permission",
                "nesting-depth",
                "redrawn-motion",
                "redrawn-shape",
                "refused-argument",
                "same-value",
                "similar-code",
                "unknown-name",
                "unused-name",
                "unused-permission",
            ],
        ),
        (Level::Low, &["abbreviation", "comment-language", "header-comment", "name-style", "whitespace"]),
    ];
    assert_eq!(expected.iter().map(|(_, names)| names.len()).sum::<usize>(), configuration.names().len());
    for (level, names) in expected {
        for name in names {
            assert_eq!(configuration.levels().of(name), level, "{name}");
        }
    }
}

#[test]
fn level_setting_replaces_the_default() {
    let text = "[rules.whitespace]\nlevel = \"high\"\nfiles = [\"*\"]\n";
    assert_eq!(Configuration::parse(text).unwrap().levels().of("whitespace"), Level::High);
}

#[test]
fn unknown_level_is_a_configuration_error_with_its_line() {
    let project = Project::new(
        "level-unknown",
        &[(".pleamar-lint/config.toml", "[rules.whitespace]\nfiles = [\"*\"]\nlevel = \"urgent\"\n")],
    );
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("config.toml:3: unknown variant `urgent`"), "{shown}");
    assert!(shown.contains("expected one of `critical`, `high`, `medium`, `low`"), "{shown}");
}

const THREE_LEVELS: &str = "[rules.whitespace]\nfiles = [\"**/*.sh\"]\n\
    [rules.forbidden-pattern]\nfiles = [\"**/*.sh\"]\noptions = { pattern = 'TODO', message = \"todo\" }\n\
    [rules.urgent]\nkind = \"forbidden-pattern\"\nlevel = \"critical\"\nfiles = [\"**/*.sh\"]\n\
    options = { pattern = 'BOOM', message = \"boom\" }\n";

#[test]
fn findings_are_under_the_title_of_their_level_then_by_file_and_line() {
    let project = Project::new(
        "level-sorted",
        &[(".pleamar-lint/config.toml", THREE_LEVELS), ("a.sh", "echo TODO \nBOOM\n"), ("b.sh", "BOOM\nTODO\n")],
    );
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert_eq!(
        shown,
        "critical:\na.sh:2: urgent: boom: `BOOM`\nb.sh:1: urgent: boom: `BOOM`\n\
         medium:\na.sh:1: forbidden-pattern: todo: `TODO`\nb.sh:2: forbidden-pattern: todo: `TODO`\n\
         low:\na.sh:1: whitespace: trailing space: remove it\n\
         pleamar-lint: 5 findings (2 critical, 2 medium, 1 low; 3 rules)\n"
    );
}

#[test]
fn the_faults_of_the_linter_itself_are_medium() {
    let project = Project::new(
        "level-own",
        &[
            (".pleamar-lint/config.toml", "[rules.whitespace]\nfiles = [\"*.sh\"]\n"),
            ("a.sh", "echo # pleamar-lint: allow whitespace -- nothing\n"),
            (
                ".pleamar-lint/baseline.toml",
                "[[entry]]\nrule = \"whitespace\"\nfile = \"a.sh\"\nline = \"gone\"\ncount = 1\n",
            ),
        ],
    );
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.starts_with("medium:\n.pleamar-lint/baseline.toml:1: baseline: stale entry"), "{shown}");
    assert!(shown.contains("\na.sh:1: exception: "), "{shown}");
    assert!(shown.ends_with("pleamar-lint: 2 findings (2 medium; 1 rule)\n"), "{shown}");
}

#[test]
fn low_findings_fail_the_run_and_the_baselined_ones_are_still_counted() {
    let project = Project::new(
        "level-baseline",
        &[(".pleamar-lint/config.toml", "[rules.whitespace]\nfiles = [\"*.sh\"]\n"), ("a.sh", "old \n")],
    );
    project.run(&["--all", "--write-baseline"]);
    let baseline = std::fs::read_to_string(project.0.join(".pleamar-lint/baseline.toml")).unwrap();
    assert!(!baseline.contains("level") && !baseline.contains("low"), "{baseline}");
    project.write("b.sh", "new \n");
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert_eq!(
        shown,
        "low:\nb.sh:1: whitespace: trailing space: remove it\npleamar-lint: 1 finding (1 low; 1 rule, 1 baselined)\n"
    );
}
