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
    assert!(!found.contains("`WifiRow` (app.plm:3, generic"), "{map}");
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
    assert!(step(&map).contains("size: WIDE, 10 or LARGE, 10"), "{map}");
}

#[test]
fn the_writings_of_two_shapes_of_one_place_are_a_list() {
    let place = |at: usize, colour: &str| {
        let shape = format!("box {{ at: {at}, 0; size: 9, 9; corner: 2; color: ");
        format!("  {shape}{colour} }}\n  {shape}INK }}\n")
    };
    let body = "  let INK = #111111\n".to_owned() + &place(1, "PAPER / 2") + &place(2, "PAPER / 3") + &place(3, "INK");
    let project = Project::new("layer-writings", &[("app.plm", &scene(&body))]);
    let json = project.told(&["--structure", "--format", "json"]);
    assert!(json.contains("\"values\":[[\"PAPER / 2\",\"INK\"],[\"PAPER / 3\",\"INK\"],[\"INK\"]]"), "{json}");
    let map = project.map();
    assert!(step(&map).contains("color: PAPER / 2 and INK | PAPER / 3 and INK | INK"), "{map}");
}

#[test]
fn two_writings_stay_apart_from_a_division() {
    let one = |at: usize, size: &str| format!("  box {{ at: {at}, 0; size: {size}, 10; corner: 2 }}\n");
    let app = scene(&(one(1, "300 / 2") + &one(2, "150") + &one(3, "150")));
    let project = Project::new("division", &[("app.plm", &app)]);
    let map = project.map();
    assert!(step(&map).contains("size: 300 / 2, 10 or 150, 10"), "{map}");
    assert!(step(&map).contains("told with ` or `"), "{map}");
    let json = project.told(&["--structure", "--format", "json"]);
    assert!(json.contains("\"property\":\"size\",\"values\":[\"300 / 2, 10\",\"150, 10\"]"), "{json}");
}

/// A component `name` in the lines of a file, `body` its only element.
fn component(name: &str, body: &str) -> String {
    format!("  component {name}() {{\n    size: 10, 10\n    {body}\n  }}\n")
}

/// Two components that call `name`, so that it is generic.
fn twice(name: &str) -> String {
    format!(
        "  component Left{name}() {{ {name}() }}\n  component Right{name}() {{ {name}() }}\n  Left{name}()\n  Right{name}()\n"
    )
}

const CARD: &str = "box { at: 0, 0; size: 456, 64; corner: 16 }";

#[test]
fn an_existing_component_has_steps_of_its_own() {
    let card = component("Card", CARD) + &twice("Card");
    let map = run("call-steps", &format!("{card}{}", cards(3, "456, 64")));
    let found = step(&map);
    assert!(found.contains("steps to call an existing component"), "{map}");
    assert!(found.contains("replace each drawing by the call"), "{map}");
    assert!(!found.contains("write the component"), "{map}");
    assert!(!found.contains("steps to make a new component"), "{map}");
    let map = run("mixed-steps", &format!("{card}{}{}", cards(3, "456, 64"), cards_from(900, 3, "300, 30")));
    let found = step(&map);
    assert!(found.contains("steps to call an existing component (drawings whose destination says `call`)"), "{map}");
    assert!(found.contains("steps to make a new component (drawings whose destination says `new component`)"), "{map}");
}

#[test]
fn a_component_that_carries_one_layer_is_not_the_destination() {
    let plate = component("Plate", "box { at: 0, 0; size: 40, 40; corner: 8 }") + &twice("Plate");
    let both = |at: usize| {
        format!("  box {{ at: {at}, 0; size: 40, 40; corner: 8 }}\n  box {{ at: {at}, 0; size: 20, 20; corner: 4 }}\n")
    };
    let map = run("one-layer", &(plate + &both(100) + &both(150) + &both(199)));
    let found = step(&map);
    assert!(
        found.contains("`Plate` (app.plm:2, generic) carries only box 40, 40, corner 8: not the destination"),
        "{map}"
    );
    assert!(!found.contains("call `Plate`"), "{map}");
    assert!(found.contains("new component in app.plm"), "{map}");
}

/// A library whose two components each draw a card: places that are not in the file of the scene.
fn rows(imports: &str) -> String {
    let row =
        |name: &str, count| format!("  component {name}() {{\n    size: 10, 10\n{}  }}\n", cards(count, "456, 64"));
    format!("{imports}library Rows {{\n{}{}}}\n", row("First", 2), row("Second", 1))
}

const ROWS: &str = "  First()\n  Second()\n";

#[test]
fn a_call_from_another_file_writes_its_import() {
    let kit = format!("library Kit {{\n{}}}\n", component("Card", CARD));
    let app = format!("import \"lib/kit.plm\"\nimport \"lib/rows.plm\"\n{}", scene(&(twice("Card") + ROWS)));
    let map = map_of("call-import", &[("app.plm", &app), ("lib/kit.plm", &kit), ("lib/rows.plm", &rows(""))]);
    let found = step(&map);
    assert!(found.contains("call `Card` (lib/kit.plm:2"), "{map}");
    assert!(found.contains("lib/rows.plm adds `import \"kit.plm\"`"), "{map}");
}

#[test]
fn a_call_that_would_import_in_a_circle_is_not_proposed() {
    let kit = format!("import \"rows.plm\"\nlibrary Kit {{\n{}}}\n", component("Card", CARD));
    let app = format!("import \"lib/kit.plm\"\n{}", scene(&(twice("Card") + ROWS)));
    let map = map_of("call-circle", &[("app.plm", &app), ("lib/kit.plm", &kit), ("lib/rows.plm", &rows(""))]);
    let found = step(&map);
    assert!(found.contains("circle of imports"), "{map}");
    assert!(!found.contains("call `Card`"), "{map}");
    assert!(found.contains("new component in "), "{map}");
    assert!(!found.contains("new component in lib/kit.plm"), "{map}");
}

