//! Each rule through the whole file check (rules, then exceptions): a faulty case found at its
//! exact line, a correct case silent, and an exception with its reason silent.

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{ActiveRule, Context, active_rules, check_file, check_together};
use pleamar_lint::model::source::Source;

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

#[test]
fn comment_language_doubt_is_silenced_on_the_first_line_of_its_block() {
    let block = "-- Ferme le panneau\n-- après le délai\n";
    assert_eq!(english(block), [(1, "comment-english")]);
    let allowed = "-- Ferme le panneau -- pleamar-lint: allow comment-english -- manual\n-- après le délai\n";
    assert_eq!(english(allowed), []);
}

/// `(file index, line)` of every finding of the rule `name`, set by `settings`, on `files`.
fn found_in(name: &str, settings: &str, files: &[(&str, &str)]) -> Vec<(String, usize)> {
    findings_in(name, settings, files).into_iter().map(|finding| (finding.path, finding.line)).collect()
}

/// Paths and lines of findings.
type Places = Vec<(String, usize)>;

/// The path and the line of the sure faults, then of the doubts.
fn faults_and_doubts(name: &str, files: &[(&str, &str)]) -> (Places, Places) {
    let (doubts, faults): (Vec<Finding>, Vec<Finding>) =
        findings_in(name, "", files).into_iter().partition(|finding| finding.doubt);
    let places = |found: Vec<Finding>| found.into_iter().map(|finding| (finding.path, finding.line)).collect();
    (places(faults), places(doubts))
}

fn places(expected: &[(&str, usize)]) -> Vec<(String, usize)> {
    expected.iter().map(|&(path, line)| (path.to_owned(), line)).collect()
}

fn findings_in(name: &str, settings: &str, files: &[(&str, &str)]) -> Vec<Finding> {
    let text = format!("[rules.{name}]\nfiles = [\"**\"]\n{settings}");
    let rules = active_rules(&Configuration::parse(&text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = if rule.rule().several_files() {
        check_together(rule, &sources, &[rule.name()])
    } else {
        let references: Vec<Source<'_>> =
            sources.iter().copied().filter(|source| rule.refers_to(source.path)).collect();
        sources
            .iter()
            .filter(|source| !rule.refers_to(source.path))
            .flat_map(|source| {
                let context = Context { known_rules: &[], references: &references };
                check_file(source.path, source.text, &rules, context)
            })
            .collect()
    };
    findings.sort();
    findings
}

/// The setting of the engines before 0.9.0-exp.13.
const OLDER: &str = "options = { caller_first = true }\n";

/// Lines of the `captured-name` findings of the scene `text`.
fn captured(text: &str) -> Vec<usize> {
    found_in("captured-name", OLDER, &[("a.plm", text)]).into_iter().map(|(_, line)| line).collect()
}

#[test]
fn captured_name_parameter_or_let_of_a_caller_over_a_property_of_the_component_is_found() {
    let parameter = "component C() {\n prop n = 1\n box { w: n }\n}\ncomponent P(n) { C() }\n";
    assert_eq!(captured(parameter), [3]);
    let local = "component C() {\n prop n = 1\n box { w: n }\n}\ncomponent P() {\n let n = 2\n C()\n}\n";
    assert_eq!(captured(local), [3]);
    assert_eq!(captured("component C() {\n prop n = 1\n box { w: n }\n}\ncomponent P(m) { C() }\n"), []);
}

#[test]
fn captured_name_scene_let_property_and_fact_are_found() {
    let text = "scene S {\n let a = 1\n prop b = 2\n fact c = 3\n component C() {\n  box { w: a }\n  box { w: b }\n  box { w: c }\n }\n component P(a, b, c) { C() }\n}\n";
    assert_eq!(captured(text), [6, 7, 8]);
    assert_eq!(captured("component C() { box { w: a } }\ncomponent P(a) { C() }\n"), []);
}

#[test]
fn captured_name_property_and_repeat_variable_of_a_caller_are_found() {
    let text = "let n = 1\ncomponent C() {\n box { w: n }\n}\n";
    assert_eq!(captured(&format!("{text}component P() {{\n prop n = 2\n C()\n}}\n")), [3]);
    assert_eq!(captured(&format!("{text}component P() {{ repeat n in 0..2 {{ C() }} }}\n")), [3]);
    // A `repeat` that is over no longer gives its variable.
    assert_eq!(captured(&format!("{text}component P() {{\n repeat n in 0..2 {{ box {{ w: 1 }} }}\n C()\n}}\n")), []);
    // A `prop` of a caller does not hide the `prop` of the component itself.
    let own = "component C() {\n prop n = 1\n box { w: n }\n}\ncomponent P() {\n prop n = 2\n C()\n}\n";
    assert_eq!(captured(own), []);
}

#[test]
fn captured_name_through_other_components_is_found_once_for_several_callers() {
    let text = "let n = 1\ncomponent C() { box { w: n } }\ncomponent Q() { C() }\ncomponent P(n) { Q() }\ncomponent R(n) { C() }\n";
    assert_eq!(captured(text), [2]);
    assert_eq!(
        captured("let n = 1\ncomponent C() { box { w: n } }\ncomponent Q() { C() }\ncomponent P() { Q() }\n"),
        []
    );
}

#[test]
fn captured_name_across_files_names_the_caller_and_its_declaration() {
    let rules = active_rules(
        &Configuration::parse("[rules.captured-name]\nfiles = [\"*.plm\"]\noptions = { caller_first = true }\n")
            .unwrap(),
    );
    let files = [
        Source { path: "press.plm", text: "component Press() {\n prop t = 0\n box { w: t }\n}\n" },
        Source { path: "sun.plm", text: "component SunArc(t: number) {\n Press()\n}\n" },
    ];
    let found = check_together(rules.first().unwrap(), &files, &["captured-name"]);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].path.as_str(), found[0].line), ("press.plm", 3));
    assert_eq!(
        found[0].message,
        "`t` is read here from `SunArc`, which calls `Press` and declares it at sun.plm:1: rename one of the two, or pass the value as a parameter"
    );
}

#[test]
fn captured_name_same_component_name_in_two_scenes_is_not_mixed() {
    let one = "let n = 1\ncomponent C() { box { w: n } }\ncomponent P(m) { C() }\n";
    let other = "component C() { box { w: 1 } }\ncomponent P(n) { C() }\n";
    assert_eq!(found_in("captured-name", OLDER, &[("one.plm", one), ("other.plm", other)]), []);
}

#[test]
fn captured_name_what_the_component_declares_itself_is_silent() {
    let caller = "let n = 0\ncomponent P(n) { C() }\n";
    for own in [
        "component C(n) { box { w: n } }\n",
        "component C() {\n let n = 2\n box { w: n }\n}\n",
        "component C() { for n in rows { box { w: n } } }\n",
        "component C() { repeat n in 0..2 { box { w: n } } }\n",
        // `size:` is read after the body.
        "component C() {\n size: n, 1\n let n = 2\n}\n",
    ] {
        assert_eq!(captured(&format!("{caller}{own}")), [], "{own}");
    }
    // Before its `let`, a component still reads the caller.
    assert_eq!(captured(&format!("{caller}component C() {{\n box {{ w: n }}\n let n = 2\n}}\n")), [4]);
}

#[test]
fn captured_name_default_value_is_read_with_the_names_of_the_caller() {
    let caller = "component P(n) { C() }\n";
    assert_eq!(captured(&format!("let n = 1\ncomponent C(k = n) {{ box {{ w: k }} }}\n{caller}")), [2]);
    // Even from a parameter of the component itself.
    assert_eq!(captured(&format!("component C(n = 1, k = n) {{ box {{ w: k }} }}\n{caller}")), [1]);
    assert_eq!(captured(&format!("let n = 1\ncomponent C(k = 2) {{ box {{ w: k }} }}\n{caller}")), []);
}

#[test]
fn captured_name_children_are_read_with_the_names_of_their_author() {
    let text = "let n = 1\ncomponent C() { box { w: n } }\ncomponent Holder(n) { group { children } }\n";
    assert_eq!(captured(&format!("{text}component P() {{\n Holder(2) {{ C() }}\n}}\n")), []);
    assert_eq!(captured(&format!("{text}component P(n) {{\n Holder(2) {{ C() }}\n}}\n")), [2]);
}

#[test]
fn captured_name_holes_of_texts_are_reads_and_a_text_parameter_takes_them_only() {
    let component = "component C() {\n prop n = 1\n text \"v {n}\" { at: 0, 0 }\n box { w: n }\n}\n";
    assert_eq!(captured(&format!("{component}component P(n: text) {{ C() }}\n")), [3]);
    assert_eq!(captured(&format!("{component}component P(n: color) {{ C() }}\n")), []);
}

#[test]
fn captured_name_what_is_not_a_read_is_silent() {
    let caller = "component P(w, tone, top, open, x) { C() }\n\
                  let w = 1\nlet tone = 1\nlet top = 1\nlet open = 1\nlet x = 1\n";
    let component = "component C() {\n box { w: 1 }\n Other(tone: 1)\n anchor: top left\n on open { emit open }\n \
                     text \"open {{w}}\" { at: 0, 0 } // w\n box { h: label.x; w: 2 ~open }\n}\n";
    assert_eq!(captured(&format!("{caller}{component}component Other(tone) {{}}\n")), []);
}

#[test]
fn captured_name_cursor_expression_is_read_but_not_the_names_of_cursors() {
    let caller = "component P(isOn, pointer) { C() }\nlet isOn = 1\nlet pointer = 1\n";
    let component = "component C() {\n box a { cursor: pointer }\n box b { cursor: if(isOn, default, pointer) }\n}\n";
    assert_eq!(captured(&format!("{caller}{component}")), [6]);
    assert_eq!(captured(&format!("{caller}component C() {{ box {{ cursor: if(1, default, pointer) }} }}\n")), []);
}

#[test]
fn captured_name_trigger_expression_is_read() {
    let caller = "component P(n) { C() }\nlet n = 1\n";
    let component =
        "component C() {\n on change n { emit e }\n on still n + 1 for 1s { emit e }\n on press n { emit e }\n}\n";
    assert_eq!(captured(&format!("{caller}{component}")), [4, 5]);
}

#[test]
fn captured_name_shape_of_a_zone_or_a_clip_is_declared_not_read() {
    let caller = "component P(hit, n) { C() }\nlet hit = 1\nlet n = 1\n";
    let component =
        "component C() {\n zone box hit { w: 1 }\n clip inset 2 box hit { w: 1 }\n zone box hit { w: n }\n}\n";
    assert_eq!(captured(&format!("{caller}{component}")), [7]);
}

#[test]
fn captured_name_for_variable_of_a_caller_is_silent() {
    let text = "let n = 1\ncomponent C() { box { w: n } }\ncomponent P() { for n in rows { C() } }\n";
    assert_eq!(captured(text), []);
}

