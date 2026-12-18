//! Each rule through the whole file check (rules, then exceptions): a faulty case found at its
//! exact line, a correct case silent, and an exception with its reason silent.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rule::Source;
use pleamar_lint::model::rules::{ActiveRule, Context, active_rules, check_file, check_together};

const NAMES: [&str; 3] = ["whitespace", "literal-outside-let", "luau-global"];

const CONFIGURATION: &str = r#"
[rules.whitespace]
files = ["**/*.plm", "**/*.luau", "**/*.sh"]

[rules.literal-outside-let]
files = ["src/**/*.plm"]
options = { allowed = ["0", "1", "2", "0.5"] }

[rules.luau-global]
files = ["src/**/*.luau", "menu.luau"]
"#;

fn rules() -> Vec<ActiveRule> {
    active_rules(&Configuration::parse(CONFIGURATION).unwrap())
}

/// `(line, rule)` of every finding of `text` read as the file `path`.
fn found(path: &str, text: &str) -> Vec<(usize, &'static str)> {
    let mut findings: Vec<Finding> = check_file(path, text, &rules(), Context { known_rules: &NAMES, references: &[] });
    findings.sort();
    findings.into_iter().map(|finding| (finding.line, finding.rule)).collect()
}

#[test]
fn whitespace_faulty_is_found() {
    assert_eq!(found("bin/run.sh", "echo a\n\techo b\necho c \n"), [(2, "whitespace"), (3, "whitespace")]);
}

#[test]
fn whitespace_correct_is_silent() {
    assert_eq!(found("bin/run.sh", "echo a\n    echo b\n"), []);
}

#[test]
fn whitespace_exception_is_silent() {
    let text = "# pleamar-lint: allow whitespace -- heredoc needs a tab\n\techo b\n";
    assert_eq!(found("bin/run.sh", text), []);
}

#[test]
fn literal_outside_let_faulty_is_found() {
    let text = "let gap = 8\nbox {\n    width: 12\n    height: 50%\n}\n";
    assert_eq!(found("src/View/a.plm", text), [(3, "literal-outside-let"), (4, "literal-outside-let")]);
}

#[test]
fn literal_outside_let_correct_is_silent() {
    let text = "let gap = 8\nspring soft = 300, 20\nbox {\n    width: gap * 2\n    duration: 250ms\n    text: \"42\" // 42\n}\n";
    assert_eq!(found("src/View/a.plm", text), []);
}

#[test]
fn literal_outside_let_exception_is_silent() {
    let text =
        "grid {\n    columns: 8  // pleamar-lint: allow literal-outside-let -- the language wants a literal\n}\n";
    assert_eq!(found("src/View/a.plm", text), []);
}

#[test]
fn luau_global_faulty_is_found() {
    let text = "local a = 1\ncount = 2\nfunction run()\nend\n_G.x = 1\n";
    assert_eq!(found("src/Core/a.luau", text), [(2, "luau-global"), (3, "luau-global"), (5, "luau-global")]);
}

#[test]
fn luau_global_correct_is_silent() {
    let text = "local count = 2\nlocal function run()\n    inner = 1\nend\n-- total = 3\n";
    assert_eq!(found("menu.luau", text), []);
}

#[test]
fn luau_global_exception_is_silent() {
    let text = "-- pleamar-lint: allow luau-global -- engine entry point\nfunction on_start()\nend\n";
    assert_eq!(found("menu.luau", text), []);
}

#[test]
fn exception_without_reason_or_with_unknown_rule_is_a_finding() {
    let text = "-- pleamar-lint: allow luau-global\nfunction on_start()\nend\nlocal a = 1 -- pleamar-lint: allow tabs -- why\n";
    assert_eq!(found("menu.luau", text), [(1, "exception"), (2, "luau-global"), (4, "exception")]);
}

#[test]
fn rule_reads_only_its_files() {
    assert_eq!(found("tests/a.plm", "box { width: 12 }\n"), []);
    assert_eq!(found("README.md", "\tx\n"), []);
}