#[test]
fn a_component_outside_a_library_asked_by_another_file_is_moved() {
    let app = format!("import \"lib/rows.plm\"\n{}", scene(&(component("Card", CARD) + &twice("Card") + ROWS)));
    let map = map_of("move", &[("app.plm", &app), ("lib/rows.plm", &rows(""))]);
    let found = step(&map);
    assert!(found.contains("is declared outside a library and lib/rows.plm cannot import it"), "{map}");
    assert!(found.contains("move `Card` into lib/components.plm, then call it"), "{map}");
    assert!(found.contains("create lib/components.plm"), "{map}");
    assert!(found.contains("app.plm adds `import \"lib/components.plm\"`"), "{map}");
    assert!(found.contains("lib/rows.plm adds `import \"components.plm\"`"), "{map}");
    // It reads a state of its scene: it cannot be moved.
    let state = component("Card", "box { at: 0, 0; size: 456, 64; corner: 16; show: on }");
    let app =
        format!("import \"lib/rows.plm\"\n{}", scene(&(format!("  fact on = 0\n{state}") + &twice("Card") + ROWS)));
    let map = map_of("no-move", &[("app.plm", &app), ("lib/rows.plm", &rows(""))]);
    let found = step(&map);
    assert!(found.contains("it reads on, so it cannot be moved"), "{map}");
    assert!(!found.contains("call it"), "{map}");
    assert!(found.contains("new component in lib/rows.plm, where all its places are"), "{map}");
}

#[test]
fn an_existing_components_folder_is_one_the_scene_reaches_by_its_whole_name() {
    let library = "library Kit {\n  let GAP = 4\n}\n";
    let part = |name: &str, count| format!("part {name} {{\n{}}}\n", cards(count, "456, 64"));
    let app = |import: &str| format!("import \"{import}\"\n{}", including(&["pages/a.plm", "pages/b.plm"]));
    let found_in = |name: &str, import: &str| {
        let files = [
            ("app.plm", app(import)),
            (import, library.to_owned()),
            ("pages/a.plm", part("A", 2)),
            ("pages/b.plm", part("B", 1)),
            ("elsewhere/components/other.plm", library.to_owned()),
        ];
        let files: Vec<(&str, &str)> = files.iter().map(|(path, body)| (*path, body.as_str())).collect();
        map_of(name, &files)
    };
    let map = found_in("subcomponents", "ui/subcomponents/kit.plm");
    assert!(step(&map).contains("create pages/components.plm"), "{map}");
    let map = found_in("components-reached", "ui/components/kit.plm");
    assert!(step(&map).contains("create ui/components/components.plm"), "{map}");
}

#[test]
fn generic_components_outside_a_library_choose_the_folder() {
    let kit = format!("library Kit {{\n{}}}\n", component("Dot", "ellipse { at: 2, 2; radius: 2 }"));
    let lib = "library Lib {\n  let GAP = 4\n}\n";
    let dots =
        component("Pip", "ellipse { at: 2, 2; radius: 2 }") + &component("Peg", "ellipse { at: 2, 2; radius: 2 }");
    let part = format!("part P {{\n{dots}{}{}}}\n", twice("Pip"), twice("Peg"));
    let app = format!(
        "import \"ui/kit.plm\"\nimport \"parts/lib.plm\"\n{}",
        scene(&format!("  include \"parts/p.plm\"\n{}{}", twice("Dot"), cards(3, "456, 64")))
    );
    let map =
        map_of("counted", &[("app.plm", &app), ("ui/kit.plm", &kit), ("parts/lib.plm", lib), ("parts/p.plm", &part)]);
    assert!(step(&map).contains("new component in parts/lib.plm"), "{map}");
}

#[test]
fn two_libraries_of_one_folder_say_why_each_is_chosen() {
    let dot = |name: &str| component(name, "ellipse { at: 2, 2; radius: 2 }");
    let kit = format!("import \"rows.plm\"\nlibrary Kit {{\n{}{}}}\n", dot("Dot"), dot("Pip"));
    let other = format!("library Other {{\n{}}}\n", dot("Peg"));
    let calls = twice("Dot") + &twice("Pip") + &twice("Peg") + ROWS + &cards_from(900, 3, "300, 30");
    let app = format!("import \"ui/kit.plm\"\nimport \"ui/other.plm\"\n{}", scene(&calls));
    let files = [("app.plm", app.as_str()), ("ui/kit.plm", &kit), ("ui/other.plm", &other), ("ui/rows.plm", &rows(""))];
    let map = map_of("why", &files);
    let found = step(&map);
    assert!(
        found.contains(
            "new component in ui/kit.plm, a library of the folder with the most generic components (2 in this file)"
        ),
        "{map}"
    );
    assert!(found.contains("new component in ui/other.plm: ui/kit.plm would be imported in a circle"), "{map}");
}

#[test]
fn a_drawing_of_two_scenes_is_told_once_then_by_its_new_places() {
    let shared = format!("part S {{\n{}}}\n", cards(3, "456, 64"));
    let one = "scene One {\n  include \"shared.plm\"\n}\n";
    let two = format!("scene Two {{\n  include \"shared.plm\"\n{}}}\n", cards_from(900, 1, "456, 64"));
    let map = map_of("repeat", &[("one.plm", one), ("two.plm", &two), ("shared.plm", &shared)]);
    let found = step(&map);
    assert_eq!(found.matches("destination:").count(), 1, "{map}");
    assert!(
        found.contains("box 456, 64, corner 16: told under scene One; 1 new place, of the same component"),
        "{map}"
    );
    assert!(found.contains("two.plm:3"), "{map}");
    assert_eq!(found.matches("shared.plm:2").count(), 1, "{map}");
}

/// A library whose two components call `Card`, which the scene declares.
fn callers() -> String {
    "library Callers {\n  component LeftCard() { Card() }\n  component RightCard() { Card() }\n}\n".to_owned()
}

#[test]
fn the_callers_of_a_moved_component_are_never_imported_in_a_circle() {
    let dot = component("Dot", "ellipse { at: 2, 2; radius: 2 }");
    let kit = format!("import \"callers.plm\"\nlibrary Kit {{\n{dot}}}\n");
    let app = format!(
        "import \"lib/kit.plm\"\nimport \"lib/rows.plm\"\n{}",
        scene(&(component("Card", CARD) + "  LeftCard()\n  RightCard()\n" + &twice("Dot") + ROWS))
    );
    let files = [
        ("app.plm", app.as_str()),
        ("lib/kit.plm", &kit),
        ("lib/callers.plm", &callers()),
        ("lib/rows.plm", &rows("")),
    ];
    let map = map_of("moved-callers", &files);
    let found = step(&map);
    assert!(found.contains("move `Card` into lib/callers.plm, then call it"), "{map}");
    assert!(!found.contains("lib/callers.plm adds `import \"kit.plm\"`"), "{map}");
}

