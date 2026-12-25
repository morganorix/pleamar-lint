//! `--structure`: the second step, which makes a component of a copied drawing.

mod common;

use common::text;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-components-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for (path, content) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        Self(root)
    }

    fn told(&self, arguments: &[&str]) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).args(arguments).arg(&self.0).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    }

    fn map(&self) -> String {
        self.told(&["--structure"])
    }

    fn content(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.0.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    found.insert(path.clone(), fs::read(path).unwrap());
                }
            }
        }
        found
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn scene(body: &str) -> String {
    format!("scene App {{\n{body}}}\n")
}

/// `count` rounded boxes of `size`, each at its own place.
fn cards(count: usize, size: &str) -> String {
    cards_from(0, count, size)
}

/// The same, `down` pixels lower: two sizes at different places are not layers of one drawing.
fn cards_from(down: usize, count: usize, size: &str) -> String {
    let mut found = String::new();
    for number in 0..count {
        writeln!(found, "  box {{ at: {number}, {}; size: {size}; corner: 16 }}", down + number * 90).unwrap();
    }
    found
}

fn map_of(name: &str, files: &[(&str, &str)]) -> String {
    Project::new(name, files).map()
}

fn run(name: &str, body: &str) -> String {
    map_of(name, &[("app.plm", &scene(body))])
}

/// The second step, from its title to the part about the drawings.
fn step(map: &str) -> &str {
    let start = map.find("\ninstruction, step 2").unwrap_or_else(|| panic!("{map}"));
    let end = map.find("\ngeneric components of the project").unwrap_or_else(|| panic!("{map}"));
    map.get(start..end).unwrap_or_else(|| panic!("{map}"))
}

fn has_step_two(map: &str) -> bool {
    map.contains("\ninstruction, step 2")
}

/// A component that two components call, hence generic, which draws a shape of its own.
const GENERIC: &str = "  component Dot() {\n    size: 4, 4\n    ellipse { at: 2, 2; radius: 2 }\n  }\n  component One() { Dot() }\n  component Two() { Dot() }\n  One()\n  Two()\n";

#[test]
fn the_second_step_waits_for_the_first() {
    let colours = "  box { at: 0, 0; size: 1, 1; color: #abcdef }\n".repeat(3);
    let map = run("first", &(colours + &cards(3, "456, 64")));
    assert!(map.contains("instruction, step 1"), "{map}");
    assert!(!has_step_two(&map), "{map}");
    assert!(map.contains("their step comes after step 1"), "{map}");
}

#[test]
fn the_second_step_follows_when_the_values_are_settled() {
    let map = run("settled", &cards(3, "456, 64"));
    assert!(step(&map).contains("make a component of each copied drawing"), "{map}");
    assert!(!map.contains("their step comes after step 1"), "{map}");
    assert!(!map.contains("nothing to propose"), "{map}");
}

#[test]
fn nothing_copied_gives_no_second_step() {
    let map = run("nothing", &cards(2, "456, 64"));
    assert!(!has_step_two(&map), "{map}");
    assert!(map.contains("nothing to propose"), "{map}");
}

#[test]
fn a_scene_set_aside_is_never_in_the_step() {
    let files = [("app.plm", scene(&cards(1, "8, 8"))), ("tests/t.plm", scene(&cards(3, "456, 64")))];
    let files: Vec<(&str, &str)> = files.iter().map(|(path, body)| (*path, body.as_str())).collect();
    assert!(!has_step_two(&map_of("aside", &files)));
    // Alone, the scene is the project: as for the values, it is judged.
    let body = scene(&cards(3, "456, 64"));
    assert!(has_step_two(&map_of("only-aside", &[("tests/t.plm", &body)])));
}

#[test]
fn a_component_that_draws_it_is_called_or_completed() {
    let card = "  component Card() {\n    size: 10, 10\n    box { at: 0, 0; size: 456, 64; corner: 16 }\n  }\n";
    let calls = "  component One() { Card() }\n  component Two() { Card() }\n  One()\n  Two()\n";
    let map = run("candidate", &format!("{card}{calls}{}", cards(3, "456, 64")));
    let found = step(&map);
    assert!(found.contains("call `Card` (app.plm:2"), "{map}");
    assert!(found.contains("with a default value that keeps its current callers as they are"), "{map}");
    assert!(!found.contains("several components draw"), "{map}");
}