#[test]
fn captured_name_component_of_a_strict_library_is_captured_as_the_engine_does() {
    let text = "library L strict {\n component C() {\n  prop n = 1\n  box { w: n }\n }\n}\ncomponent P(n) { C() }\n";
    assert_eq!(captured(text), [4]);
}

#[test]
fn captured_name_repeat_of_the_scene_is_a_caller() {
    let component = "component C() { box { w: n } }\n";
    for global in ["let n = 1\n", "prop n = 1\n", "fact n = 1\n"] {
        assert_eq!(captured(&format!("{global}{component}repeat n in 1..2 {{ C() }}\n")), [2], "{global}");
    }
    // A `let` or a `prop` written in the `repeat`, a `group` around, a component in between.
    assert_eq!(captured(&format!("let n = 1\n{component}repeat z in 1..2 {{\n let n = 9\n C()\n}}\n")), [2]);
    assert_eq!(captured(&format!("let n = 1\n{component}repeat z in 1..2 {{\n prop n = 9\n C()\n}}\n")), [2]);
    assert_eq!(captured(&format!("let n = 1\n{component}group {{ repeat n in 1..2 {{ group {{ C() }} }} }}\n")), [2]);
    assert_eq!(captured(&format!("let n = 1\n{component}component Q() {{ C() }}\nrepeat n in 1..2 {{ Q() }}\n")), [2]);
    // After the `repeat`, or with a name that only the `repeat` has.
    assert_eq!(captured(&format!("let n = 1\n{component}repeat n in 1..2 {{ box {{ w: 1 }} }}\nC()\n")), []);
    assert_eq!(captured(&format!("{component}repeat n in 1..2 {{ C() }}\n")), []);
    let own = "component C() {\n prop n = 1\n box { w: n }\n}\n";
    assert_eq!(captured(&format!("{own}repeat n in 1..2 {{ C() }}\n")), [3]);
    assert_eq!(captured(&format!("{own}repeat z in 1..2 {{\n prop n = 9\n C()\n}}\n")), []);
}

#[test]
fn captured_name_repeat_of_the_scene_is_named_as_the_scene() {
    let rules = active_rules(
        &Configuration::parse("[rules.captured-name]\nfiles = [\"*.plm\"]\noptions = { caller_first = true }\n")
            .unwrap(),
    );
    let files =
        [Source { path: "a.plm", text: "let n = 1\ncomponent C() { box { w: n } }\nrepeat n in 1..2 { C() }\n" }];
    let found = check_together(rules.first().unwrap(), &files, &["captured-name"]);
    assert_eq!(
        found.iter().map(|finding| finding.message.as_str()).collect::<Vec<_>>(),
        [
            "`n` is read here from the scene, which calls `C` and declares it at a.plm:3: rename one of the two, or pass the value as a parameter"
        ]
    );
}

#[test]
fn captured_name_parameter_without_a_type_takes_the_reads_of_what_the_calls_give() {
    let scene = |calls: &str| {
        format!(
            "let t = #f00\nlet m = 1\ncomponent C() {{ box {{ color: t }} }}\ncomponent N() {{ box {{ w: m }} }}\ncomponent P(t, m = 2) {{\n C()\n N()\n}}\n{calls}"
        )
    };
    assert_eq!(captured(&scene("P(3)\n")), [4]);
    assert_eq!(captured(&scene("P(#0f0)\n")), [3, 4]);
    assert_eq!(captured(&scene("P(3)\nP(mix(#fff, t, 0.5))\n")), [3, 4]);
    assert_eq!(captured(&scene("P(m: #fff, t: 3)\n")), []);
    assert_eq!(captured(&scene("P(if(m > 1, #fff, t), #fff)\n")), [3]);
    // The name of the scene, another parameter without a type, a name not known.
    assert_eq!(captured(&scene("P(t, t)\n")), [3]);
    assert_eq!(captured(&scene("component Q(x) { P(x, #fff) }\nQ(3)\n")), []);
    assert_eq!(captured(&scene("component Q(x) { P(x, #fff) }\nQ(#fff)\n")), [3]);
    assert_eq!(captured(&scene("P(other, #fff)\n")), [3]);
    // Never called here: whatever it can be given.
    assert_eq!(captured(&scene("")), [3, 4]);
}

#[test]
fn captured_name_follows_values_mixed_in_one_another_by_thousands() {
    let nested = |inner: &str| format!("{}{inner}{}", "mix(".repeat(5_000), ", #000, 0.5)".repeat(5_000));
    let scene = |value: &str| {
        format!("let t = #f00\ncomponent C() {{ box {{ color: t }} }}\ncomponent P(t) {{ C() }}\nP({value})\n")
    };
    assert_eq!(captured(&scene(&nested("#fff"))), [2]);
    assert_eq!(captured(&scene(&nested("3"))), []);
}

#[test]
fn captured_name_texts_are_captured_by_texts_only() {
    let component = "component C() { text \"{w}\" { size: 9 } }\n";
    let scene = |parameter: &str| format!("text w = \"a\"\n{component}component P({parameter}) {{ C() }}\n");
    assert_eq!(captured(&scene("w: text")), [2]);
    assert_eq!(captured(&scene("w: number")), []);
    assert_eq!(captured(&format!("{}P(\"b\")\n", scene("w"))), [2]);
    assert_eq!(captured(&format!("{}P(4)\n", scene("w"))), []);
    let shown = "text w = \"a\"\ncomponent C() { text w { size: 9 } }\n";
    assert_eq!(captured(&format!("{shown}component P(w: text) {{ C() }}\n")), [2]);
    let own = "component C() {\n text w = \"a\"\n text \"{w}\" { size: 9 }\n}\n";
    assert_eq!(captured(&format!("{own}component P(w: text) {{ C() }}\n")), [3]);
}

#[test]
fn captured_name_imports_say_which_component_is_called() {
    let reads = "library A { component Row() { box { w: n } } }\n";
    let silent = "library B { component Row() { box { w: 1 } } }\n";
    let scene = |import: &str, call: &str| {
        format!("{import}\nscene S {{\n let n = 1\n component P(n: number) {{ {call}() }}\n P(2)\n}}\n")
    };
    let found = |import: &str, call: &str| {
        let scene = scene(import, call);
        found_in("captured-name", OLDER, &[("lib/a.plm", reads), ("lib/b.plm", silent), ("ui/s.plm", &scene)])
    };
    let expected = [("lib/a.plm".to_owned(), 1)];
    assert_eq!(found("import \"../lib/a.plm\"", "Row"), expected);
    assert_eq!(found("import \"../lib/b.plm\"", "Row"), []);
    let both = "import \"../lib/a.plm\" as first\nimport \"../lib/b.plm\" as second";
    assert_eq!(found(both, "first.Row"), expected);
    assert_eq!(found(both, "second.Row"), []);
    assert_eq!(found("import \"../lib/a.plm\" as first\nimport \"../lib/b.plm\"", "Row"), []);
}

#[test]
fn captured_name_names_of_another_scene_are_not_mixed() {
    let library = "library K { component C() { box { w: n } } }\n";
    let one = "import \"k.plm\"\nscene One {\n let n = 1\n C()\n}\n";
    // `n` is only the caller's here: it is what the component asks for.
    let other = "import \"k.plm\"\nscene Other { repeat n in 1..2 { C() } }\n";
    assert_eq!(found_in("captured-name", OLDER, &[("k.plm", library), ("one.plm", one), ("other.plm", other)]), []);
    let faulty = other.replace("{ repeat", "{\n fact n = 1\n repeat").replace("} }", "}\n}");
    let files = [("k.plm", library), ("one.plm", one), ("other.plm", faulty.as_str())];
    assert_eq!(found_in("captured-name", OLDER, &files), [("k.plm".to_owned(), 1)]);
}

#[test]
fn captured_name_library_through_another_and_its_own_fact_are_followed() {
    let deep = "library Deep {\n fact own = 1\n component D() {\n  box { w: n }\n  box { w: own }\n }\n}\n";
    let middle = "import \"deep.plm\"\nlibrary Middle { component M() { D() } }\n";
    let scene = |parameter: &str| {
        format!(
            "import \"middle.plm\" as middle\nscene S {{\n let n = 1\n component P({parameter}: number) {{ middle.M() }}\n}}\n"
        )
    };
    let found = |parameter: &str| {
        let scene = scene(parameter);
        found_in("captured-name", OLDER, &[("deep.plm", deep), ("middle.plm", middle), ("s.plm", &scene)])
    };
    assert_eq!(found("n"), [("deep.plm".to_owned(), 4)]);
    assert_eq!(found("own"), [("deep.plm".to_owned(), 5)]);
    // The fact of a library is `Deep.own` for the other files: they do not read it as `own`.
    let other = "import \"deep.plm\"\nscene S {\n component C() { box { w: own } }\n component P(own) { C() }\n}\n";
    assert_eq!(found_in("captured-name", OLDER, &[("deep.plm", deep), ("s.plm", other)]), []);
}

#[test]
fn captured_name_installed_library_is_found_when_the_project_carries_it() {
    let library = "library Kit { component C() { box { w: n } } }\n";
    let scene = "import \"lib:kit/parts/c\" version \"1.2\"\nscene S {\n let n = 1\n component P(n) { C() }\n}\n";
    let carried = [("lib/kit/parts/c.plm", library), ("s.plm", scene)];
    assert_eq!(found_in("captured-name", OLDER, &carried), [("lib/kit/parts/c.plm".to_owned(), 1)]);
    // Not carried: the component of that name elsewhere is another one.
    assert_eq!(found_in("captured-name", OLDER, &[("other/c.plm", library), ("s.plm", scene)]), []);
}

#[test]
fn captured_name_included_part_gets_the_names_of_the_place_that_includes_it() {
    let part = "part Page { C() }\n";
    let scene =
        |include: &str| format!("scene S {{\n let n = 1\n component C() {{ box {{ w: n }} }}\n {include}\n}}\n");
    let found = |include: &str| {
        let scene = scene(include);
        found_in("captured-name", OLDER, &[("pages/page.plm", part), ("s.plm", &scene)])
    };
    let include = "include \"pages/page.plm\"";
    let expected = [("s.plm".to_owned(), 3)];
    assert_eq!(found(&format!("repeat n in 1..2 {{ group {{ {include} }} }}")), expected);
    assert_eq!(found(&format!("repeat n in 1..2 {{ {include} while n == 1 }}")), expected);
    assert_eq!(found(&format!("component P(n) {{ {include} }}")), expected);
    assert_eq!(found(include), []);
}

#[test]
fn captured_name_exception_is_silent() {
    let text = "let n = 1\ncomponent C() {\n box { w: n } // pleamar-lint: allow captured-name -- meant\n}\ncomponent P(n) { C() }\n";
    assert_eq!(captured(text), []);
}

