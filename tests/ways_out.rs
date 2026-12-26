//! The ways out told under a call that goes against the layers, and under a shape drawn again: one that
//! cannot be is not told, and the exception is always the last.

mod common;

#[path = "common/repository.rs"]
mod repository;

use repository::Project;

const CONFIG: &str = ".pleamar-lint/config.toml";

const ORDERED: &str = "[rules.layer-call]\nfiles = [\"**/*.plm\"]\n\n[[rules.layer-call.options.orders]]\n\
                       folder = \"v\"\nstages = [\"low\", \"high\"]\n";

const CARD: &str =
    "library Cards {\n    component Card(size) {\n        box { size: size, size; color: #ffffff }\n    }\n}\n";
const ROW: &str = "library Rows {\n    component Row(size) {\n        Card(size: size)\n    }\n}\n";
const SCENE: &str = "import \"v/high/card.plm\"\nimport \"v/low/row.plm\"\nscene S {\n    surface { size: 100, 100 }\n    \
                     Row(size: 10)\n}\n";

const MOVED: &str = "move `Card` to `v/low/row.plm`";
const RAISED: &str = "call `Card` where `Row` is called";
const KEPT: &str =
    "keep it, with this comment above it and your reason at the end: `// pleamar-lint: allow layer-call -- `";

/// `Row`, which is low, calls `Card`, which is high: the files changed by `changes`.
fn project(name: &str, changes: &[(&str, &str)]) -> Project {
    let mut files = vec![("v/high/card.plm", CARD), ("v/low/row.plm", ROW), ("s.plm", SCENE), (CONFIG, ORDERED)];
    for change in changes {
        files.retain(|(path, _)| path != &change.0);
        files.push(*change);
    }
    Project::new(name, &files)
}

/// The whole output, and the ways out under its findings.
fn ways(project: &Project) -> (String, Vec<String>) {
    let (code, output) = project.run(&["--all", "--each"]);
    assert_eq!(code, 1, "{output}");
    let first = output.lines().position(|line| line.contains("v/low/row.plm:3: layer-call: "));
    let first = first.unwrap_or_else(|| panic!("no finding: {output}"));
    let told = output.lines().skip(first + 1).map_while(|line| line.strip_prefix("  option: "));
    let told = told.map(str::to_owned).collect();
    (output, told)
}

/// Which of the ways are told: the move, the call from above, the exception.
fn kinds(name: &str, changes: &[(&str, &str)]) -> (bool, bool, bool) {
    let (output, told) = ways(&project(name, changes));
    let has = |start: &str| told.iter().any(|way| way.starts_with(start));
    assert_eq!(told.last().map(|last| last.starts_with(KEPT.trim_end())), Some(true), "{output}");
    (has(MOVED), has(RAISED), has(KEPT.trim_end()))
}

#[test]
fn a_call_up_tells_its_three_ways_out_and_the_exception_last() {
    let (output, told) = ways(&project("ways-three", &[]));
    assert_eq!(told.len(), 3, "{output}");
    assert!(told[0].starts_with(MOVED) && told[0].ends_with("where all it uses is seen"), "{output}");
    assert!(told[1].starts_with(RAISED) && told[1].contains("(`s.plm:5`)"), "{output}");
    assert!(told[1].contains("not checked: "), "{output}");
    assert!(told[2].starts_with(KEPT.trim_end()), "{output}");
}

#[test]
fn what_is_called_does_not_move_when_it_calls_what_is_above() {
    let card = "library Cards {\n    component Card(size) {\n        Mark(size: size)\n    }\n    component Mark(size) \
                {\n        box { size: size, size }\n    }\n}\n";
    assert_eq!(kinds("ways-calls", &[("v/high/card.plm", card)]), (false, true, true));
}