#[test]
fn several_candidates_are_a_question_and_the_most_called_is_the_default() {
    let component = |name: &str| {
        format!("  component {name}() {{\n    size: 10, 10\n    box {{ at: 0, 0; size: 456, 64; corner: 16 }}\n  }}\n")
    };
    let calls = "  component One() {\n    Card()\n    Tile()\n  }\n  component Two() {\n    Card()\n    Tile()\n  }\n  component Three() { Tile() }\n  One()\n  Two()\n  Three()\n";
    let map = run("two", &format!("{}{}{calls}{}", component("Card"), component("Tile"), cards(3, "456, 64")));
    let found = step(&map);
    assert!(found.contains("several components draw"), "{map}");
    assert!(found.contains("Default: `Tile`, the most called"), "{map}");
}

#[test]
fn a_shared_component_that_reads_state_is_never_said_generic() {
    let row = "  fact wifi = 0\n  component WifiRow() {\n    size: 10, 10\n    box { at: 0, 0; size: 456, 64; corner: 16; show: wifi }\n  }\n  component One() { WifiRow() }\n  component Two() { WifiRow() }\n  One()\n  Two()\n";
    let map = run("wifi", &format!("{row}{}", cards(3, "456, 64")));
    let found = step(&map);
    assert!(found.contains("`WifiRow` (app.plm:3, shared, reads wifi)"), "{map}");
    assert!(!found.contains("WifiRow is generic"), "{map}");
}

#[test]
fn a_new_component_goes_where_the_generic_ones_are() {
    let kit = "library Kit {\n  component Dot() {\n    size: 4, 4\n    ellipse { at: 2, 2; radius: 2 }\n  }\n}\n";
    let calls = "  component One() { Dot() }\n  component Two() { Dot() }\n  One()\n  Two()\n";
    let app = format!("import \"parts/kit.plm\"\n{}", scene(&format!("{calls}{}", cards(3, "456, 64"))));
    let map = map_of("folder", &[("app.plm", &app), ("parts/kit.plm", kit)]);
    let found = step(&map);
    assert!(found.contains("new component in parts/kit.plm"), "{map}");
    assert!(!found.contains("components/"), "{map}");
}

#[test]
fn a_new_component_without_generics_stays_in_its_file() {
    let map = run("same-file", &cards(3, "456, 64"));
    assert!(step(&map).contains("new component in app.plm, where all its places are"), "{map}");
}

fn including(parts: &[&str]) -> String {
    let mut found = String::new();
    for part in parts {
        writeln!(found, "  include \"{part}\"").unwrap();
    }
    scene(&found)
}

#[test]
fn places_in_several_files_make_one_library_in_an_existing_folder() {
    let app = including(&["pages/a.plm", "pages/b.plm"]);
    let first = format!("part A {{\n{}}}\n", cards(2, "456, 64"));
    let second = format!("part B {{\n{}}}\n", cards(1, "456, 64"));
    let map = map_of("library", &[("app.plm", &app), ("pages/a.plm", &first), ("pages/b.plm", &second)]);
    let found = step(&map);
    assert!(found.contains("create pages/components.plm"), "{map}");
    assert!(found.contains("app.plm adds `import \"pages/components.plm\"`"), "{map}");
}

#[test]
fn two_new_libraries_justify_a_folder() {
    let one = including(&["one/a.plm", "one/b.plm"]);
    let two = including(&["two/a.plm", "two/b.plm"]);
    let part = |name: &str, size: &str, count| format!("part {name} {{\n{}}}\n", cards(count, size));
    let map = map_of(
        "folder-two",
        &[
            ("one.plm", &one),
            ("two.plm", &two),
            ("one/a.plm", &part("A", "456, 64", 2)),
            ("one/b.plm", &part("B", "456, 64", 1)),
            ("two/a.plm", &part("C", "300, 30", 2)),
            ("two/b.plm", &part("D", "300, 30", 1)),
        ],
    );
    let found = step(&map);
    assert!(found.contains("create components/components.plm"), "{map}");
    assert!(found.contains("create components/components_2.plm"), "{map}");
}

#[test]
fn what_varies_becomes_a_parameter_with_its_values() {
    let body = "  fact on = 0\n".to_owned()
        + "  box { at: 0, 0; size: 5, 5; corner: 1; color: #111111; show: on }\n  box { at: 0, 9; size: 5, 5; corner: 1; color: #222222 }\n  box { at: 0, 18; size: 5, 5; corner: 1; color: #333333 }\n";
    let map = run("params", &body);
    let found = step(&map);
    assert!(found.contains("fixed: corner: 1; size: 5, 5"), "{map}");
    assert!(
        found.contains("parameter for color: # 111111 | # 222222 | # 333333")
            || found.contains("parameter for color: #111111 | #222222 | #333333"),
        "{map}"
    );
    assert!(found.contains("parameter for show: on | - | -"), "{map}");
    assert!(
        found.contains(
            "state read by the places: on (the caller passes it; a generic component reads no state of the scene)"
        ),
        "{map}"
    );
}