/// Lines of the findings of `captured-name` in the scene `text`, by default.
fn captured_now(text: &str) -> Vec<usize> {
    found_in("captured-name", "", &[("a.plm", text)]).into_iter().map(|(_, line)| line).collect()
}

/// `captured-name` in the order of 0.9.0-exp.13, the default one.
#[test]
fn captured_name_rank_one_parameters_lets_and_turns_of_the_component_come_first() {
    let caller = "let n = 0\ncomponent P(n) { C() }\n";
    for own in [
        "component C(n) { box { w: n } }\n",
        "component C() {\n let n = 2\n box { w: n }\n}\n",
        "component C() { repeat n in 0..2 { box { w: n } } }\n",
        "component C() {\n size: n, 1\n let n = 2\n}\n",
    ] {
        assert_eq!(captured_now(&format!("{caller}{own}")), [], "{own}");
    }
    // A `let` written below the read hides nothing.
    assert_eq!(captured_now(&format!("{caller}component C() {{\n box {{ w: n }}\n let n = 2\n}}\n")), [4]);
}

#[test]
fn captured_name_rank_two_declarations_of_the_component_come_before_the_caller() {
    let caller = "let n = 0\ncomponent P(n) { C() }\n";
    for own in [
        "component C() {\n prop n = 1\n box { w: n }\n}\n",
        "component C() {\n fact n = 1\n box { w: n }\n}\n",
        "component C() {\n pose n = 1\n box { w: n }\n}\n",
        "component C() {\n zone box n { w: 1 }\n box { w: n }\n}\n",
        "component C() {\n size: n, 1\n prop n = 2\n}\n",
    ] {
        assert_eq!(captured_now(&format!("{caller}{own}")), [], "{own}");
    }
    // Declared below the read, the engine does not have it yet.
    assert_eq!(captured_now(&format!("{caller}component C() {{\n box {{ w: n }}\n prop n = 2\n}}\n")), [4]);
}

#[test]
fn captured_name_rank_three_names_of_the_library_come_before_the_caller() {
    let deepest = "library Deepest { let far = 4 }\n";
    let base = "import \"deepest.plm\"\nlibrary Base { let deep = 4 }\n";
    let library = "import \"base.plm\"\nlibrary L {\n let wide = 1\n fact now = 1\n component C() {\n  box { w: wide }\n  box { w: now }\n  box { w: deep }\n  box { w: far }\n  box { w: n }\n }\n}\n";
    let scene = "import \"l.plm\"\nscene S {\n let n = 1\n component P(wide, now, deep, far, n) { C() }\n}\n";
    let files = [("deepest.plm", deepest), ("base.plm", base), ("l.plm", library), ("s.plm", scene)];
    assert_eq!(found_in("captured-name", "", &files), [("l.plm".to_owned(), 10)]);
}

#[test]
fn captured_name_rank_four_scene_name_that_the_caller_has_too_is_found() {
    for global in ["let n = 1\n", "prop n = 1\n", "fact n = 1\n", "pose n = 1\n"] {
        let text = format!("{global}component C() {{ box {{ w: n }} }}\ncomponent P(n) {{ C() }}\n");
        assert_eq!(captured_now(&text), [2], "{global}");
    }
    // All on one line: the parameter of the caller is still another name than the scene's.
    assert_eq!(captured_now("let n = 1; component C() { box { w: n } }; component P(n) { C() }\n"), [1]);
    // No name of the scene: the component asks its caller for it.
    assert_eq!(captured_now("component C() { box { w: n } }\ncomponent P(n) { C() }\n"), []);
    // The nearest caller that has the name answers, whatever its kind.
    let blocked =
        "let n = 1\ncomponent C() { box { w: n } }\ncomponent Q(n: color) { C() }\ncomponent P(n) { Q(#fff) }\n";
    assert_eq!(captured_now(blocked), []);
}

#[test]
fn captured_name_rank_four_names_of_the_library_of_the_caller_are_found() {
    let library = "library K {\n fact m = 20\n component Call() { Leaf() }\n}\n";
    let scene = "import \"k.plm\"\nscene S {\n fact m = 2\n component Leaf() { box { w: m } }\n Call()\n}\n";
    assert_eq!(found_in("captured-name", "", &[("k.plm", library), ("s.plm", scene)]), [("s.plm".to_owned(), 4)]);
}

#[test]
fn captured_name_library_of_the_caller_gives_its_facts_unless_a_number_hides_them() {
    let scene = |given: &str| {
        format!(
            "import \"k.plm\"\nscene S {{\n let m = 2\n component Leaf() {{ box {{ w: m }} }}\n Call({given})\n}}\n"
        )
    };
    let rules = active_rules(&Configuration::parse("[rules.captured-name]\nfiles = [\"*.plm\"]\n").unwrap());
    let declared_at = |own: &str, parameter: &str, given: &str| {
        let library = format!("library K {{\n {own}\n component Call({parameter}) {{ Leaf() }}\n}}\n");
        let scene = scene(given);
        let files = [Source { path: "k.plm", text: &library }, Source { path: "s.plm", text: &scene }];
        let found = check_together(rules.first().unwrap(), &files, &["captured-name"]);
        found.iter().map(|finding| finding.message.contains("k.plm:2")).collect::<Vec<_>>()
    };
    // The colour of the caller answers for no number: the fact of its library does.
    assert_eq!(declared_at("fact m = 20", "m: color", "#fff"), [true]);
    // A number of the caller answers first: it is the one to name.
    assert_eq!(declared_at("fact m = 20", "m", "99"), [false]);
    // The `let` of the scene treads on the imported one, for everything.
    assert_eq!(declared_at("let m = 20", "z", "99"), []);
}

#[test]
fn captured_name_every_way_to_call_is_followed_by_default() {
    let library = "library Kit { component C() { box { w: n } } }\n";
    let scene = |import: &str, call: &str| format!("{import}\nscene S {{\n let n = 1\n {call}\n}}\n");
    let found = |path: &str, import: &str, call: &str| {
        let scene = scene(import, call);
        found_in("captured-name", "", &[(path, library), ("s.plm", &scene)])
    };
    let at = |path: &str| [(path.to_owned(), 1)];
    assert_eq!(found("c.plm", "import \"c.plm\"", "repeat n in 1..2 { C() }"), at("c.plm"));
    assert_eq!(found("c.plm", "import \"c.plm\"", "C()"), []);
    assert_eq!(found("c.plm", "import \"c.plm\" as kit", "component P(n) { kit.C() }"), at("c.plm"));
    let installed = "import \"lib:kit/parts/c\" version \"1.2\"";
    assert_eq!(found("lib/kit/parts/c.plm", installed, "component P(n) { C() }"), at("lib/kit/parts/c.plm"));
    let part = "part Page { C() }\n";
    let scene = scene("", "component C() { box { w: n } }\n component P(n) { include \"page.plm\" }");
    assert_eq!(
        found_in("captured-name", "", &[("page.plm", part), ("s.plm", &scene)]),
        at("s.plm").map(|(path, _)| (path, 4))
    );
}

#[test]
fn captured_name_strict_component_never_reads_its_caller() {
    let library = "library L strict {\n component C() {\n  box { w: n }\n }\n component D(k = n) { box { w: k } }\n}\n";
    let scene = "import \"l.plm\"\nscene S {\n let n = 1\n component P(n) { C()\n D() }\n}\n";
    assert_eq!(found_in("captured-name", "", &[("l.plm", library), ("s.plm", scene)]), []);
}

#[test]
fn captured_name_default_value_is_read_from_inside_the_component() {
    let caller = "component P(n) { C() }\n";
    assert_eq!(captured_now(&format!("let n = 1\ncomponent C(k = n) {{ box {{ w: k }} }}\n{caller}")), [2]);
    // An earlier parameter is there; a later one and what the body declares are not yet.
    assert_eq!(captured_now(&format!("let n = 1\ncomponent C(n = 1, k = n) {{ box {{ w: k }} }}\n{caller}")), []);
    assert_eq!(captured_now(&format!("let n = 1\ncomponent C(k = n, n = 3) {{ box {{ w: k }} }}\n{caller}")), [2]);
    let body = "component C(k = n) {\n prop n = 8\n box { w: k }\n}\n";
    assert_eq!(captured_now(&format!("let n = 1\n{body}{caller}")), [2]);
}

#[test]
fn captured_name_property_hides_a_colour_of_the_caller_with_the_same_name() {
    let text =
        "let tone = #fff\ncomponent C() {\n prop tone = 1\n box { color: tone }\n}\ncomponent P(tone: color) { C() }\n";
    assert_eq!(captured_now(text), []);
}

#[test]
fn captured_name_caller_first_is_the_order_of_older_engines() {
    let text = "component C() {\n prop n = 1\n box { w: n }\n}\ncomponent P(n) { C() }\n";
    assert_eq!(captured_now(text), []);
    assert_eq!(found_in("captured-name", OLDER, &[("a.plm", text)]), [("a.plm".to_owned(), 3)]);
    let pose = text.replace("prop", "pose");
    assert_eq!(found_in("captured-name", OLDER, &[("a.plm", &pose)]), [("a.plm".to_owned(), 3)]);
}

/// `fault` on a line of code is found; the same inside a long string or a block comment is not, and
/// the lines after a block keep their numbers.
fn long_texts_are_not_code(name: &str, settings: &str, fault: &str, others: &[(&str, &str)]) {
    let lines = |text: &str| {
        let mut files = vec![("a.luau", text)];
        files.extend_from_slice(others);
        let mut found: Vec<usize> = found_in(name, settings, &files)
            .into_iter()
            .filter(|(path, _)| path == "a.luau")
            .map(|(_, line)| line)
            .collect();
        found.dedup();
        found
    };
    assert_eq!(lines(&format!("{fault}\n")), [1], "{name}");
    assert_eq!(lines(&format!("local s = [[\n{fault}\n]]\n")), [], "{name}");
    assert_eq!(lines(&format!("--[[\n{fault}\n]]\n")), [], "{name}");
    let after = 3 + fault.lines().count();
    assert_eq!(lines(&format!("--[==[\n{fault}\n]==]\n{fault}\n")), [after], "{name}");
}

#[test]
fn forbidden_pattern_long_texts_are_not_code() {
    let settings = "options = { pattern = 'notify-send', comment = '--', message = 'm' }\n";
    long_texts_are_not_code("forbidden-pattern", settings, "run(\"notify-send\")", &[]);
    // Without `comment`, everything is read.
    let all = "options = { pattern = 'notify-send', message = 'm' }\n";
    assert_eq!(found_in("forbidden-pattern", all, &[("a.luau", "--[[\nnotify-send\n]]\n")]).len(), 1);
}