#[test]
fn a_scene_with_new_places_only_is_filmed() {
    let shared = format!("part S {{\n{}}}\n", cards(3, "456, 64"));
    let one = "scene One {\n  include \"shared.plm\"\n}\n";
    let two = format!("scene Two {{\n  include \"shared.plm\"\n{}}}\n", cards_from(900, 1, "456, 64"));
    let map = map_of("filmed-repeat", &[("one.plm", one), ("two.plm", &two), ("shared.plm", &shared)]);
    assert!(step(&map).contains("pleamar --scene two.plm --film"), "{map}");
}

#[test]
fn a_value_that_differs_at_a_new_place_is_a_parameter() {
    let card =
        |at: usize, opacity: &str| format!("  box {{ at: 0, {at}; size: 456, 64; corner: 16; opacity: {opacity} }}\n");
    let shared = format!("part S {{\n{}{}{}}}\n", card(0, "0.5"), card(90, "0.5"), card(180, "0.5"));
    let one = "scene One {\n  include \"shared.plm\"\n}\n";
    let two = format!("scene Two {{\n  include \"shared.plm\"\n{}}}\n", card(900, "0.7"));
    let map = map_of("new-values", &[("one.plm", one), ("two.plm", &two), ("shared.plm", &shared)]);
    let found = step(&map);
    assert!(
        found.contains(
            "parameter for opacity: 0.5 | 0.5 | 0.5 | 0.7 (in the order of the places, then of those told under later scenes)"
        ),
        "{map}"
    );
    assert!(!found.contains("fixed: corner: 16; opacity"), "{map}");
}

#[test]
fn a_folder_without_a_library_is_said_and_the_next_one_is_not_called_the_first() {
    let dot = |name: &str| component(name, "ellipse { at: 2, 2; radius: 2 }");
    let kit = format!("library Kit {{\n{}}}\n", dot("Dot"));
    let part = format!("part P {{\n{}{}{}{}}}\n", dot("Pip"), dot("Peg"), twice("Pip"), twice("Peg"));
    let body = format!("  include \"parts/p.plm\"\n{}{}", twice("Dot"), cards(3, "456, 64"));
    let app = format!("import \"ui/kit.plm\"\n{}", scene(&body));
    let map = map_of("no-library", &[("app.plm", &app), ("ui/kit.plm", &kit), ("parts/p.plm", &part)]);
    let found = step(&map);
    assert!(
        found
            .contains("new component in ui/kit.plm: parts/ holds generic components but no library that can be edited"),
        "{map}"
    );
    assert!(!found.contains("the folder with the most generic components"), "{map}");
}

/// A box of 40 by 40 at `at`.
fn plate(at: usize) -> String {
    format!("  box {{ at: {at}, 0; size: 40, 40; corner: 8 }}\n")
}

#[test]
fn a_layer_never_told_is_not_lost_under_a_repeat() {
    let both = |at: usize| plate(at) + &format!("  box {{ at: {at}, 0; size: 20, 20; corner: 4 }}\n");
    let shared = format!("part S {{\n{}}}\n", both(0));
    let one = format!("scene One {{\n  include \"shared.plm\"\n{}{}}}\n", plate(100), plate(200));
    let two = format!("scene Two {{\n  include \"shared.plm\"\n{}{}}}\n", both(300), both(400));
    let map = map_of("half-told", &[("one.plm", &one), ("two.plm", &two), ("shared.plm", &shared)]);
    let found = step(&map);
    let (_, second) = found.split_once("drawings of scene Two").unwrap_or_else(|| panic!("{map}"));
    assert!(second.contains("- box 20, 20, corner 4: 3 places"), "{map}");
    assert!(second.contains("box 40, 40, corner 8: told under scene One; 2 new places"), "{map}");
}

/// Two boxes, one over the other, that scene One sees apart and scene Two sees piled.
fn apart_then_piled(name: &str, inner_opacity_of_two: &str) -> String {
    let pile = |at: usize, opacity: &str| {
        plate(at) + &format!("  box {{ at: {at}, 0; size: 20, 20; corner: 4; opacity: {opacity} }}\n")
    };
    let shared = format!("part S {{\n{}{}{}}}\n", pile(0, "0.5"), pile(100, "0.5"), pile(200, "0.5"));
    let one = format!("scene One {{\n  include \"shared.plm\"\n{}}}\n", plate(600));
    let two = format!("scene Two {{\n  include \"shared.plm\"\n{}}}\n", pile(300, inner_opacity_of_two));
    map_of(name, &[("one.plm", &one), ("two.plm", &two), ("shared.plm", &shared)])
}

/// The lines of the piece of the step whose title starts with `title`.
fn piece<'map>(map: &'map str, title: &str) -> &'map str {
    let found = step(map);
    let start = found.find(&format!("\n  - {title}")).unwrap_or_else(|| panic!("{map}"));
    let rest = found.get(start + 1..).unwrap_or_else(|| panic!("{map}"));
    let end = rest.find("\n  - ").or_else(|| rest.find("\ndrawings of scene")).unwrap_or(rest.len());
    rest.get(..end).unwrap_or_else(|| panic!("{map}"))
}

#[test]
fn each_drawing_of_a_pile_receives_only_its_own_layers() {
    let map = apart_then_piled("apart-then-piled", "0.5");
    let plate = piece(&map, "box 40, 40, corner 8: 4 places");
    let inner = piece(&map, "box 20, 20, corner 4: 3 places");
    assert!(plate.contains("fixed: corner: 8; size: 40, 40\n"), "{map}");
    assert!(inner.contains("fixed: corner: 4; opacity: 0.5; size: 20, 20\n"), "{map}");
    assert!(plate.contains("| 200, 0 | 300, 0 (in the order"), "{map}");
    assert!(inner.contains("| 200, 0 | 300, 0 (in the order"), "{map}");
    let (_, second) = step(&map).split_once("drawings of scene Two").unwrap_or_else(|| panic!("{map}"));
    for drawing in ["box 40, 40, corner 8", "box 20, 20, corner 4"] {
        let told = format!("- {drawing}: told under scene One; 1 new place, of the same component");
        assert!(second.contains(&told), "{map}");
    }
}