/// `(line, rule)` of the findings of an extension-less script read by `whitespace`.
fn found_in_script(text: &str) -> Vec<(usize, &'static str)> {
    let configuration = Configuration::parse("[rules.whitespace]\nfiles = [\"bin/*\"]\n").unwrap();
    check_file(
        "bin/run",
        text,
        &active_rules(&configuration),
        Context { known_rules: &["whitespace"], references: &[] },
    )
    .into_iter()
    .map(|finding| (finding.line, finding.rule))
    .collect()
}

#[test]
fn shebang_script_exception_is_silent() {
    let text = "#!/bin/sh\n# pleamar-lint: allow whitespace -- alignment\n\techo a\n";
    assert_eq!(found_in_script(text), []);
}

#[test]
fn script_without_shebang_has_no_exception() {
    let text = "true\n# pleamar-lint: allow whitespace -- alignment\n\techo a\n";
    assert_eq!(found_in_script(text), [(3, "whitespace")]);
}

/// Rules of each generic kind, under free names, as a project declares them.
const GENERIC: &str = r#"
[rules.colors]
kind = "forbidden-pattern"
files = ["**/*.plm"]
exclude = ["src/Tokens.plm"]
options = { pattern = '#[0-9a-fA-F]{3,8}\b', comment = "//", message = "color outside the tokens" }

[rules.springs]
kind = "declared-names"
files = ["src/**/*.plm"]
exclude = ["src/Motion.plm"]
references = ["src/Motion.plm"]
options = { uses = '~([a-z_]+)', declarations = '\bspring +([a-z_]+) +=', comment = "//", message = "unknown spring" }

[rules.local-function]
kind = "duplicate"
files = ["src/**/*.luau"]
options = { pattern = '^local function ([A-Za-z_][A-Za-z0-9_]*)', comment = "--", message = "local function copied" }

[rules.component-header]
kind = "header-comment"
files = ["src/**/*.plm"]
options = { declaration = '^\s*component ', comment = '^\s*// ', message = "component without a comment" }
"#;

const MOTION: &str = "spring glide = 300, 30\n";

/// `(line, rule)` of the findings of one file read by the generic rules, `src/Motion.plm` as reference.
fn generic_found(path: &str, text: &str) -> Vec<(usize, &'static str)> {
    let configuration = Configuration::parse(GENERIC).unwrap();
    let references = [Source { path: "src/Motion.plm", text: MOTION }];
    let context = Context { known_rules: &configuration.names(), references: &references };
    let mut findings = check_file(path, text, &active_rules(&configuration), context);
    findings.sort();
    findings.into_iter().map(|finding| (finding.line, finding.rule)).collect()
}

/// `(path, line)` of the findings of `local-function` on files read together.
fn duplicates(files: &[(&'static str, &'static str)]) -> Vec<(String, usize)> {
    let configuration = Configuration::parse(GENERIC).unwrap();
    let rule = active_rules(&configuration).into_iter().find(|rule| rule.name() == "local-function").unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(&rule, &sources, &configuration.names());
    findings.sort();
    findings.into_iter().map(|finding| (finding.path, finding.line)).collect()
}

#[test]
fn forbidden_pattern_faulty_is_found() {
    assert_eq!(generic_found("src/Page.plm", "// Page.\ncomponent P() { color: #ff0000 }\n"), [(2, "colors")]);
}

#[test]
fn forbidden_pattern_correct_is_silent() {
    assert_eq!(generic_found("src/Page.plm", "// #ff0000 is red\nbox { color: line }\n"), []);
    assert_eq!(generic_found("src/Tokens.plm", "let red = #ff0000\n"), []);
}

#[test]
fn forbidden_pattern_exception_is_silent() {
    let text = "box { color: #ff0000 }   // pleamar-lint: allow colors -- brand color, fixed\n";
    assert_eq!(generic_found("src/Page.plm", text), []);
}

#[test]
fn declared_names_faulty_is_found() {
    assert_eq!(generic_found("src/Page.plm", "prop a = 0 ~glide\nprop b = 0 ~calm\n"), [(2, "springs")]);
}