#[test]
fn declared_names_long_texts_are_not_code() {
    let settings = "references = [\"ref.luau\"]\noptions = { uses = 'tr\\(\"(\\w+)\"', declarations = 'key (\\w+)', comment = '--', declaration_comment = '--', message = 'm' }\n";
    long_texts_are_not_code("declared-names", settings, "tr(\"lost\")", &[("ref.luau", "key known\n")]);
    // In the references too.
    for hidden in ["x = [[\nkey lost\n]]\n", "--[[\nkey lost\n]]\n"] {
        let files = [("a.luau", "tr(\"lost\")\n"), ("ref.luau", hidden)];
        assert_eq!(found_in("declared-names", settings, &files), [("a.luau".to_owned(), 1)]);
    }
}

#[test]
fn duplicate_long_texts_are_not_code() {
    let settings = "options = { pattern = '^local function (\\w+)', comment = '--', message = 'm' }\n";
    long_texts_are_not_code("duplicate", settings, "local function twice()", &[("b.luau", "local function twice()\n")]);
}

#[test]
fn similar_code_long_texts_are_not_code() {
    let settings = "options = { minimum_lines = 2, minimum_tokens = 4, comment = '--' }\n";
    let block = "local a = f(1, 2)\nif a then g(a) end";
    long_texts_are_not_code("similar-code", settings, block, &[("b.luau", "local a = f(1, 2)\nif a then g(a) end\n")]);
}

#[test]
fn same_value_long_texts_are_not_code() {
    let settings = "options = { message = 'm', values = [{ file = 'b.luau', pattern = 'W = (\\d+)' }, { file = 'a.luau', pattern = 'W = (\\d+)' }] }\n";
    let lines = |text: &str| {
        let files = [("a.luau", text), ("b.luau", "W = 1\n")];
        found_in("same-value", settings, &files).into_iter().map(|(_, line)| line).collect::<Vec<_>>()
    };
    assert_eq!(lines("W = 2\n"), [1]);
    assert_eq!(lines("s = [[\nW = 2\n]]\nW = 1\n"), []);
    assert_eq!(lines("--[[\nW = 2\n]]\nW = 2\n"), [4]);
}

#[test]
fn header_comment_long_texts_are_not_code_and_block_comments_count() {
    let settings = "options = { declaration = '^\\s*function ', comment = '^\\s*-- ', skip = '^\\s*$', comment_token = '--', message = 'm' }\n";
    let lines = |text: &str| {
        found_in("header-comment", settings, &[("a.luau", text)]).into_iter().map(|(_, line)| line).collect::<Vec<_>>()
    };
    assert_eq!(lines("function f() end\n"), [1]);
    assert_eq!(lines("s = [[\nfunction f()\n]]\n--[[\nfunction f()\n]]\n"), []);
    assert_eq!(lines("--[[ Says what f is. ]]\nfunction f() end\n"), []);
    assert_eq!(lines("--[[\nSays what f is.\n\n]]\n\nfunction f() end\nfunction g() end\n"), [7]);
    // A long string is no comment, nor is a comment after code.
    assert_eq!(lines("s = [[\n-- note\n]]\nfunction f() end\n"), [4]);
    assert_eq!(lines("x = 1 --[[ note ]]\nfunction f() end\n"), [2]);
    assert_eq!(lines("x = 1 --[[\n-- note\n]]\nfunction f() end\n"), [4]);
    assert_eq!(lines("--[[\nnote\n]] function f() end\n"), []);
}

/// Lines of the findings of the rule `name`, with its `options`, on the Luau `text`.
fn lines_of(name: &str, options: &str, text: &str) -> Vec<usize> {
    findings_of(name, options, text).into_iter().map(|finding| finding.line).collect()
}

/// Messages of those findings.
fn messages_of(name: &str, options: &str, text: &str) -> Vec<String> {
    findings_of(name, options, text).into_iter().map(|finding| finding.message).collect()
}

fn findings_of(name: &str, options: &str, text: &str) -> Vec<Finding> {
    let configuration = format!("[rules.{name}]\nfiles = [\"**\"]\noptions = {{ {options} }}\n");
    let rules = active_rules(&Configuration::parse(&configuration).unwrap());
    let context = Context { known_rules: &[rules[0].name()], references: &[] };
    let mut findings = check_file("a.luau", text, &rules, context);
    findings.sort();
    findings
}

fn long_lines(maximum: usize, text: &str) -> Vec<usize> {
    lines_of("function-length", &format!("max_lines = {maximum}"), text)
}

fn deep_lines(maximum: usize, text: &str) -> Vec<usize> {
    lines_of("nesting-depth", &format!("max_depth = {maximum}"), text)
}

/// `count` lines of body.
fn body(count: usize) -> String {
    "    x = 1\n".repeat(count)
}

#[test]
fn function_length_41_lines_are_found_and_40_are_silent() {
    let long = format!("local a = 1\nfunction run()\n{}end\n", body(41));
    assert_eq!(lines_of("function-length", "", &long), [2]);
    assert_eq!(
        messages_of("function-length", "", &long),
        ["`run` holds 41 lines (40 at most): cut it into smaller functions"]
    );
    assert_eq!(lines_of("function-length", "", &format!("function run()\n{}end\n", body(40))), []);
}

#[test]
fn function_length_blank_lines_and_comments_count() {
    assert_eq!(long_lines(2, "function f()\n\n  -- note\n\nend\n"), [1]);
    assert_eq!(long_lines(3, "function f()\n\n  -- note\n\nend\n"), []);
    assert_eq!(long_lines(1, "function f() return 1 end\n"), []);
}

#[test]
fn function_length_every_named_or_stored_function_is_measured() {
    for (head, name) in [
        ("function a.b:c()", "a.b:c"),
        ("local function f()", "f"),
        ("function f<T>(value: T): T", "f"),
        ("@native\nfunction f()", "f"),
        ("local f = function()", "f"),
        ("local f: (number) -> string = function(n)", "f"),
        ("local f: Array<number>? = function(n)", "f"),
        ("t.f = function()", "t.f"),
        ("t[\"key\"] = function()", "t[\"key\"]"),
        ("t = { f = function()", "f"),
    ] {
        let close = if head.starts_with("t = {") { "end }" } else { "end" };
        let text = format!("{head}\n{}{close}\n", body(3));
        let expected = format!("`{name}` holds 3 lines (2 at most): cut it into smaller functions");
        assert_eq!(messages_of("function-length", "max_lines = 2", &text), [expected], "{head}");
    }
}

#[test]
fn function_length_arguments_and_returned_functions_are_not_measured_apart() {
    let argument = format!("on(\"x\", function()\n{}end)\n", body(5));
    assert_eq!(long_lines(2, &argument), []);
    let returned = format!("local function make()\n    return function()\n{}    end\nend\n", body(3));
    assert_eq!(long_lines(2, &returned), [1]);
}

#[test]
fn function_length_nested_named_function_is_measured_and_counts_in_the_other() {
    let text = format!("function outer()\n    local function inner()\n{}    end\nend\n", body(4));
    assert_eq!(long_lines(3, &text), [1, 2]);
    assert_eq!(long_lines(4, &text), [1]);
}

#[test]
fn function_length_texts_and_comments_open_and_close_nothing() {
    let text = "function f()\n  a = \"end\" .. 'function' -- end\n  b = [[\nend\n]]\n  --[==[\nend\n]==]\n  \
                c = `end {`end`} function`\n  d = \"a\\z\n  end\"\nend\n";
    assert_eq!(
        messages_of("function-length", "max_lines = 2", text),
        ["`f` holds 10 lines (2 at most): cut it into smaller functions"]
    );
}

#[test]
fn function_length_exception_is_silent() {
    let text = format!("-- pleamar-lint: allow function-length -- table\nfunction f()\n{}end\n", body(3));
    assert_eq!(long_lines(2, &text), []);
}

#[test]
fn nesting_depth_4_levels_are_found_and_3_are_silent() {
    let four = "function f()\n if a then\n  for i = 1, 2 do\n   while b do\n    if c then\n    end\n   end\n  end\n end\nend\n";
    assert_eq!(lines_of("nesting-depth", "", four), [5]);
    assert_eq!(
        messages_of("nesting-depth", "", four),
        ["`f` nests 4 levels (3 at most): leave early, or move the inner blocks to a function"]
    );
    let three = "function f()\n if a then\n  for i = 1, 2 do\n   while b do\n   end\n  end\n end\nend\n";
    assert_eq!(lines_of("nesting-depth", "", three), []);
}

#[test]
fn nesting_depth_every_block_counts_once() {
    for open in ["if a then", "for k in pairs(t) do", "for i = 1, 2 do", "while a do", "do", "g(function()"] {
        let close = if open.starts_with("g(") { "end)" } else { "end" };
        let text = format!("function f()\ndo\n{open}\n{close}\nend\nend\n");
        assert_eq!(deep_lines(1, &text), [3], "{open}");
        assert_eq!(deep_lines(2, &text), [], "{open}");
    }
    assert_eq!(deep_lines(1, "function f()\ndo\nrepeat\nuntil a\nend\nend\n"), [3]);
    assert_eq!(deep_lines(1, "function f()\nrepeat\nuntil a\nif b then end\nend\n"), []);
    assert_eq!(deep_lines(1, "function f()\nlocal function g()\nif a then end\nend\nend\n"), [3]);
}

#[test]
fn nesting_depth_elseif_and_else_stay_at_the_level_of_their_if() {
    let text = "function f()\nif a then\nelseif b then\nif c then end\nelse\nif d then end\nend\nend\n";
    assert_eq!(deep_lines(2, text), []);
    assert_eq!(deep_lines(1, text), [4, 6]);
    // `else if` opens a block of its own.
    assert_eq!(deep_lines(1, "if a then\nelse if b then\nend end\n"), [2]);
}

#[test]
fn nesting_depth_if_expressions_do_not_count() {
    for text in [
        "local x = if a then 1 else 2",
        "local x = if a then\n 1\nelseif b then\n if c then 2 else 3\nelse\n if d then 4 else 5",
        "g(1, if a then 2 else 3, (if b then 4 else 5))",
        "return if a then b else c",
        "x += if a then 1 else 2",
        "x = 1 + if a then 1 else 2",
        "x = a == b or not if c then d else e",
        "t = { if a then 1 else 2, k = if b then 3 else 4 }",
        "t = { a; if b then 1 else 2; if c then 3 else 4 }",
        "x = a > if b then 1 else 2",
        "s = `{if a then 1 else 2}`",
        "if if a then b else c then end",
        "x = if a then function() if b then end end else nil",
    ] {
        let wrapped = format!("function f()\n{text}\nend\n");
        assert_eq!(deep_lines(2, &wrapped), [], "{text}");
    }
    // Statements after an expression or a type are blocks.
    for before in [
        "local x = if a then 1 else y",
        "local x: Array<number>",
        "local x: module.Map<string, List<number>>",
        "local x: number?",
        "x = y :: Array<T>",
        "type X = Array<T>",
        "export type X = module.Array<T>",
        "type X<K, V = string> = Map<K, List<V>>",
        "call();",
        "local x = \"text\"",
        "t = { a; b };",
    ] {
        let text = format!("function f()\ndo\n{before}\nif a then end\nend\nend\n");
        assert_eq!(deep_lines(1, &text), [4], "{before}");
    }
}