#[test]
fn a_value_of_a_piled_layer_is_a_parameter_of_its_own_drawing_only() {
    let map = apart_then_piled("piled-value", "0.7");
    let plate = piece(&map, "box 40, 40, corner 8: 4 places");
    let inner = piece(&map, "box 20, 20, corner 4: 3 places");
    assert!(inner.contains("parameter for opacity: 0.5 | 0.5 | 0.5 | 0.7 ("), "{map}");
    assert!(!plate.contains("opacity"), "{map}");
}

#[test]
fn every_component_that_could_be_moved_is_cited() {
    let both = component("Card", CARD) + &twice("Card") + &component("Tile", CARD) + &twice("Tile");
    let app = format!("import \"lib/rows.plm\"\n{}", scene(&(both + ROWS)));
    let map = map_of("two-moves", &[("app.plm", &app), ("lib/rows.plm", &rows(""))]);
    let found = step(&map);
    assert!(found.contains("question: several components draw it: `Card`"), "{map}");
    assert!(found.contains("`Tile` (app.plm:"), "{map}");
    assert!(found.contains("Default: move `Card`, the most called"), "{map}");
}

#[test]
fn the_name_is_not_asked_when_components_are_only_called() {
    let card = component("Card", CARD) + &twice("Card");
    let map = run("call-no-name", &format!("{card}{}", cards(3, "456, 64")));
    assert!(!step(&map).contains("name of the component"), "{map}");
    let map = run("mixed-name", &format!("{card}{}{}", cards(3, "456, 64"), cards_from(900, 3, "300, 30")));
    assert!(step(&map).contains("name of the component"), "{map}");
}

#[test]
fn the_line_about_animations_is_told_only_when_there_are_some() {
    let line = "animations written several times are only told below";
    let map = run("no-motion", &cards(3, "456, 64"));
    assert!(!step(&map).contains(line), "{map}");
    let animation = |name: &str| {
        format!(
            "  component {name}(there: bool) {{\n    prop fade_{name} = 0 ~quick\n    follow fade_{name} = if(there, 1, 0)\n    on change there while not there {{ fade_{name}: 0 ~0ms }}\n  }}\n"
        )
    };
    let body = animation("A") + &animation("B") + &animation("C") + &cards(3, "456, 64");
    let map = run("motion-line", &body);
    assert!(step(&map).contains(line), "{map}");
}

/// A scene that imports a library of a generic component and one of measures, in one folder.
fn measured(name: &str, top: &str, size: &str, measures: &str) -> String {
    let kit = "library Kit {\n  component Dot() {\n    size: 4, 4\n    ellipse { at: 2, 2; radius: 2 }\n  }\n}\n";
    let calls = "  component One() { Dot() }\n  component Two() { Dot() }\n  One()\n  Two()\n";
    let app = format!(
        "import \"parts/kit.plm\"\nimport \"parts/measures.plm\"\n{}",
        scene(&format!("{top}{calls}{}", cards(3, size)))
    );
    let measures = format!("library Measures {{\n{measures}}}\n");
    map_of(name, &[("app.plm", &app), ("parts/kit.plm", kit), ("parts/measures.plm", &measures)])
}

#[test]
fn the_library_that_sees_the_measures_is_preferred() {
    let map = measured("sees", "", "WIDE, 64", "  let WIDE = 456\n");
    let found = step(&map);
    assert!(found.contains("new component in parts/measures.plm"), "{map}");
    assert!(!found.contains("does not see"), "{map}");
}

#[test]
fn measures_no_library_sees_are_told_with_their_declarations() {
    let top = "  let WIDE = 456\n  let HIGH = 64\n";
    let map = measured("unseen", top, "WIDE, HIGH", "  let OTHER = 1\n");
    let found = step(&map);
    assert!(found.contains("new component in parts/kit.plm"), "{map}");
    assert!(found.contains("parts/kit.plm does not see `WIDE` (app.plm:4), `HIGH` (app.plm:5)"), "{map}");
    assert!(
        found.contains("move that `let` into parts/kit.plm when the file that declares it already imports parts/kit.plm or can import it without a circle (add that import), else make it a parameter of the component"),
        "{map}"
    );
    let kit = "library Kit {\n  component Dot() {\n    size: 4, 4\n    ellipse { at: 2, 2; radius: 2 }\n  }\n}\n";
    let calls = "  component One() { Dot() }\n  component Two() { Dot() }\n  One()\n  Two()\n";
    let app = format!("import \"parts/kit.plm\"\n{}", scene(&format!("{top}{calls}{}", cards(3, "WIDE, HIGH"))));
    let json = Project::new("unseen-json", &[("app.plm", &app), ("parts/kit.plm", kit)]).told(&[
        "--structure",
        "--format",
        "json",
    ]);
    assert!(
        json.contains("\"unseen\":[{\"name\":\"WIDE\",\"path\":\"app.plm\",\"line\":3},{\"name\":\"HIGH\",\"path\":\"app.plm\",\"line\":4}]"),
        "{json}"
    );
}

#[test]
fn literal_measures_keep_the_choice() {
    let map = measured("literal", "", "456, 64", "  let WIDE = 456\n");
    let found = step(&map);
    assert!(found.contains("new component in parts/kit.plm"), "{map}");
    assert!(!found.contains("does not see"), "{map}");
}

#[test]
fn a_name_that_is_not_resolved_keeps_the_choice() {
    // Nothing declares it, or a component declares it for itself.
    let map = measured("nowhere", "", "456, 64; color: NOPE", "  let OTHER = 1\n");
    let found = step(&map);
    assert!(found.contains("fixed: color: NOPE"), "{map}");
    assert!(found.contains("new component in parts/kit.plm"), "{map}");
    assert!(!found.contains("does not see"), "{map}");
    let mut shapes = String::new();
    for at in 0..3 {
        writeln!(shapes, "    box {{ at: {at}, 500; size: 300, 30; corner: 16; color: TONE }}").unwrap();
    }
    let local = format!("  let TONE = #123456\n  component Row(TONE: color) {{\n{shapes}  }}\n  Row(#111111)\n");
    let map = measured("parameter", &local, "8, 8", "  let OTHER = 1\n");
    let found = step(&map);
    assert!(found.contains("fixed: color: TONE"), "{map}");
    assert!(!found.contains("does not see"), "{map}");
}