#[test]
fn declared_names_correct_is_silent() {
    assert_eq!(generic_found("src/Page.plm", "prop a = 0 ~glide // ~calm\n"), []);
}

#[test]
fn declared_names_exception_is_silent() {
    let text = "// pleamar-lint: allow springs -- engine spring, not in the theme\nprop b = 0 ~calm\n";
    assert_eq!(generic_found("src/Page.plm", text), []);
}

#[test]
fn header_comment_faulty_is_found() {
    assert_eq!(generic_found("src/Button.plm", "box {}\ncomponent Button() {}\n"), [(2, "component-header")]);
}

#[test]
fn header_comment_correct_is_silent() {
    assert_eq!(generic_found("src/Button.plm", "// Button of a row.\ncomponent Button() {}\n"), []);
}

#[test]
fn header_comment_exception_is_silent() {
    let text = "component Button() {}   // pleamar-lint: allow component-header -- described by its file\n";
    assert_eq!(generic_found("src/Button.plm", text), []);
}

#[test]
fn duplicate_faulty_is_found() {
    let found = duplicates(&[
        ("src/a.luau", "local function quality() end\n"),
        ("src/b.luau", "\nlocal function quality() end\n"),
    ]);
    assert_eq!(found, [("src/a.luau".to_owned(), 1), ("src/b.luau".to_owned(), 2)]);
}

#[test]
fn duplicate_correct_is_silent() {
    assert_eq!(
        duplicates(&[("src/a.luau", "local function one() end\n"), ("src/b.luau", "local function two() end\n")]),
        []
    );
}

#[test]
fn duplicate_exception_is_silent() {
    let found = duplicates(&[
        ("src/a.luau", "local function quality() end -- pleamar-lint: allow local-function -- two engines\n"),
        ("src/b.luau", "local function quality() end\n"),
    ]);
    assert_eq!(found, [("src/b.luau".to_owned(), 1)]);
}

#[test]
fn rules_of_one_kind_under_two_names() {
    let text = "[rules.red]\nkind = \"forbidden-pattern\"\nfiles = [\"*.plm\"]\noptions = { pattern = 'red', message = \"no red\" }\n\
                [rules.blue]\nkind = \"forbidden-pattern\"\nfiles = [\"*.plm\"]\noptions = { pattern = 'blue', message = \"no blue\" }\n";
    let configuration = Configuration::parse(text).unwrap();
    let context = Context { known_rules: &configuration.names(), references: &[] };
    let findings = check_file("a.plm", "red\nblue\n", &active_rules(&configuration), context);
    let mut found: Vec<(usize, &str, String)> =
        findings.into_iter().map(|finding| (finding.line, finding.rule, finding.message)).collect();
    found.sort();
    assert_eq!(found, [(1, "red", "no red: `red`".to_owned()), (2, "blue", "no blue: `blue`".to_owned())]);
}

const SAME_VALUE: &str = r#"
[rules.bar-height]
kind = "same-value"
files = ["src/Surfaces.plm", "menu.plm"]
[rules.bar-height.options]
message = "bar height differs"
values = [
    { file = "src/Surfaces.plm", pattern = 'let BAR_H += *([0-9.]+)' },
    { file = "menu.plm", pattern = '^\s*reserve: *([0-9.]+)' },
]
"#;

/// `(path, line)` of the findings of `bar-height`: `src/Surfaces.plm` declares 40, `menu` is `menu.plm`.
fn same_values(menu: &'static str) -> Vec<(String, usize)> {
    let configuration = Configuration::parse(SAME_VALUE).unwrap();
    let rule = active_rules(&configuration).into_iter().next().unwrap();
    let sources =
        [Source { path: "menu.plm", text: menu }, Source { path: "src/Surfaces.plm", text: "let BAR_H = 40\n" }];
    let mut findings = check_together(&rule, &sources, &configuration.names());
    findings.sort();
    findings.into_iter().map(|finding| (finding.path, finding.line)).collect()
}

