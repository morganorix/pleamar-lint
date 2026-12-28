//! `syntax`: what is badly written in a file is told with its place, what is wrong and what to write instead.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::core::luau::tree::Tree;
use repository::Project;

const CONFIG: &str = ".pleamar-lint/config.toml";

/// One rule on each file; it finds nothing in these texts.
const SPACES: &str = "[rules.whitespace]\nfiles = [\"**\"]\n";

/// A scene whose third line opens a `(` that nothing closes.
const OPENED: &str = "scene Bar {\n    surface { size: 100, 30 }\n    let gap = (4 + 2\n}\n";
const CLOSED: &str = "scene Bar {\n    surface { size: 100, 30 }\n    let gap = (4 + 2)\n}\n";

/// The place told is the last statement read before the missing `end`: the marker is above it.
const MARKER: &str = "-- pleamar-lint: allow syntax -- a text cut on purpose";

/// A logic without the `end` of its function.
const UNENDED: &str = "local function f()\n    return 1\n";

fn first(text: &str) -> (usize, usize, String) {
    let tree = Tree::read(text);
    let fault = tree.faults().first().unwrap();
    (fault.line, fault.column, fault.what.clone())
}

fn assert_first(text: &str, line: usize, column: usize, what: &str) {
    assert_eq!(first(text), (line, column, what.to_owned()), "{text}");
}

#[test]
fn what_opens_and_is_not_closed_is_told_where_it_opens() {
    assert_first(
        "a = 1\nf(1, 2\nlocal y = 3\n",
        2,
        2,
        "expected `)` to close function call: write the `)` that is missing after what opens here",
    );
    assert_first(
        "a[1 = 2\n",
        1,
        2,
        "expected `]` to close index expression: write the `]` that is missing after what opens here",
    );
    let (line, _, what) = first("function f()\n  if a then\n    b()\nend\n");
    assert_eq!(line, 2);
    assert!(what.ends_with(": write the `end` that is missing after the statement that starts here"), "{what}");
}

#[test]
fn a_missing_word_is_named() {
    assert_first("if a b() end\n", 1, 6, "expected `then` after condition: write the missing `then` before `b`");
    assert_first("local x =\n", 1, 9, "expected an expression: write it near `=`");
}

#[test]
fn what_is_in_excess_is_told() {
    let (line, column, what) = first("local function f() return end\nend\n");
    assert_eq!((line, column), (2, 1));
    assert!(what.ends_with(": `end` goes with nothing before it: remove it, or write what it goes with"), "{what}");
    let (line, _, what) = first("return 1\nlocal a = 2\n");
    assert_eq!(line, 2);
    assert!(what.ends_with("move it above, or remove it"), "{what}");
}

#[test]
fn a_badly_written_word_is_told() {
    assert_first("a = \"x\nb = 1\n", 1, 5, "unclosed string: write its closing quote");
    assert_first("--[[ x\n", 1, 1, "unclosed comment: write its closing `]]`");
    assert_first("a = 1\nx != y\n", 2, 3, "unexpected character !: write `not`, or `~=` for \"different from\"");
}

#[test]
fn the_end_of_the_file_is_told_on_its_last_line() {
    let (line, column, what) = first("a = 1\nxé\n");
    assert_eq!((line, column), (2, 2), "{what}");
    assert_eq!(first("x\n").0, 1);
}