const DOTS: &str = "library Kit {\n  let SEEN = #112233\n  component Dot() {\n    size: 4, 4\n    ellipse { at: 2, 2; radius: 2 }\n  }\n}\n";
const DOT_CALLS: &str = "  component One() { Dot() }\n  component Two() { Dot() }\n  One()\n  Two()\n";

/// The map of a scene that imports the library of dots, with `top` written before its cards.
fn dotted(name: &str, top: &str, shapes: &str) -> String {
    let app = format!("import \"parts/kit.plm\"\n{}", scene(&format!("{top}{DOT_CALLS}{shapes}")));
    map_of(name, &[("app.plm", &app), ("parts/kit.plm", DOTS)])
}

#[test]
fn each_piled_layer_needs_its_own_value() {
    let mut shapes = String::new();
    for at in 0..3 {
        for tone in ["HIDDEN", "SEEN"] {
            writeln!(shapes, "  box {{ at: {at}, {}; size: 456, 64; corner: 16; color: {tone} }}", at * 90).unwrap();
        }
    }
    let map = dotted("piled-layers", "  let HIDDEN = #445566\n", &shapes);
    assert!(step(&map).contains("parts/kit.plm does not see `HIDDEN` (app.plm:3)."), "{map}");
}

#[test]
fn a_name_of_an_unrelated_component_does_not_hide_a_let_of_the_scene() {
    let top = "  let WIDE = 456\n  component Other(WIDE: number) {\n    size: 4, 4\n    ellipse { at: 2, 2; radius: WIDE }\n  }\n  Other(WIDE: 2)\n";
    let map = dotted("unrelated-component", top, &cards(3, "WIDE, 64"));
    assert!(step(&map).contains("parts/kit.plm does not see `WIDE` (app.plm:3)."), "{map}");
}

#[test]
fn a_turn_variable_is_not_the_let_of_the_same_name() {
    let mut shapes = "  repeat TONE in 1 {\n".to_owned();
    for at in 0..3 {
        writeln!(shapes, "    box {{ at: {at}, {}; size: 456, 64; corner: 16; color: TONE }}", at * 90).unwrap();
    }
    shapes.push_str("  }\n");
    let map = dotted("turn-variable", "  let TONE = #445566\n", &shapes);
    assert!(step(&map).contains("fixed: color: TONE"), "{map}");
    assert!(!step(&map).contains("does not see"), "{map}");
}

#[test]
fn another_let_of_the_same_name_is_not_the_measure_of_the_drawing() {
    let kit = format!("import \"far.plm\"\n{DOTS}");
    let app = format!(
        "import \"parts/kit.plm\"\n{}",
        scene(&format!("  let WIDE = 456\n{DOT_CALLS}{}", cards(3, "WIDE, 64")))
    );
    let far = "library Far {\n  let WIDE = 10\n}\n";
    let files = [("app.plm", app.as_str()), ("parts/kit.plm", &kit), ("parts/far.plm", far)];
    let map = map_of("same-name", &files);
    let found = step(&map);
    assert!(
        found.contains("does not see `WIDE` (app.plm:3; `WIDE` there is already another `let`, parts/far.plm:2)"),
        "{map}"
    );
    assert!(found.contains("rename it or make it a parameter"), "{map}");
    let json = Project::new("same-name-json", &files).told(&["--structure", "--format", "json"]);
    assert!(
        json.contains(
            "{\"name\":\"WIDE\",\"path\":\"app.plm\",\"line\":3,\"taken\":{\"path\":\"parts/far.plm\",\"line\":2}}"
        ),
        "{json}"
    );
}

#[test]
fn the_reason_says_that_a_library_is_preferred_for_the_values_it_sees() {
    let map = measured("sees-reason", "", "WIDE, 64", "  let WIDE = 456\n");
    let reason =
        "new component in parts/measures.plm: parts/kit.plm lacks names that its fixed values read; a library of";
    assert!(step(&map).contains(reason), "{map}");
}

#[test]
fn a_component_that_could_only_be_moved_is_cited_beside_the_one_to_call() {
    let kit = format!("library Kit {{\n{}}}\n", component("Card", CARD));
    let tile = component("Tile", CARD) + &twice("Tile");
    let app = format!("import \"lib/kit.plm\"\nimport \"lib/rows.plm\"\n{}", scene(&(tile + &twice("Card") + ROWS)));
    let map = map_of("call-and-move", &[("app.plm", &app), ("lib/kit.plm", &kit), ("lib/rows.plm", &rows(""))]);
    let found = step(&map);
    assert!(found.contains("call `Card` (lib/kit.plm:2"), "{map}");
    assert!(found.contains("`Tile` (app.plm:") && found.contains("could only be moved"), "{map}");
}

#[test]
fn the_states_read_at_the_places_of_later_scenes_are_told() {
    let shared = format!("part S {{\n{}}}\n", cards(3, "456, 64"));
    let one = "scene One {\n  include \"shared.plm\"\n}\n";
    let card = "  box { at: 0, 900; size: 456, 64; corner: 16; show: on }\n";
    let two = format!("scene Two {{\n  include \"shared.plm\"\n  fact on = 0\n{card}}}\n");
    let map = map_of("later-state", &[("one.plm", one), ("two.plm", &two), ("shared.plm", &shared)]);
    assert!(step(&map).contains("state read by the places: on ("), "{map}");
}

/// The files of a scene whose most generic components are in `parts/`, which has no library it reaches.
fn generics_in_parts(library: bool) -> Vec<(&'static str, String)> {
    let dot = |name: &str| component(name, "ellipse { at: 2, 2; radius: 2 }");
    let part = format!("part P {{\n{}{}{}{}}}\n", dot("Pip"), dot("Peg"), twice("Pip"), twice("Peg"));
    let app = scene(&format!("  include \"parts/p.plm\"\n{}", cards(3, "456, 64")));
    let mut files = vec![("app.plm", app), ("parts/p.plm", part)];
    if library {
        files.push(("parts/extra.plm", "library Extra {\n  let GAP = 4\n}\n".to_owned()));
    }
    files
}