#[test]
fn nesting_depth_semicolon_in_a_function_of_a_table_ends_a_statement() {
    let text = "t = { a; f = function()\ncall();\nif b then end\nend; if c then 1 else 2 }\n";
    assert_eq!(messages_of("nesting-depth", "max_depth = 1", &format!("function g()\n{text}end\n")).len(), 1);
}

#[test]
fn function_length_annotation_of_the_statement_before_gives_no_name() {
    for before in ["local x: T", "local x: { a: T }", "local x: T?", "local x: List<T>", "local x, y"] {
        let text = format!("{before}\nt.f = function()\na()\nb()\nend\n");
        assert_eq!(
            messages_of("function-length", "max_lines = 1", &text),
            ["`t.f` holds 2 lines (1 at most): cut it into smaller functions"],
            "{before}"
        );
    }
    let typed = "local f: (T, { a: T }) -> List<T> = function()\na()\nb()\nend\n";
    assert_eq!(
        messages_of("function-length", "max_lines = 1", typed),
        ["`f` holds 2 lines (1 at most): cut it into smaller functions"]
    );
}

#[test]
fn nesting_depth_one_finding_for_each_block_that_crosses() {
    let text = "function a.b()\nif x then\nif y then\nif z then\nif w then\nend\nend\nif v then\nend\nend\nend\nend\n";
    assert_eq!(deep_lines(2, text), [4, 8]);
    assert_eq!(
        messages_of("nesting-depth", "max_depth = 3", text),
        ["`a.b` nests 4 levels (3 at most): leave early, or move the inner blocks to a function"]
    );
}

#[test]
fn nesting_depth_code_outside_functions_and_outermost_name() {
    assert_eq!(deep_lines(1, "if a then\nif b then\nend\nend\n"), [2]);
    let top = messages_of("nesting-depth", "max_depth = 1", "if a then if b then end end\n");
    assert_eq!(top, ["top-level code nests 2 levels (1 at most): leave early, or move the inner blocks to a function"]);
    let nested = "local function outer()\nlocal function inner()\nif b then end\nend\nend\n";
    let found = messages_of("nesting-depth", "max_depth = 1", nested);
    assert_eq!(found, ["`outer` nests 2 levels (1 at most): leave early, or move the inner blocks to a function"]);
    let argument = messages_of("nesting-depth", "max_depth = 1", "on(function()\nif a then if b then end end\nend)\n");
    assert_eq!(
        argument,
        ["anonymous function nests 2 levels (1 at most): leave early, or move the inner blocks to a function"]
    );
}

#[test]
fn nesting_depth_types_continue_and_several_blocks_on_one_line() {
    let text = "export type T = { run: (number) -> (), name: string? }\nlocal type = type(x)\n\
                for i = 1, 2 do if i then continue end end\n";
    assert_eq!(deep_lines(2, text), []);
    assert_eq!(deep_lines(1, text), [3]);
}

#[test]
fn nesting_depth_texts_open_nothing_and_exception_is_silent() {
    let text = "s = \"if a then\" -- do\ns = [[ do do ]]\n--[[ do do ]]\ns = `do {x} do`\n";
    assert_eq!(deep_lines(1, &format!("do\n{text}end\n")), []);
    let allowed = "do\ndo -- pleamar-lint: allow nesting-depth -- meant\nend\nend\n";
    assert_eq!(deep_lines(1, allowed), []);
}

#[test]
fn block_rules_ask_one_question_on_malformed_files() {
    for (text, line) in [
        ("end\ndo do end end\n", 1),
        ("function f()\ndo do\nend end\n", 2),
        ("until x\ndo do end end\n", 1),
        ("function f()\n\ndo do s = [[\nend end end\n", 3),
        ("do do until b end end\n", 1),
    ] {
        for rule in ["function-length", "nesting-depth"] {
            let found = findings_of(rule, "", text);
            let [doubt] = found.as_slice() else { panic!("{rule}: {found:?}") };
            assert_eq!((doubt.rule, doubt.doubt, doubt.line), ("syntax", true, line), "{doubt:?}");
        }
    }
}

#[test]
fn block_rule_options_are_checked() {
    for (rule, option) in [("function-length", "max_lines"), ("nesting-depth", "max_depth")] {
        for value in ["0", "\"3\"", "1.5", "-1"] {
            let text = format!("[rules.{rule}]\nfiles = [\"**\"]\noptions = {{ {option} = {value} }}\n");
            let error = Configuration::parse(&text).err().unwrap();
            assert!(error.message.contains(option), "{value}: {}", error.message);
        }
    }
}

/// Lines of the findings of the rule `name`, set by `settings`, on the scene and the logic.
fn scene_lines(name: &str, settings: &str, scene: &str, logic: &str) -> Vec<usize> {
    let found = found_in(name, settings, &[("a.plm", scene), ("a.luau", logic)]);
    found.into_iter().map(|(_, line)| line).collect()
}

/// The configuration error of the rule `name` set by `settings`.
fn refused(name: &str, settings: &str) -> String {
    let text = format!("[rules.{name}]\nfiles = [\"**\"]\n{settings}");
    Configuration::parse(&text).err().unwrap().message
}

fn unsent(scene: &str, logic: &str) -> Vec<usize> {
    scene_lines("unsent-event", "", scene, logic)
}

#[test]
fn unsent_event_listened_without_an_arrow_is_found_at_each_listener() {
    let logic = "on(\"toggle\", f)\nbar.on('toggle', f)\nbar:on([[toggle]], f)\n";
    assert_eq!(unsent("event toggle // comes from outside\n", logic), [1, 2, 3]);
    assert_eq!(unsent("event a(x, y)\n", "on(\"a\", f)\n"), [1]);
    assert_eq!(unsent("event toggle\n", "local NAME = \"toggle\"\non(NAME, f)\n"), [2]);
}

#[test]
fn unsent_event_declared_with_an_arrow_somewhere_is_silent() {
    assert_eq!(unsent("event go ->\nevent step(x) ->\nevent last ->\n", "on(\"go\", f)\non(\"step\", f)\n"), []);
    let files = [("a.plm", "event x\n"), ("b.plm", "event x -> // out\n"), ("a.luau", "on(\"x\", f)\n")];
    assert_eq!(found_in("unsent-event", "", &files), []);
}

#[test]
fn unsent_event_declared_nowhere_is_a_doubt_and_built_or_not_code_is_silent() {
    let scene = "event x\n// event y\ntext note = \"; event y\"\n";
    let logic = "on(\"key_down\", f)\non(\"y\", f)\n-- on(\"x\", f)\ns = 'on(\"x\", f)'\non(\"x\" .. k, f)\n\
                 turn_on(\"x\")\nbind(\"x\", f)\n";
    // `y` is declared nowhere: not a fault, a doubt. `key_down` is sent by the engine itself.
    let files = [("a.plm", scene), ("a.luau", logic)];
    assert_eq!(faults_and_doubts("unsent-event", &files), (places(&[]), places(&[("a.luau", 2)])));
}

#[test]
fn unsent_event_listeners_are_chosen_by_the_option() {
    let settings = "options = { listeners = [\"on\", \"bind\"] }";
    let logic = "self:bind(\"x\", f)\non(\"x\", f)\n";
    assert_eq!(scene_lines("unsent-event", settings, "event x\n", logic), [1, 2]);
    assert_eq!(scene_lines("unsent-event", "options = { listeners = [\"bind\"] }", "event x\n", logic), [1]);
}

#[test]
fn unsent_event_exception_is_silent() {
    assert_eq!(unsent("event x\n", "on(\"x\", f) -- pleamar-lint: allow unsent-event -- sent by a tool\n"), []);
}

#[test]
fn unsent_event_and_undeclared_write_options_are_checked() {
    for (rule, option) in [("unsent-event", "listeners"), ("undeclared-write", "setters")] {
        assert!(refused(rule, &format!("options = {{ {option} = [\"\"] }}")).contains(option));
        assert!(refused(rule, "options = { other = 1 }").contains("other"));
    }
    assert!(refused("unsent-event", "options = { listeners = [] }").contains("listeners"));
}

const SCENE: &str = "fact open = false\nfact count: number = 0; text title = \"\"\nmodel rows: 4 {\n text label\n}\n\
                     prop size = 1\ntext toast.ago = \"now\"\n";

fn writes(logic: &str) -> Vec<usize> {
    scene_lines("undeclared-write", "", SCENE, logic)
}

#[test]
fn undeclared_write_every_form_is_found() {
    let logic = "text.a = \"\"\nfact[\"b\"] = 1\nmodel.c = {}\nfact.d += 1\ntext.e ..= \"x\"\n\
                 fact.f, fact.g = 1, 2\nif x then fact['h'] //= 2 end\ntext[\"toast.agoo\"] = \"\"\n\
                 local t = { run = function() fact.i = 1 end }\n";
    assert_eq!(writes(logic), [1, 2, 3, 4, 5, 6, 6, 7, 8, 9]);
}

#[test]
fn undeclared_write_is_told_once_by_name_and_file() {
    assert_eq!(writes("print(1)\nfact.a = 1\nfact.a = 2\ntext.a = \"\"\n"), [2]);
    let files = [("a.plm", SCENE), ("a.luau", "fact.a = 1\n"), ("b.luau", "\nfact.a = 1\n")];
    let found = found_in("undeclared-write", "", &files);
    assert_eq!(found, [("a.luau".to_owned(), 1), ("b.luau".to_owned(), 2)]);
}

#[test]
fn undeclared_write_declared_names_reads_and_texts_are_silent() {
    let logic = "fact.open = true\nfact.count += 1\ntext.title = \"\"\nmodel.rows = {}\n\
                 text[\"toast.ago\"] = \"\"\nif fact.a == 1 then end\nlocal x = fact.b\nprint(text.c, model.d)\n\
                 -- fact.e = 1\ns = \"fact.f = 1\"\ns = [[\nfact.g = 1\n]]\nlocal y = { fact.h, z = 1 }\n\
                 call(fact.i, k)\nhost.fact.j = 1\nmodel.rows[1].k = 2\nfact.l.m = 1\n";
    assert_eq!(writes(logic), []);
}

#[test]
fn undeclared_write_constant_of_the_file_is_read_as_the_name() {
    assert_eq!(writes("local X = \"a\"\nfact[X] = 1\n"), [2]);
    assert_eq!(writes("local X: string = 'a'\nlocal t = { X = 2 }\nfact[X] = 1\n"), [3]);
    assert_eq!(writes("local X = \"open\"\nfact[X] = true\n"), []);
    // A value reads the name that its own declaration hides; the name is told where it is written.
    assert_eq!(writes("local X = \"a\"\ndo local X = X fact[X] = 1 end\n"), [1]);
}