#[test]
fn layers_at_the_same_places_are_one_entry() {
    let plate = |at: usize| {
        format!("  box {{ at: {at}, 0; size: 40, 40; corner: 8 }}\n  box {{ at: {at}, 0; size: 20, 20; corner: 4 }}\n")
    };
    let map = run("layers", &(plate(1) + &plate(50) + &plate(99)));
    let found = step(&map);
    assert!(found.contains("box 40, 40, corner 8 + box 20, 20, corner 4: 3 places"), "{map}");
    assert_eq!(found.matches("\n  - ").count(), 1, "{map}");
    // Two drawings that are not at the same positions stay two.
    let apart = cards(3, "40, 40")
        + &(0..3).fold(String::new(), |body, at| format!("{body}  box {{ at: 500, {at}; size: 20, 20; corner: 4 }}\n"));
    let map = run("apart", &apart);
    assert!(!step(&map).contains(" + "), "{map}");
}

#[test]
fn the_questions_have_a_default_answer_and_names_of_the_project() {
    let map = run("questions", &format!("{GENERIC}{}", cards(3, "456, 64")));
    let found = step(&map);
    assert!(found.contains("do these places play one role?"), "{map}");
    assert!(found.contains("small pieces of one picture (the bars or dots of an icon): leave them"), "{map}");
    assert!(found.contains("measures alike by chance: leave them"), "{map}");
    assert!(found.contains("name it after its role"), "{map}");
    assert!(found.contains("`Dot`, `One`, `Two`"), "{map}");
    assert!(found.contains("do not redo it"), "{map}");
}

#[test]
fn five_drawings_a_scene_then_the_others_are_counted_and_each_line_holds_the_shape() {
    let body = (1..=6).fold(String::new(), |body, size| body + &cards_from(size * 1000, 3, &format!("{size}00, 9")));
    let project = Project::new("five", &[("app.plm", &scene(&body))]);
    let map = project.map();
    let found = step(&map);
    assert_eq!(found.matches("\n  - ").count(), 5, "{map}");
    assert!(found.contains("and 1 more"), "{map}");
    let source = fs::read_to_string(project.0.join("app.plm")).unwrap();
    let lines: Vec<&str> = source.lines().collect();
    for block in found.split("\n  - ").skip(1) {
        let size = block.split_once("box ").and_then(|(_, rest)| rest.split_once(',')).map(|(size, _)| size).unwrap();
        let places = block.lines().find_map(|line| line.trim().strip_prefix("app.plm:")).unwrap();
        for number in places.split(',') {
            let number: usize = number.parse().unwrap();
            assert!(lines.get(number - 1).unwrap().contains(&format!("size: {size},")), "{map}");
        }
    }
}

#[test]
fn the_rules_the_checks_and_the_reference_are_told() {
    let map = run("rules", &cards(3, "456, 64"));
    let found = step(&map);
    for expected in [
        "ISO/IEC 5055:2021, CWE-1041",
        "ISO/IEC 25010:2023",
        "before anything:",
        "two components cannot have the same name",
        "a call takes no `at:` or `from:`",
        "a `body` block cannot hold a call",
        "pleamar --check app.plm",
        "pleamar --scene app.plm --film",
        "pleamar-lint --structure",
    ] {
        assert!(found.contains(expected), "{expected}: {map}");
    }
}

#[test]
fn json_says_the_step_and_nothing_is_written() {
    let app = scene(&cards(3, "456, 64"));
    let project = Project::new("json", &[("app.plm", &app)]);
    let before = project.content();
    let first = project.told(&["--structure", "--format", "json"]);
    assert_eq!(first, project.told(&["--structure", "--format", "json"]));
    assert!(first.contains("\"instruction\":null"), "{first}");
    assert!(first.contains("\"component_instruction\":{\"scenes\":[{\"name\":\"App\""), "{first}");
    assert!(first.contains("\"shape\":\"box 456, 64, corner 16\""), "{first}");
    assert!(first.contains("\"kind\":\"same file\",\"path\":\"app.plm\""), "{first}");
    assert_eq!(project.content(), before);
}

#[test]
fn a_measure_written_in_two_ways_is_told_in_both() {
    let one = |at: usize, size: &str| format!("  box {{ at: {at}, 0; size: {size}, 10; corner: 2 }}\n");
    let body =
        "  let WIDE = 150\n  let LARGE = 150\n".to_owned() + &one(1, "WIDE") + &one(2, "LARGE") + &one(3, "LARGE");
    let map = run("two-writings", &body);
    assert!(step(&map).contains("size: WIDE, 10 / LARGE, 10"), "{map}");
}