fn project_of(name: &str, files: &[(&str, String)]) -> Project {
    let files: Vec<(&str, &str)> = files.iter().map(|(path, body)| (*path, body.as_str())).collect();
    Project::new(name, &files)
}

#[test]
fn a_library_the_scene_does_not_import_is_not_said_missing() {
    let map = project_of("unreached-library", &generics_in_parts(true)).map();
    let said = "parts/ holds generic components but the scene imports no library there that can be edited (parts/extra.plm is not imported)";
    assert!(step(&map).contains(said), "{map}");
}

#[test]
fn folders_passed_over_are_told_when_no_folder_fits() {
    let project = project_of("no-folder-fits", &generics_in_parts(false));
    let map = project.map();
    assert!(step(&map).contains("new component in app.plm, where all its places are"), "{map}");
    assert!(step(&map).contains("parts/ holds generic components but no library that can be edited"), "{map}");
    let json = project.told(&["--structure", "--format", "json"]);
    assert!(json.contains("\"without_library\":[\"parts/\"]"), "{json}");
}

#[test]
fn the_root_folder_is_worded_by_the_text_only() {
    let app = scene(&format!("{GENERIC}{}", cards(3, "456, 64")));
    let project = Project::new("root-folder", &[("app.plm", &app)]);
    let map = project.map();
    assert!(step(&map).contains("./ holds generic components"), "{map}");
    let json = project.told(&["--structure", "--format", "json"]);
    assert!(json.contains("\"without_library\":[\"\"]"), "{json}");
}

#[test]
fn a_scene_set_aside_that_calls_a_moved_component_imports_it() {
    let card = format!("part C {{\n{}}}\n", component("Card", CARD));
    let app = format!(
        "import \"lib/rows.plm\"\n{}",
        scene(&format!("  include \"parts/card.plm\"\n{}{ROWS}", twice("Card")))
    );
    let demo = "scene Demo {\n  include \"../parts/card.plm\"\n  Card()\n}\n";
    let files =
        [("app.plm", app.as_str()), ("parts/card.plm", &card), ("lib/rows.plm", &rows("")), ("tests/demo.plm", demo)];
    let map = map_of("aside-caller", &files);
    assert!(step(&map).contains("move `Card` into lib/components.plm"), "{map}");
    assert!(step(&map).contains("tests/demo.plm adds `import \"../lib/components.plm\"`"), "{map}");
}

#[test]
fn a_new_layer_on_a_told_one_says_what_it_is_piled_with() {
    let both = |at: usize| plate(at) + &format!("  box {{ at: {at}, 0; size: 20, 20; corner: 4 }}\n");
    let shared = format!("part S {{\n{}}}\n", both(0));
    let one = format!("scene One {{\n  include \"shared.plm\"\n{}{}}}\n", plate(100), plate(200));
    let two = format!("scene Two {{\n  include \"shared.plm\"\n{}{}}}\n", both(300), both(400));
    let map = map_of("piled-with", &[("one.plm", &one), ("two.plm", &two), ("shared.plm", &shared)]);
    let inner = piece(&map, "box 20, 20, corner 4: 3 places");
    assert!(inner.contains("one over the other with box 40, 40, corner 8, told under scene One"), "{map}");
}

#[test]
fn a_drawing_receives_only_the_places_it_told_of_a_layer_of_two() {
    let part = |name: &str, down| format!("part {name} {{\n{}}}\n", cards_from(down, 3, "456, 64"));
    // One and Two reach more files than Three: they are told first.
    let one = "scene One {\n  include \"first.plm\"\n  include \"pad_a.plm\"\n  include \"pad_b.plm\"\n}\n";
    let two = "scene Two {\n  include \"second.plm\"\n  include \"pad_c.plm\"\n  include \"pad_d.plm\"\n}\n";
    let three = format!(
        "scene Three {{\n  include \"first.plm\"\n  include \"second.plm\"\n{}}}\n",
        cards_from(2000, 1, "456, 64")
    );
    let files = [
        ("one.plm", one),
        ("two.plm", two),
        ("three.plm", &three),
        ("first.plm", &part("A", 0)),
        ("second.plm", &part("B", 900)),
        ("pad_a.plm", "part PadA {\n}\n"),
        ("pad_b.plm", "part PadB {\n}\n"),
        ("pad_c.plm", "part PadC {\n}\n"),
        ("pad_d.plm", "part PadD {\n}\n"),
    ];
    let map = map_of("two-tellers", &files);
    let found = step(&map);
    assert!(found.contains("three.plm adds `import "), "{map}");
    assert!(!found.contains("two.plm adds `import "), "{map}");
}

#[test]
fn a_new_library_file_is_not_asked_when_none_is_created() {
    let map = run("same-file-question", &cards(3, "456, 64"));
    assert!(!step(&map).contains("name of a new library file"), "{map}");
}

#[test]
fn the_callers_of_a_moved_component_count_for_a_new_library_too() {
    let app = format!(
        "import \"lib/rows.plm\"\nimport \"lib/callers.plm\"\n{}",
        scene(&(component("Card", CARD) + "  LeftCard()\n  RightCard()\n" + ROWS))
    );
    let taken = "import \"callers.plm\"\nlibrary Components {\n  let GAP = 4\n}\n";
    let files = [
        ("app.plm", app.as_str()),
        ("lib/components.plm", taken),
        ("lib/callers.plm", &callers()),
        ("lib/rows.plm", &rows("")),
    ];
    let map = map_of("new-callers", &files);
    assert!(step(&map).contains("move `Card` into lib/components_2.plm, then call it"), "{map}");
}

#[test]
fn two_lets_of_one_name_are_each_compared() {
    let library = |name: &str| {
        let shapes = cards_from(if name == "Rows" { 0 } else { 900 }, 2, "WIDE, 64");
        format!(
            "library {name} {{\n  let WIDE = 456\n  component {name}Cards() {{\n    size: 10, 10\n{shapes}  }}\n}}\n"
        )
    };
    let calls = format!("{DOT_CALLS}  RowsCards()\n  MoreCards()\n");
    let app = format!("import \"parts/kit.plm\"\nimport \"lib/rows.plm\"\nimport \"lib/more.plm\"\n{}", scene(&calls));
    let files = [
        ("app.plm", app.as_str()),
        ("parts/kit.plm", DOTS),
        ("lib/rows.plm", &library("Rows")),
        ("lib/more.plm", &library("More")),
    ];
    let map = map_of("two-lets", &files);
    let found = step(&map);
    assert!(found.contains("`WIDE` (lib/rows.plm:2"), "{map}");
    assert!(found.contains("`WIDE` (lib/more.plm:2"), "{map}");
}