#[test]
fn a_scene_badly_written_is_a_critical_fault() {
    let project = Project::new("syntax-scene", &[("bar.plm", OPENED), (CONFIG, SPACES)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    let told = "critical:\nbar.plm:3: syntax: column 15: this `(` is not closed: write the `)` that is missing after it; the engine refuses the scene\n";
    assert!(shown.starts_with(told), "{shown}");
    // The same answer comes back from the cache, and from the retry of what failed.
    assert_eq!(project.run(&["--all"]), (code, shown.clone()));
    let (again, retried) = project.run_with(&[("LINT_FAILURES", std::path::Path::new("1"))], &["--all"]);
    assert_eq!(again, 1, "{retried}");
    assert!(retried.starts_with(told), "{retried}");
    project.write("bar.plm", CLOSED);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
}

/// Two `}` of `{{W}}` close the blocks around it: the last one of the file closes nothing, far from the cause.
#[test]
fn a_template_is_told_as_one_where_its_first_blank_is() {
    let template = "scene Bar {\n    surface { size: {{W}}, {{ height }} }\n}\n";
    let project = Project::new("syntax-template", &[(CONFIG, SPACES), ("a.plm", template)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!((code, shown.matches("syntax").count()), (1, 1), "{shown}");
    assert!(shown.contains("a.plm:2") && shown.contains("column 21: `{{W}}` is a blank"), "{shown}");
    assert!(shown.contains("`ignore` in the `[project]` table") && !shown.contains("closes nothing"), "{shown}");

    project.write(CONFIG, &format!("[project]\nignore = [\"a.plm\"]\n{SPACES}"));
    assert_eq!(project.run(&["--all"]).0, 0);
}

/// Outside a value its brackets are balanced: nothing else would be told, and the engine stops on it.
#[test]
fn a_blank_is_told_wherever_it_is() {
    for text in [
        "scene {{NAME}} {\n}\n",
        "scene A {\n    when {{ON}} {\n    }\n}\n",
        "scene A {\n    let W = {{W}}\n}\n",
        "scene A {\n    Box({{W}}, 3)\n}\n",
        "scene A {\n    {{BODY}}\n}\n",
        "scene A {\n    on press z {{ACTION}}\n}\n",
    ] {
        let project = Project::new("syntax-blank", &[(CONFIG, SPACES), ("a.plm", text)]);
        let (code, shown) = project.run(&["--all"]);
        assert!(code == 1 && shown.matches("syntax").count() == 1 && shown.contains("is a blank"), "{text}{shown}");
    }
    let real = "scene A {\n    text \"some {{braces}}\" { }\n    // {{NAME}}\n    group { group { } }\n}\n";
    let project = Project::new("syntax-braces", &[(CONFIG, SPACES), ("a.plm", real)]);
    assert_eq!(project.run(&["--all"]).0, 0);
    // A brace typed twice holds no name.
    let doubled = "scene A {\n    group {{ x: 1 }}\n}\n";
    let project = Project::new("syntax-doubled", &[(CONFIG, SPACES), ("a.plm", doubled)]);
    assert!(!project.run(&["--all"]).1.contains("is a blank"));
}

#[test]
fn a_brace_in_excess_is_not_taken_for_a_template() {
    for text in [
        "scene Bar {\n    text { value: \"{{W}}\" }\n}\n}\n",
        "scene Bar {\n    }\n}\nscene B {\n    surface { size: {{W}}, 3 }\n}\n",
    ] {
        let project = Project::new("syntax-excess", &[(CONFIG, SPACES), ("a.plm", text)]);
        let (code, shown) = project.run(&["--all"]);
        assert!(code == 1 && shown.contains("closes nothing") && !shown.contains("is a blank"), "{shown}");
    }
}

#[test]
fn a_logic_badly_written_is_a_question() {
    let project = Project::new("syntax-logic", &[("bar.luau", UNENDED), (CONFIG, SPACES)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.starts_with("to verify (critical): bar.luau:2: syntax: column 5: "), "{shown}");
    assert!(shown.contains("write the `end` that is missing"), "{shown}");
}

#[test]
fn an_exception_silences_it_and_is_told_when_useless() {
    let marked = format!("local function f()\n{MARKER}\n    return 1\n");
    let project = Project::new("syntax-exception", &[("bar.luau", &marked), (CONFIG, SPACES)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(!shown.contains("syntax"), "{shown}");
    project.write("bar.luau", &format!("{marked}end\n"));
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("bar.luau:2: exception: exception for `syntax` silences no fault: remove it"), "{shown}");
}

#[test]
fn no_rule_takes_its_name() {
    let settings = "[rules.syntax]\nkind = \"whitespace\"\nfiles = [\"**\"]\n";
    let project = Project::new("syntax-name", &[("bar.luau", "local x = 1\n"), (CONFIG, settings)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("syntax"), "{shown}");
}

#[test]
fn a_fault_of_a_scene_that_is_allowed_hides_no_other() {
    let allowed = OPENED.replace("(4 + 2", "(4 + 2 // pleamar-lint: allow syntax -- cut on purpose");
    let project = Project::new("syntax-second", &[("bar.plm", &allowed), (CONFIG, SPACES)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    project.write("bar.plm", &format!("{allowed}}}\n"));
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("bar.plm:5: syntax: column 1: this `}` closes nothing"), "{shown}");
}

#[test]
fn a_baseline_never_notes_it() {
    let project = Project::new("syntax-baseline", &[("bar.plm", OPENED), ("a.plm", "a: 1 \n"), (CONFIG, SPACES)]);
    project.run(&["--all", "--write-baseline"]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("bar.plm:3: syntax: "), "{shown}");
    assert!(!shown.contains("whitespace: "), "{shown}");
}

#[test]
fn a_text_left_open_is_told_rather_than_the_brackets_it_swallows() {
    let scene = "scene A {\n    row { text(\"abc) }\n}\n";
    let project = Project::new("syntax-swallowed", &[("bar.plm", scene), (CONFIG, SPACES)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("bar.plm:2: syntax: column 16: this text is not closed"), "{shown}");
}

#[test]
fn a_colour_with_other_letters_is_told() {
    let project = Project::new("syntax-colour", &[("bar.plm", "a: #fffz\n"), (CONFIG, SPACES)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("`#fffz` is no colour"), "{shown}");
}