#[test]
fn same_value_faulty_is_found() {
    assert_eq!(same_values("bar {\n  reserve: 42\n}\n"), [("menu.plm".to_owned(), 2)]);
}

#[test]
fn same_value_correct_is_silent() {
    assert_eq!(same_values("bar {\n  reserve: 40   // reserve: 42 in a comment is ignored\n}\n"), []);
}

#[test]
fn same_value_exception_is_silent() {
    assert_eq!(same_values("  reserve: 42   // pleamar-lint: allow bar-height -- the bar overlaps here\n"), []);
}

const QUALITY: &str = r#"
[rules.similar-block]
kind = "similar-code"
files = ["src/**/*.luau"]
options = { minimum_lines = 4, minimum_tokens = 10, comment = "--", message = "block copied" }

[rules.comment-english]
kind = "comment-language"
files = ["src/**/*.luau"]
options = { comment = "--", words = ["bouton"] }
"#;

const BLOCK: &str = "local function area(width, height)\n    local total = width * height\n    if total > 100 then\n        total = 100\n    end\n    return total\nend\n";
const BLOCK_RENAMED: &str = "local function surface(wide, tall)\n    local sum = wide * tall\n    if sum > 7 then\n        sum = 9\n    end\n    return sum\nend\n";

/// `(path, line, message)` of `similar-block` on files read together.
fn similar(files: &[(&str, &str)]) -> Vec<(String, usize, String)> {
    let configuration = Configuration::parse(QUALITY).unwrap();
    let rule = active_rules(&configuration).into_iter().find(|rule| rule.name() == "similar-block").unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(&rule, &sources, &configuration.names());
    findings.sort();
    findings.into_iter().map(|finding| (finding.path, finding.line, finding.message)).collect()
}

fn english(text: &str) -> Vec<(usize, &'static str)> {
    let configuration = Configuration::parse(QUALITY).unwrap();
    let rules: Vec<ActiveRule> =
        active_rules(&configuration).into_iter().filter(|rule| rule.name() == "comment-english").collect();
    let mut findings =
        check_file("src/a.luau", text, &rules, Context { known_rules: &configuration.names(), references: &[] });
    findings.sort();
    findings.into_iter().map(|finding| (finding.line, finding.rule)).collect()
}

#[test]
fn similar_code_faulty_is_found() {
    let found = similar(&[("src/a.luau", BLOCK), ("src/b.luau", BLOCK_RENAMED)]);
    assert_eq!(
        found,
        [
            ("src/a.luau".to_owned(), 1, "block copied: same shape as src/b.luau:1-7".to_owned()),
            ("src/b.luau".to_owned(), 1, "block copied: same shape as src/a.luau:1-7".to_owned()),
        ]
    );
}

#[test]
fn similar_code_correct_is_silent() {
    let other = "local function run()\n    for index = 1, 3 do\n        print(index)\n    end\n    while ready() do\n        wait()\n    end\nend\n";
    assert_eq!(similar(&[("src/a.luau", BLOCK), ("src/b.luau", other)]), []);
}

#[test]
fn similar_code_exception_is_silent() {
    let allowed = format!("-- pleamar-lint: allow similar-block -- two engines\n{BLOCK_RENAMED}");
    let found = similar(&[("src/a.luau", BLOCK), ("src/b.luau", &allowed)]);
    assert_eq!(found, [("src/a.luau".to_owned(), 1, "block copied: same shape as src/b.luau:2-8".to_owned())]);
}

#[test]
fn comment_language_faulty_is_found() {
    assert_eq!(
        english("local a = 1\n-- Le bouton des réglages\n-- Der Knopf ist hier\n"),
        [(2, "comment-english"), (3, "comment-english")]
    );
}

#[test]
fn comment_language_correct_is_silent() {
    assert_eq!(english("-- Button of the settings page\n-- Zoé and Müller\nlocal a = \"le bouton\"\n"), []);
}

#[test]
fn comment_language_exception_is_silent() {
    let text = "-- Le bouton des réglages -- pleamar-lint: allow comment-english -- quoted from the French manual\n";
    assert_eq!(english(text), []);
}