#[test]
fn a_zone_and_a_shape_are_not_mixed_by_their_rank() {
    let mut shapes = String::new();
    for at in 0..3 {
        let place = format!("at: {at}, {}", at * 90);
        let shape = format!("  box {{ {place}; size: WIDE, 64; corner: 16 }}\n");
        let zone = format!("  zone box z{at} {{ {place}; size: TALL, 64; corner: 16 }}\n");
        let both = if at == 1 { zone + &shape } else { shape + &zone };
        shapes.push_str(&both);
    }
    let app = format!(
        "import \"parts/measures.plm\"\nimport \"parts/kit.plm\"\n{}",
        scene(&format!("  let TALL = 456\n{DOT_CALLS}{shapes}"))
    );
    let measures = "library Measures {\n  let WIDE = 456\n}\n";
    let map = map_of("zone-rank-two", &[("app.plm", &app), ("parts/kit.plm", DOTS), ("parts/measures.plm", measures)]);
    assert!(step(&map).contains("`TALL` (app.plm:"), "{map}");
}

#[test]
fn a_name_that_is_not_a_let_in_the_library_is_a_collision_too() {
    let kit = DOTS.replace("  let SEEN = #112233\n", "  prop WIDE = 0\n");
    let app = format!(
        "import \"parts/kit.plm\"\n{}",
        scene(&format!("  let WIDE = 456\n{DOT_CALLS}{}", cards(3, "WIDE, 64")))
    );
    let map = map_of("prop-taken", &[("app.plm", &app), ("parts/kit.plm", &kit)]);
    let said = "does not see `WIDE` (app.plm:3; `WIDE` there is already declared otherwise, parts/kit.plm:2)";
    assert!(step(&map).contains(said), "{map}");
}

#[test]
fn a_name_declared_by_a_component_hides_the_let_of_the_scene() {
    let declarations = [
        "pages TONE {\n      page a \"A\" { }\n    }",
        "windows TONE max 2",
        "hints TONE { keys: \"as\" }",
        "mount \"unit.plm\" Unit() as TONE",
    ];
    for (number, declaration) in declarations.iter().enumerate() {
        let mut shapes = format!("  component Row() {{\n    {declaration}\n");
        for at in 0..3 {
            writeln!(shapes, "    box {{ at: {at}, {}; size: 456, 64; corner: 16; color: TONE }}", at * 90).unwrap();
        }
        shapes.push_str("  }\n  Row()\n");
        let map = dotted(&format!("declared-{number}"), "  let TONE = #445566\n", &shapes);
        assert!(step(&map).contains("fixed: color: TONE"), "{map}");
        assert!(!step(&map).contains("does not see"), "{map}");
    }
}

#[test]
fn a_local_let_is_followed_to_the_names_of_the_scene() {
    let mut shapes = "  let WIDE = 456\n  component Row() {\n    let HALF = WIDE\n    let W = HALF\n".to_owned();
    for at in 0..3 {
        writeln!(shapes, "    box {{ at: {at}, {}; size: W, 64; corner: 16 }}", at * 90).unwrap();
    }
    shapes.push_str("  }\n  Row()\n");
    let map = dotted("local-let", "", &shapes);
    assert!(step(&map).contains("parts/kit.plm does not see `WIDE` (app.plm:7)."), "{map}");
}

#[test]
fn piled_layers_are_not_told_as_a_choice() {
    let mut shapes = String::new();
    for at in 0..3 {
        for tone in ["HIDDEN", "SEEN"] {
            writeln!(shapes, "  box {{ at: {at}, {}; size: 456, 64; corner: 16; color: {tone} }}", at * 90).unwrap();
        }
    }
    let map = dotted("piled-and", "  let HIDDEN = #445566\n", &shapes);
    assert!(step(&map).contains("color: HIDDEN and SEEN"), "{map}");
}

#[test]
fn a_moved_component_says_the_folders_ranked_before_its_library() {
    let dot = |name: &str| component(name, "ellipse { at: 2, 2; radius: 2 }");
    let kit = format!("library Kit {{\n{}}}\n", dot("Dot"));
    let part = format!("part P {{\n{}{}{}{}}}\n", dot("Pip"), dot("Peg"), twice("Pip"), twice("Peg"));
    let body = format!("  include \"parts/p.plm\"\n{}{}{}{ROWS}", component("Card", CARD), twice("Card"), twice("Dot"));
    let app = format!("import \"ui/kit.plm\"\nimport \"lib/rows.plm\"\n{}", scene(&body));
    let files = [("app.plm", app.as_str()), ("ui/kit.plm", &kit), ("parts/p.plm", &part), ("lib/rows.plm", &rows(""))];
    let map = map_of("moved-ranked", &files);
    let found = step(&map);
    assert!(found.contains("move `Card` into ui/kit.plm"), "{map}");
    let ranked = "ranked before it: parts/, ./ hold generic components but no library that can be edited";
    assert!(found.contains(ranked), "{map}");
    assert!(!found.contains("not in a generic folder"), "{map}");
}

#[test]
fn json_gives_the_libraries_that_the_scene_does_not_import() {
    let project = project_of("unreached-json", &generics_in_parts(true));
    let json = project.told(&["--structure", "--format", "json"]);
    assert!(json.contains("\"without_library\":[\"parts/\"]"), "{json}");
    let unreached = "\"unreached\":[{\"folder\":\"parts/\",\"libraries\":[\"parts/extra.plm\"]}]";
    assert!(json.contains(unreached), "{json}");
}

/// Three cards from `down`, each shown by `state`.
fn shown_cards(down: usize, state: &str) -> String {
    let mut found = String::new();
    for number in 0..3 {
        let at = down + number * 90;
        writeln!(found, "  box {{ at: {number}, {at}; size: 456, 64; corner: 16; show: {state} }}").unwrap();
    }
    found
}