#[test]
fn what_is_called_does_not_move_when_it_reads_what_stays_above() {
    let card = "library Cards {\n    let EDGE = 4\n    component Card(size) {\n        box { size: EDGE, size }\n    \
                }\n}\n";
    assert_eq!(kinds("ways-reads", &[("v/high/card.plm", card)]), (false, true, true));
    // A spring, and a hole of a text, are read too.
    let card = "library Cards {\n    spring quick = 100, 10\n    component Card(size) {\n        box { size: size ~quick, size }\n    }\n}\n";
    assert_eq!(kinds("ways-spring", &[("v/high/card.plm", card)]), (false, true, true));
    let card = "library Cards {\n    let TITLE = \"a\"\n    component Card(size) {\n        text \"{TITLE}\" { at: 0, 0; size: size }\n    }\n}\n";
    assert_eq!(kinds("ways-hole", &[("v/high/card.plm", card)]), (false, true, true));
}

#[test]
fn what_is_called_does_not_move_with_a_path_that_it_writes() {
    let card = "library Cards {\n    component Card(size) {\n        image logo = file \"logo.svg\"\n        box { size: size, size }\n    }\n}\n";
    assert_eq!(kinds("ways-path", &[("v/high/card.plm", card)]), (false, true, true));
}

#[test]
fn what_is_called_does_not_move_where_its_name_is_taken() {
    let other = "library Others {\n    let Card = 3\n}\n";
    assert!(!kinds("ways-taken", &[("v/low/other.plm", other)]).0);
}

#[test]
fn what_reads_the_state_of_the_scene_does_not_move() {
    let scene = "import \"v/high/card.plm\"\nimport \"v/low/row.plm\"\nscene S {\n    surface { size: 100, 100 }\n    fact isOpen = \
                 false\n    Row(size: 10)\n}\n";
    let card = "library Cards {\n    component Card(size) {\n        box { size: isOpen ? size : 0, size }\n    }\n}\n";
    assert!(!kinds("ways-state", &[("s.plm", scene), ("v/high/card.plm", card)]).0);
}

#[test]
fn the_call_is_not_raised_to_a_caller_that_is_too_low() {
    let list = "library Lists {\n    component List(size) {\n        Row(size: size)\n    }\n}\n";
    let scene = SCENE.replace("scene S", "import \"v/low/list.plm\"\nscene S").replace("Row(", "List(");
    assert_eq!(kinds("ways-low", &[("v/low/list.plm", list), ("s.plm", &scene)]), (true, false, true));
}

#[test]
fn the_call_is_not_raised_when_nothing_calls_the_caller() {
    let scene = SCENE.replace("    Row(size: 10)\n", "");
    assert_eq!(kinds("ways-uncalled", &[("s.plm", &scene)]), (true, false, true));
}

#[test]
fn a_call_that_is_already_allowed_tells_nothing() {
    let row = ROW.replace(
        "        Card",
        "        // pleamar-lint: allow layer-call -- the only one with this look\n        Card",
    );
    let (code, output) = project("ways-allowed", &[("v/low/row.plm", &row)]).run(&["--all", "--each"]);
    assert_eq!(code, 0, "{output}");
    assert!(!output.contains("move `Card`"), "{output}");
}

#[test]
fn an_exception_copied_as_told_still_asks_for_its_reason() {
    let row = ROW.replace("        Card", "        // pleamar-lint: allow layer-call -- \n        Card");
    let (code, output) = project("ways-reason", &[("v/low/row.plm", &row)]).run(&["--all", "--each"]);
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("reason"), "{output}");
}

#[test]
fn a_stage_without_a_place_tells_no_way_out() {
    let configuration = ORDERED.replace("\"low\", \"high\"", "\"low\", \"other\"");
    let (code, output) = project("ways-unplaced", &[(CONFIG, &configuration)]).run(&["--all", "--each"]);
    assert_eq!(code, 1, "{output}");
    assert!(output.contains("has no place in the written order"), "{output}");
    assert!(!output.contains("keep it"), "{output}");
}

#[test]
fn two_runs_tell_the_same_ways_out() {
    let project = project("ways-twice", &[]);
    let cache = project.0.join(".cache");
    let run = || project.run_with(&[("XDG_CACHE_HOME", &cache)], &["--all", "--each"]);
    let first = run();
    assert_eq!(first.0, 1, "{}", first.1);
    assert!(first.1.contains(MOVED), "{}", first.1);
    assert_eq!(first, run());
}