#[test]
fn undeclared_write_any_doubt_is_no_fault() {
    // A name built at run time: one doubt, on its write.
    for (logic, line) in [
        ("local X = \"a\"\nX = \"open\"\nfact[X] = 1\n", 3),
        ("local X = \"a\"\nlocal function f(X) fact[X] = 1 end\n", 2),
        ("local X = \"a\"\nX, y = 1, 2\nfact[X] = 1\n", 3),
        ("local X = \"a\" .. n\nfact[X] = 1\n", 2),
        ("fact[\"a\" .. n] = 1\n", 1),
        ("fact[n] = 1\n", 1),
        ("fact[`a{n}`] = 1\n", 1),
    ] {
        let files = [("a.plm", SCENE), ("a.luau", logic)];
        assert_eq!(
            faults_and_doubts("undeclared-write", &files),
            (places(&[]), places(&[("a.luau", line)])),
            "{logic}"
        );
    }
    // A name joined from names joined eight by eight: the search gives up.
    let joined = |level: usize| format!("local n{level} = {}\n", vec![format!("n{}", level - 1); 8].join(" .. "));
    let logic = format!("local n0 = \"x\"\n{}fact[n12] = 1\n", (1..13).map(joined).collect::<String>());
    let files = [("a.plm", SCENE), ("a.luau", logic.as_str())];
    assert_eq!(faults_and_doubts("undeclared-write", &files), (places(&[]), places(&[("a.luau", 14)])));
    // A root that the file binds itself is not the one of the engine.
    for logic in [
        "local fact = {}\nfact.a = 1\n",
        "local b, text = 1, {}\ntext.a = 1\n",
        "local function f(x: number, model) model.a = 1 end\n",
        "for _, fact in pairs(t) do fact.a = 1 end\n",
        "fact = {}\nfact.a = 1\n",
    ] {
        assert_eq!(writes(logic), [], "{logic}");
    }
    assert_eq!(found_in("undeclared-write", "", &[("a.luau", "fact.a = 1\n")]), []);
    let files = [("a.plm", "include \"gone.plm\"\nfact b = 1\n"), ("a.luau", "fact.a = 1\n")];
    assert_eq!(faults_and_doubts("undeclared-write", &files), (places(&[]), places(&[("a.plm", 1)])));
}

#[test]
fn undeclared_write_names_of_libraries() {
    let library = "library Theme {\n fact scale = 1\n text font\n}\n";
    let scene = "import \"lib.plm\" as T\nimport \"ui\"\nfact b = 1\n";
    let logic = "fact[\"Theme.scale\"] = 1\ntext[\"Theme.font\"] = \"\"\nfact[\"T.scale\"] = 1\nfact[\"Ui.a\"] = 1\n\
                 fact[\"Theme.scal\"] = 1\nfact[\"T.scal\"] = 1\nfact[\"Gone.a\"] = 1\n";
    let files = [("lib.plm", library), ("a.plm", scene), ("a.luau", logic)];
    let lines: Vec<usize> = found_in("undeclared-write", "", &files).into_iter().map(|(_, line)| line).collect();
    assert_eq!(lines, [5, 6, 7]);
    for scene in ["import \"gone.plm\"\n", "import \"gone.plm\" as Gone\n"] {
        let files = [("a.plm", scene), ("a.luau", "fact[\"Gone.a\"] = 1\n")];
        assert_eq!(faults_and_doubts("undeclared-write", &files), (places(&[]), places(&[("a.plm", 1)])), "{scene}");
    }
}

#[test]
fn undeclared_write_names_the_engine_makes_are_silent() {
    let scene = "service time as now\nimage cam = stream \"cam\"\nfact b = 1\n";
    let logic = "fact.locale = \"fr\"\nfact[\"screen.width\"] = 1\nfact[\"screens.count\"] = 1\ntext[\"screen.0.name\"] = \"\"\n\
                 fact[\"stream.cam.live\"] = true\nfact[\"camera.on\"] = true\nfact[\"list.pinned\"] = true\n\
                 fact[\"field.mentioning\"] = true\nfact[\"panel.screen.index\"] = 1\nfact[\"now.hour\"] = 1\n";
    assert_eq!(scene_lines("undeclared-write", "", scene, logic), []);
    assert_eq!(scene_lines("undeclared-write", "", scene, "fact[\"screen.widht\"] = 1\n"), [1]);
}

#[test]
fn undeclared_write_setters_are_those_of_the_option() {
    let logic = "local X = \"b\"\nsetFact(\"a\", 1)\nself:setFact(X, 1)\nself.setText(\"c\")\n\
                 self:setFact(\"open\", 1)\nself:setFact(\"d\" .. n, 1)\nself:setFact(name, 1)\n\
                 local function setFact(name, value) end\n";
    assert_eq!(writes(logic), []);
    let settings = "options = { setters = [\"setFact\", \"setText\"] }";
    // Lines 6 and 7 write a name built at run time: doubts.
    assert_eq!(scene_lines("undeclared-write", settings, SCENE, logic), [2, 3, 4, 6, 7]);
    let files = [("a.plm", SCENE), ("a.luau", logic)];
    let found = findings_in("undeclared-write", settings, &files);
    assert_eq!(found.iter().filter(|finding| finding.doubt).map(|finding| finding.line).collect::<Vec<_>>(), [6, 7]);
}

#[test]
fn undeclared_write_exception_is_silent() {
    assert_eq!(writes("-- pleamar-lint: allow undeclared-write -- made by a plugin\nfact.a = 1\n"), []);
}

#[test]
fn undeclared_write_pages_declare_their_fact() {
    let scene = "fact b = 1\n pages view {\n  page root \"Root\" { }\n  page look \"Look\" { }\n }\n";
    assert_eq!(scene_lines("undeclared-write", "", scene, "fact.view = \"look\"\nfact.viev = \"look\"\n"), [2]);
}

#[test]
fn undeclared_write_names_of_templates_match_what_they_can_make() {
    let scene = "repeat i in 0..4 {\n fact ws.$i.there = false\n prop smooth.$i = 0\n fact lamp$i = 0\n}\n";
    let logic = "fact[\"ws.3.there\"] = true\nfact[\"smooth.0\"] = 1\nfact.lamp2 = 1\n\
                 fact[\"ws.3.busy\"] = true\nfact[\"smoth.0\"] = 1\nfact.lam = 1\n";
    assert_eq!(scene_lines("undeclared-write", "", scene, logic), [2, 4, 5, 6]);
}

#[test]
fn undeclared_write_names_of_models_and_screens_are_silent() {
    let logic =
        "fact[\"rows.count\"] = 1\nfact[\"rows.total\"] = 1\nfact[\"screen.0.index\"] = 1\nfact[\"rows.cout\"] = 1\n";
    assert_eq!(writes(logic), [4]);
}

#[test]
fn undeclared_write_on_a_property_is_found() {
    assert_eq!(writes("fact.size = 2\n"), [1]);
}

#[test]
fn undeclared_write_names_of_another_scene() {
    let bar = "include \"part.plm\"\nscene Bar {\n fact volume = 3\n model rows: 4 {\n text label\n }\n}\n";
    let logic = "fact[\"Bar.volume\"] = 1\nfact[\"Bar.muted\"] = true\nfact[\"Bar.rows.count\"] = 1\n\
                 fact[\"Bar.volum\"] = 1\nfact[\"Baar.volume\"] = 1\n";
    for head in ["import", "uses"] {
        let scene = format!("{head} scene \"bar.plm\" as Bar\nscene Shell {{\n fact b = 1\n}}\n");
        let files = [("bar.plm", bar), ("part.plm", "fact muted = false\n"), ("a.plm", &scene), ("a.luau", logic)];
        let lines: Vec<usize> = found_in("undeclared-write", "", &files).into_iter().map(|(_, line)| line).collect();
        assert_eq!(lines, [4, 5], "{head}");
        let gone = format!("{head} scene \"gone.plm\" as Bar\nfact b = 1\n");
        let files = [("a.plm", gone.as_str()), ("a.luau", logic)];
        let expected = (places(&[("a.luau", 5)]), places(&[("a.plm", 1)]));
        assert_eq!(faults_and_doubts("undeclared-write", &files), expected, "{head}");
    }
}

#[test]
fn undeclared_write_hints_are_a_model() {
    let scene = "scene S {\n hints walk { keys: \"as\" }\n}\n";
    let logic = "model.walk = {}\nfact[\"walk.count\"] = 1\ntext[\"walk.0.key\"] = \"\"\nfact[\"walk.cout\"] = 1\n";
    assert_eq!(scene_lines("undeclared-write", "", scene, logic), [4]);
}

#[test]
fn undeclared_write_answers_on_a_file_being_written() {
    for start in ["local t = { f = function()", "run({ on = function(x, y)", "return { g(function() local t = {"] {
        let logic = format!("fact.b = 1\n{start}\nfact.x = 1\n");
        assert_eq!(scene_lines("undeclared-write", "", "fact b = 1\n", &logic), [3], "{start}");
    }
}

#[test]
fn undeclared_write_block_on_the_next_line_gives_the_engine_no_name() {
    let logic = "fact[\"w.count\"] = 1\nfact[\"skip.a\"] = 1\n";
    assert_eq!(scene_lines("undeclared-write", "", "fact b = 1\nwindows as w\n{ skip: x }\n", logic), [2]);
}

/// Faults then doubts of `unused-name` on the files.
fn unused(files: &[(&str, &str)]) -> (Places, Places) {
    faults_and_doubts("unused-name", files)
}

/// Lines of the faults of `unused-name` on one scene and its logic, doubts apart.
fn unused_lines(scene: &str, logic: &str) -> (Vec<usize>, Vec<usize>) {
    let (faults, doubts) = unused(&[("a.plm", scene), ("a.luau", logic)]);
    let lines = |places: Places| places.into_iter().map(|(_, line)| line).collect();
    (lines(faults), lines(doubts))
}

fn silent() -> (Vec<usize>, Vec<usize>) {
    (Vec::new(), Vec::new())
}

#[test]
fn unused_name_every_kind_is_found_on_its_declaration_with_kind_and_name() {
    let scene = "let gap = 8\nfact open = false\ncomponent Row() { box { w: 1 } }\nevent go\n";
    let found = findings_in("unused-name", "", &[("a.plm", scene)]);
    let told: Vec<(usize, &str, bool)> = found.iter().map(|one| (one.line, one.message.as_str(), one.doubt)).collect();
    assert_eq!(
        told,
        [
            (1, "`let gap` is declared and nothing cites it: remove it, or use it", false),
            (2, "`fact open` is declared and nothing cites it: remove it, or use it", false),
            (3, "`component Row` is declared and nothing cites it: remove it, or use it", false),
            (4, "`event go` is declared and nothing cites it: remove it, or use it", false),
        ]
    );
}