#[test]
fn a_layer_of_two_drawings_gives_each_only_the_states_read_at_its_places() {
    let part = |name: &str, body: String| format!("part {name} {{\n{body}}}\n");
    // One and Two reach more files than Three: they are told first.
    let one =
        "scene One {\n  fact on = 0\n  include \"first.plm\"\n  include \"pad_a.plm\"\n  include \"pad_b.plm\"\n}\n";
    let two =
        "scene Two {\n  fact off = 0\n  include \"second.plm\"\n  include \"pad_c.plm\"\n  include \"pad_d.plm\"\n}\n";
    let three = format!(
        "scene Three {{\n  fact on = 0\n  fact off = 0\n  include \"first.plm\"\n  include \"second.plm\"\n{}}}\n",
        cards_from(2000, 1, "456, 64")
    );
    let files = [
        ("one.plm", one),
        ("two.plm", two),
        ("three.plm", &three),
        ("first.plm", &part("A", shown_cards(0, "on"))),
        ("second.plm", &part("B", shown_cards(900, "off"))),
        ("pad_a.plm", "part PadA {\n}\n"),
        ("pad_b.plm", "part PadB {\n}\n"),
        ("pad_c.plm", "part PadC {\n}\n"),
        ("pad_d.plm", "part PadD {\n}\n"),
    ];
    let map = map_of("states-by-place", &files);
    let found = step(&map);
    assert!(found.contains("state read by the places: on ("), "{map}");
    assert!(found.contains("state read by the places: off ("), "{map}");
    assert!(!found.contains("state read by the places: off, on"), "{map}");
}

#[test]
fn a_place_already_told_in_part_is_not_counted_twice() {
    let pile = |down: usize, opacity: &str| {
        let mut found = String::new();
        for number in 0..3 {
            let at = down + number * 90;
            writeln!(found, "  box {{ at: 0, {at}; size: 40, 40; corner: 8; opacity: {opacity} }}").unwrap();
            writeln!(found, "  box {{ at: 0, {at}; size: WIDE, WIDE; corner: 4 }}").unwrap();
        }
        found
    };
    // `WIDE` is 20 in the first file for every scene, and in the second for Three only.
    let first = format!("part A {{\n{}}}\n", pile(0, "0.5").replace("WIDE", "20"));
    let second = format!("part B {{\n{}}}\n", pile(900, "0.7"));
    let pads = |names: &[&str]| {
        let each: Vec<String> = names.iter().map(|name| format!("  include \"{name}.plm\"\n")).collect();
        each.concat()
    };
    // Told in this order: each reaches more files than the next.
    let one = format!("scene One {{\n{}}}\n", pads(&["first", "pad_a", "pad_b", "pad_c", "pad_d"]));
    let two = format!("scene Two {{\n  let WIDE = 30\n{}}}\n", pads(&["first", "second", "pad_a", "pad_b"]));
    let three = format!("scene Three {{\n  let WIDE = 20\n{}}}\n", pads(&["first", "second"]));
    let files = [
        ("one.plm", one.as_str()),
        ("two.plm", &two),
        ("three.plm", &three),
        ("first.plm", &first),
        ("second.plm", &second),
        ("pad_a.plm", "part PadA {\n}\n"),
        ("pad_b.plm", "part PadB {\n}\n"),
        ("pad_c.plm", "part PadC {\n}\n"),
        ("pad_d.plm", "part PadD {\n}\n"),
    ];
    let json = Project::new("told-in-part", &files).told(&["--structure", "--format", "json"]);
    let six = "\"property\":\"opacity\",\"values\":[[\"0.5\"],[\"0.5\"],[\"0.5\"],[\"0.7\"],[\"0.7\"],[\"0.7\"]]";
    assert!(json.contains(six), "{json}");
}

#[test]
fn a_place_already_told_still_gives_the_states_a_later_scene_reads() {
    let pads = |names: &[&str]| {
        let each: Vec<String> = names.iter().map(|name| format!("  include \"{name}.plm\"\n")).collect();
        each.concat()
    };
    // One reaches more files than Two: it is told first, and there `on` is not a state.
    let one = format!("scene One {{\n  let on = 0\n{}}}\n", pads(&["first", "pad_a", "pad_b"]));
    let two = format!("scene Two {{\n  fact on = 0\n{}}}\n", pads(&["first"]));
    let first = format!("part A {{\n{}}}\n", shown_cards(0, "on"));
    let files = [
        ("one.plm", one.as_str()),
        ("two.plm", &two),
        ("first.plm", &first),
        ("pad_a.plm", "part PadA {\n}\n"),
        ("pad_b.plm", "part PadB {\n}\n"),
    ];
    let map = map_of("states-of-a-told-place", &files);
    assert!(step(&map).contains("state read by the places: on ("), "{map}");
}

#[test]
fn a_component_of_scenes_that_share_no_file_stays_in_their_folder() {
    let part = "part Side {\n  box { size: 8, 8; corner: 2 }\n}\n";
    let scene =
        "scene App {\n  include \"side.plm\"\n  box { size: 8, 8; corner: 2 }\n  box { size: 8, 8; corner: 2 }\n}\n";
    let files = [("a/a.plm", scene), ("a/side.plm", part), ("b/b.plm", scene), ("b/side.plm", part)];
    let map = Project::new("pieces", &files).map();
    assert!(map.contains("instruction, step 2"), "{map}");
    assert!(map.contains("a/components.plm") && map.contains("b/components.plm"), "{map}");
    assert!(!map.to_lowercase().contains(" components/components"), "{map}");
}

#[test]
fn a_group_at_the_root_that_needs_one_library_gets_no_folder() {
    let part = "part Side {\n  box { size: 8, 8; corner: 2 }\n}\n";
    let scene =
        "scene App {\n  include \"side.plm\"\n  box { size: 8, 8; corner: 2 }\n  box { size: 8, 8; corner: 2 }\n}\n";
    let files = [("a.plm", scene), ("side.plm", part), ("b/b.plm", scene), ("b/side.plm", part)];
    let map = map_of("root-group", &files);
    assert!(map.contains(" components.plm") && map.contains("b/components.plm"), "{map}");
    assert!(!map.contains("components/components"), "{map}");
}