#[test]
fn unused_name_gives_one_doubt_by_missing_file_on_the_line_that_cites_it() {
    let scene = "import \"gone.plm\" as g\nmount \"far.plm\"\nlet a = 1\nlet b = 2\n// pleamar-lint: allow unused-name -- set by a script\nlet c = 3\nlet d = 4\nlet e = 5\n";
    // `a`, declared by both files, counts once.
    let found = findings_in("unused-name", "", &[("a.plm", scene), ("b.plm", "import \"gone.plm\"\nlet a = 1\n")]);
    let told: Vec<(usize, &str, bool)> = found.iter().map(|one| (one.line, one.message.as_str(), one.doubt)).collect();
    let tail = "is not among the files of the rule: 4 names are cited nowhere here (`a`, `b`, `d`…) and it may use them: does it?";
    let (gone, far) = (format!("`gone.plm` {tail}"), format!("`far.plm` {tail}"));
    assert_eq!(told, [(1, gone.as_str(), true), (2, far.as_str(), true)]);
}

#[test]
fn unused_name_cited_in_a_scene_is_silent() {
    for (declaration, citation) in [
        ("let gap = 8", "box { w: gap * 2 }"),
        ("fact n = 0", "text \"{n} items\" { }"),
        ("component Row() { box { } }", "Row()"),
        ("event go", "on go { quit }"),
        ("event go", "on press x { emit go }"),
        ("fact open = false", "on press x { open = true }"),
        ("fact open = false", "on press x { toggle open }"),
        ("fact open = false", "surface panel { open: open }"),
        ("fact mode: low | high = low", "box { show: mode.high == 1 }"),
        ("let tw[4]", "repeat i in 0..4 { box { w: tw[i] } }"),
        ("fact open.$i = false", "box { show: open.0 }"),
        ("fact open.0 = false", "repeat i in 0..2 { box { show: open.$i } }"),
        ("let w3 = 1", "repeat i in 0..4 { box { w: w$i } }"),
    ] {
        assert_eq!(unused_lines(&format!("{declaration}\n{citation}\n"), ""), silent(), "{declaration} {citation}");
    }
}

#[test]
fn unused_name_cited_through_a_surname_or_a_library_is_silent() {
    let library = "library Menu {\nlet gap = 2\ncomponent Row() { box { } }\n}\n";
    let scene = "import \"menu.plm\" as menu\nbox { w: Menu.gap }\nmenu.Row()\n";
    assert_eq!(unused(&[("a.plm", scene), ("menu.plm", library)]), (places(&[]), places(&[])));
    // A field of another thing is not the name.
    assert_eq!(unused_lines("let x = 1\nprop orb.x = 2\nbox { w: orb.x }\n", ""), (vec![1], vec![]));
    // Nor is the bare counter of a `repeat`, which could be any name.
    assert_eq!(unused_lines("let x = 1\nrepeat i in 0..2 { Row($i) }\n", ""), (vec![1], vec![]));
    // Nor is the key of a property.
    assert_eq!(unused_lines("let size = 1\nbox { size: 4 }\n", ""), (vec![1], vec![]));
}

#[test]
fn unused_name_counts_on_the_ends_of_line_inside_parentheses() {
    // On its own line, `size:` is a key, not the name.
    assert_eq!(unused_lines("let size = 3\nRow(\n    size: 4\n)\n", ""), (vec![1], vec![]));
    assert_eq!(unused_lines("let size = 3\nRow(\n    size\n)\n", ""), silent());
}

#[test]
fn unused_name_cited_as_the_member_of_a_row_is_silent() {
    for citation in ["text \"{rows[i].label}\" { }", "box { w: rows[i].label }"] {
        assert_eq!(unused_lines(&format!("let label = 1\n{citation}\n"), ""), silent(), "{citation}");
    }
}

#[test]
fn unused_name_cited_by_the_logic_in_a_word_or_a_text_is_silent() {
    for logic in ["fact.open = true", "fact[\"open\"] = true", "run(\"--say open\")", "local open = 1"] {
        assert_eq!(unused_lines("fact open = false\n", logic), silent(), "{logic}");
    }
    assert_eq!(unused_lines("fact orb.open = false\n", "x = fact.orb.open"), silent());
    assert_eq!(unused_lines("event go ->\n", "on(\"go\", f)"), silent());
}

#[test]
fn unused_name_cited_in_a_comment_only_is_found() {
    assert_eq!(unused_lines("fact open = false // open\n// open\n", "-- open\n--[[ open ]]\n"), (vec![1], vec![]));
}

#[test]
fn unused_name_that_only_cites_itself_is_found_and_a_fact_written_only_is_not() {
    let scene =
        "component Tree(n: number) { Tree(n - 1) }\nlet a = a + 1\nlet tw[2]\nrepeat i in 0..2 { tw[i] = tw[i] + 1 }\n";
    assert_eq!(unused_lines(scene, ""), (vec![1, 2, 3], vec![]));
    assert_eq!(unused_lines("fact seen = false\non press x { seen = true }\n", ""), silent());
}

#[test]
fn unused_name_that_the_logic_may_build_is_a_doubt() {
    for logic in [
        "fact[\"w\" .. n] = 1",
        "fact[`w{n}`] = 1",
        "local k = \"w\" .. n",
        "fact[string.format(\"w%d\", n)] = 1",
        "fact[n .. \"3\"] = 1",
    ] {
        assert_eq!(unused_lines("fact w3 = 0\n", logic), (vec![], vec![1]), "{logic}");
    }
    // A part held by a constant, a field of a class, or nothing known at all.
    for logic in [
        "local P = \"w\"\nfact[P .. n] = 1",
        "local END = \"3\"\nfact[n .. END] = 1",
        "local Keys = {}\nKeys.ROW = \"w\"\nfact[Keys.ROW .. n] = 1",
        "local Keys = {}\nKeys.END = \"3\"\nfact[n .. Keys.END] = 1",
        "fact[a .. b] = 1",
        "fact[`{a}{b}`] = 1",
    ] {
        assert_eq!(unused_lines("fact w3 = 0\n", logic), (vec![], vec![1]), "{logic}");
    }
    assert_eq!(unused_lines("fact w3 = 0\n", "local P = \"z\"\nfact[P .. n] = 1\nx = a .. b\n"), (vec![1], vec![]));
    assert_eq!(unused_lines("fact w3 = 0\n", "fact[\"z\" .. n] = 1\nprint(\"is \" .. n)\n"), (vec![1], vec![]));
    // The logic cannot reach a `let`.
    assert_eq!(unused_lines("let w3 = 0\n", "fact[\"w\" .. n] = 1"), (vec![1], vec![]));
}

#[test]
fn unused_name_that_a_file_not_given_may_use_is_a_doubt() {
    for cite in ["import \"gone.plm\"", "include \"gone.plm\"", "mount \"gone.plm\" Piece() as p"] {
        assert_eq!(unused_lines(&format!("{cite}\nlet gap = 8\np.x\n"), ""), (vec![], vec![1]), "{cite}");
    }
    // The library the engine carries reads no name of the scene.
    assert_eq!(unused_lines("import \"pleamar:ui\"\nlet gap = 8\n", ""), (vec![2], vec![]));
}

#[test]
fn unused_name_of_a_library_that_nothing_imports_is_one_doubt_by_file() {
    let library = "library Kit {\nlet a = 1\nlet b = 2\nlet c = 3\nlet d = 4\n}\n";
    let found = findings_in("unused-name", "", &[("kit.plm", library)]);
    let told: Vec<(usize, &str, bool)> = found.iter().map(|one| (one.line, one.message.as_str(), one.doubt)).collect();
    let message = "library `Kit` is imported by no file of the rule, and 4 of its names are cited nowhere here \
                   (`a`, `b`, `c`…): does another project use them?";
    assert_eq!(told, [(2, message, true)]);
    let scene = "import \"kit.plm\"\n";
    assert_eq!(unused(&[("a.plm", scene), ("kit.plm", "library Kit {\nlet a = 1\n}\n")]).0, places(&[("kit.plm", 2)]));
    let mounted = "mount \"kit.plm\" Piece() as p\n";
    let unit = "library Kit {\ncomponent Piece() { box { } }\nlet a = 1\n}\n";
    assert_eq!(unused(&[("a.plm", mounted), ("kit.plm", unit)]).0, places(&[("kit.plm", 3)]));
}

#[test]
fn unused_name_that_the_engine_uses_by_itself_is_silent() {
    let scene = "fact screens.count = 1\nfact pointer.pressure = 0\nfact self.active = true\nfact locale = en\n\
                 event shown ->\nevent key_down ->\nevent frame ->\n";
    assert_eq!(unused_lines(scene, ""), silent());
}

#[test]
fn unused_name_kinds_are_chosen_by_the_option() {
    let scene = "let gap = 8\nfact open = false\n";
    let settings = "options = { kinds = [\"fact\"] }";
    assert_eq!(found_in("unused-name", settings, &[("a.plm", scene)]), places(&[("a.plm", 2)]));
    assert!(refused("unused-name", "options = { kinds = [] }").contains("`kinds` is empty"));
    assert!(refused("unused-name", "options = { kinds = [\"prop\"] }").contains("unknown kind `prop`"));
    assert!(refused("unused-name", "options = { other = 1 }").contains("other"));
}

#[test]
fn unused_name_exception_is_silent() {
    let scene = "// pleamar-lint: allow unused-name -- set from outside\nfact open = false\n";
    assert_eq!(unused_lines(scene, ""), silent());
}

/// `(line, doubt)` of the findings of `suspicious-code` in `text`, with the `settings` of the rule.
fn suspicious(settings: &str, text: &str) -> Vec<(usize, bool)> {
    let toml = format!("[rules.suspicious-code]\nfiles = [\"*.luau\"]\n{settings}\n");
    let configuration = Configuration::parse(&toml).unwrap();
    let context = Context { known_rules: &["suspicious-code"], references: &[] };
    let mut findings = check_file("a.luau", text, &active_rules(&configuration), context);
    findings.sort();
    findings.into_iter().map(|one| (one.line, one.doubt)).collect()
}

const PARAMETERS: &str = "options = { unused_parameters = true }";

fn faults(lines: &[usize]) -> Vec<(usize, bool)> {
    lines.iter().map(|&line| (line, false)).collect()
}

fn questions(lines: &[usize]) -> Vec<(usize, bool)> {
    lines.iter().map(|&line| (line, true)).collect()
}

#[test]
fn suspicious_code_self_assignment_is_a_fault() {
    let text = "a = a\nself.x = self.x\na, b = a, c\nb, c = d, c\nt[i + 1].y = t[i + 1].y\n\
                function f() a = a end\nlocal t = { g = function() x.y = x.y end }\ny = 1 z = z\n";
    assert_eq!(suspicious("", text), faults(&[1, 2, 3, 4, 5, 6, 7, 8]));
}

#[test]
fn suspicious_code_other_assignments_are_silent() {
    let text = "local x = x\nlocal a, b = a, b\nlocal c: number = c\nconst d = d\nt[f()] = t[f()]\n\
                t[o:key()] = t[o:key()]\nt[f\"k\"] = t[f\"k\"]\nlocal u = { a = a, b = b }\na = a + 1\n\
                a = a.b\na = a(1)\na = a\n  .. \"x\"\na, b = b, a\na += a\nfor i = i, 10 do print(i) end\n\
                self.x = other.x\nt[1] = t[2]\nlocal s = \"a = a\" -- a = a\nlocal w = [[\na = a\n]]\n\
                call({ n = 1, a = a }, a)\na, b = c\nlocal e, a = 1, 2\ntype P<a = a> = a\n";
    assert_eq!(suspicious("", text), []);
}

#[test]
fn suspicious_code_typed_declaration_is_silent() {
    let text = "local x: Foo | nil = nil\nlocal f: () -> nil = nil\nlocal v: A & B = B\nlocal y: M.T, z: A | nil = 1, nil\n\
                local g: (a: number) -> (A | nil) = nil\nlocal u: { k: A } | B = B\n";
    assert_eq!(suspicious("", text), []);
    // The statement after a declaration is judged.
    let after = "local a: number\na = a\nlocal b\nb = b\nlocal c: A | nil c = c\n";
    assert_eq!(suspicious("", after), faults(&[2, 4, 5]));
}

#[test]
fn suspicious_code_empty_block_names_its_own_word() {
    let text = "if a then b() elseif if c then d else e then end\nif if c then d elseif g then h else e then end\n";
    let found = findings_in("suspicious-code", "", &[("a.luau", text)]);
    let told: Vec<bool> = found.iter().map(|one| one.message.starts_with("empty `elseif`")).collect();
    assert_eq!(told, [true, false]);
}

#[test]
fn suspicious_code_empty_block_is_a_fault() {
    let text = "if a then\nend\nif a then b() elseif c then\nelse b() end\nif a then b() else\nend\n\
                for i = 1, 3 do\nend\nwhile a do end\nrepeat\nuntil a\nfor k in pairs(t) do end\n";
    assert_eq!(suspicious("", text), faults(&[1, 3, 5, 7, 9, 10, 12]));
}

#[test]
fn suspicious_code_block_with_a_comment_or_that_is_not_a_fault() {
    let text = "if a then\n  -- nothing to do\nend\nfor i = 1, 3 do --[[ wait ]] end\nwhile f() do -- spin\nend\n\
                repeat\n  -- poll\nuntil a\nlocal function f() end\ndo end\nlocal v = if a then b else c\n\
                local s = \"if a then end\"\n-- while a do end\nlocal w = `{a} do end`\nif a then b() end\n";
    assert_eq!(suspicious("", text), []);
}

#[test]
fn suspicious_code_self_comparison_is_a_doubt() {
    let text = "if a == a then b() end\nlocal n = x.y ~= x.y\nlocal m = t[i] == t[i] and 1\nf(a == a, 2)\n\
                local o = not b or a == a\nlocal p = b and x.y == x.y\n";
    assert_eq!(suspicious("", text), questions(&[1, 2, 3, 4, 5, 6]));
}

#[test]
fn suspicious_code_usual_test_of_not_a_number_is_silent() {
    let text = "if v ~= v then v = 0 end\nif not n or n ~= n or n < 0 then return end\n\
                local o = type(v) == \"number\" and v == v\nlocal p = v == v and v < 9\n\
                local q = x and y and x == x and y == y and x < 9\n";
    assert_eq!(suspicious("", text), []);
}

#[test]
fn suspicious_code_priorities_are_respected() {
    let text = "local p = a + b == b\nlocal q = x.a == a\nlocal r = a == a + 1\nlocal s = -a == a\n\
                local t = not a == a\nlocal u = a == a.b\nlocal v = f() == f()\nlocal w = a == a()\n\
                local x = #a == a\nlocal y = c .. a == a\nlocal z = a == a ^ 2\nlocal k = \"a == a\" -- a == a\n\
                local l = true == true\n";
    assert_eq!(suspicious("", text), []);
    // The engine refuses this one: the only doubt is that the file is not read whole.
    assert_eq!(suspicious("", "local l = 1\nlocal m = x:a == a\n"), questions(&[2]));
}

#[test]
fn suspicious_code_division_by_zero_is_a_doubt() {
    let text = "local a = x / 0\nlocal b = x // 0.0\nlocal c = x % 0x0\nx /= 0\nlocal d = x / -0\n";
    assert_eq!(suspicious("", text), questions(&[1, 2, 3, 4, 5]));
}

#[test]
fn suspicious_code_division_by_another_number_is_silent() {
    let text = "local a = x / 10\nlocal b = x % 0.5\nlocal c = 0 / x\nlocal d = x / 0 ^ 2\n\
                local e = \"x / 0\" -- x / 0\nlocal f = x / 0x10\n";
    assert_eq!(suspicious("", text), []);
}

#[test]
fn suspicious_code_parameters_are_not_read_by_default() {
    assert_eq!(suspicious("", "local function f(a) end\n"), []);
}

#[test]
fn suspicious_code_unused_parameter_after_the_last_used_is_a_fault() {
    let text = "local function f(a, b, c) return b end\nlocal g = function(x) end\nfunction C:m(y: number)\n\
                return `y {self}`\nend\nfunction h(v)\n  v = 1\nend\nfunction i(w)\n  local t = { w = 1 }\n\
                \x20 return t.w\nend\n";
    assert_eq!(suspicious(PARAMETERS, text), faults(&[1, 2, 3, 6, 9]));
}

#[test]
fn suspicious_code_used_or_marked_parameter_is_silent() {
    let text = "local function f(a, b) return b end\nlocal function g(_x, ...) end\nfunction C:m() end\n\
                local function h(x) local x = x or 1 return x end\nlocal function i(y) return `v {y}` end\n\
                local function j(z) return function() return z end end\nlocal function k(t) t.a = 1 end\n\
                local function l(n)\n  for i = 1, n do print(i) end\nend\nlocal function m(o) o += 1 end\n\
                local function p(q)\n  local q = math.max(\n    q, 0)\n  return q\nend\n\
                type F = (a: number) -> ()\nlocal function r(s)\n  local s = ready and\n    s or 1\n  return s\nend\n\
                local function t(u)\n  local u = function() v() return u end\n  return u\nend\n";
    assert_eq!(suspicious(PARAMETERS, text), []);
}

#[test]
fn suspicious_code_exception_is_silent() {
    let text = "-- pleamar-lint: allow suspicious-code -- NaN test\nif a.b ~= a.b then b() end\n";
    assert_eq!(suspicious("", text), []);
    assert!(refused("suspicious-code", "options = { other = 1 }").contains("other"));
}

#[test]
fn suspicious_code_list_of_values_stops_with_its_statement() {
    let text = "combo, scene, cmd = line:match(x)\nif not combo then combo, scene, cmd = line:match(y) end\n\
                a, b = c\nprint(d)\nfoo.a, b = 1, 2\ne, f = g\nh, f, i = 1, 2, 3\n";
    assert_eq!(suspicious("", text), []);
    let values = "a, b = if c then 1 else 2, b\nd, e = f(x) or {}, e\n";
    assert_eq!(suspicious("", values), faults(&[1, 2]));
}

#[test]
fn suspicious_code_values_that_end_with_an_interpolated_text_are_bounded() {
    let text = "a, b = `{x}`, b\na, b = `v {f(`{y}`)} é`, b\na, b = b .. `{x}`, c\n";
    assert_eq!(suspicious("", text), faults(&[1, 2]));
    let hidden = "local function f(p) local p = `{1}` print(p) end\n";
    assert_eq!(suspicious(PARAMETERS, hidden), faults(&[1]));
    let read =
        "local function f(p) local p = `{p}` print(p) end\nlocal function g(q) local q = `{1}`, q print(q) end\n";
    assert_eq!(suspicious(PARAMETERS, read), []);
}

#[test]
fn suspicious_code_missing_bracket_is_one_doubt() {
    for (text, line) in [("local a = {}\na[1 = 2\n", 2), ("x = 1\nlocal b = a[1 == a[1\n", 2), ("a[1, b = a[1, b\n", 1)]
    {
        assert_eq!(suspicious("", text), questions(&[line]), "{text}");
    }
}

#[test]
fn suspicious_code_reads_through_line_breaks_and_comments() {
    let text = "a.b -- first\n  .c = a\n  .b --[[ second ]] .c\nd,\n  e = f(function() e = 1 end), -- third\n  e\n\
                if g[1]\n  ==\n  g[1] then h() end\n";
    assert_eq!(suspicious("", text), [(1, false), (5, false), (8, true)]);
}

#[test]
fn suspicious_code_reads_what_is_nested() {
    let text = "local t = { f = function() local u = { v = function(w) w.x, y = w.x, 1 end } end }\n\
                local z = { [a == a] = b, c = { d.e ~= d.e } }\nf()[1], e = 2, e\n";
    assert_eq!(suspicious("", text), [(1, false), (2, true), (2, true)]);
}

#[test]
fn whitespace_tabs_inside_a_luau_long_text_are_its_content() {
    let text = "local css = [[\nbody {\n\tcolor: red;\n}\n]]\nlocal t = [==[\n\ta\t]==]\nreturn css, t\n";
    assert_eq!(found("menu.luau", text), []);
}

#[test]
fn whitespace_beside_a_luau_long_text_is_still_found() {
    // A tab in code on the line that opens or closes the text, a comment block, a trailing space
    // inside the text (it is what `--fix` leaves and says).
    let text = "\tlocal a = [[x\ny]]\t\n--[[\n\tnote\n]]\nlocal b = [[z \n]]\n";
    assert_eq!(found("menu.luau", text), [(1, "whitespace"), (2, "whitespace"), (4, "whitespace"), (6, "whitespace")]);
    // A tab that ends a line of the text, as with `tabs = true`.
    assert_eq!(found("menu.luau", "return [[\n\ta\t\n]]\n"), [(2, "whitespace")]);
}

#[test]
fn whitespace_brackets_of_a_shell_script_open_no_long_text() {
    assert_eq!(found("bin/run.sh", "x=[[\n\techo a\n]]\n"), [(2, "whitespace")]);
}

#[test]
fn captured_name_reads_the_line_that_follows_an_event_of_the_logic() {
    let text = "component C() {\n prop n = 1\n box { w: n }\n}\ncomponent P() {\n event done ->\n let n = 2\n C()\n}\n";
    assert_eq!(captured(text), [3]);
}
