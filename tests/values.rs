//! `--structure`: the common values of a project, the answer for each sort and the first step.

mod common;

use common::text;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-values-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        for (path, content) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        Self(root)
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pleamar-lint")).args(arguments).arg(&self.0).output().unwrap()
    }

    fn told(&self, arguments: &[&str]) -> String {
        let output = self.run(arguments);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    }

    fn map(&self) -> String {
        self.told(&["--structure"])
    }

    /// Every file of the project with its content.
    fn content(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut waiting = vec![self.0.clone()];
        while let Some(folder) = waiting.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    waiting.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    found.insert(path, bytes);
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

/// A scene with `count` boxes of the colour `colour`.
fn boxes(count: usize, colour: &str) -> String {
    let one = format!("  box {{ size: 4, 4; color: {colour} }}\n");
    format!("scene App {{\n{}}}\n", one.repeat(count))
}

/// The answer the output gives for a sort, for the whole project.
fn answer(map: &str, sort: &str) -> String {
    let start = format!("  {sort}: ");
    let line = map.lines().find_map(|line| line.strip_prefix(&start)).unwrap_or_else(|| panic!("{sort}: {map}"));
    line.split(" (").next().unwrap().to_owned()
}

/// What follows the answers: the first step, up to the line about what is judged later.
fn step(map: &str) -> &str {
    let start =
        map.find("\ninstruction").or_else(|| map.find("\nnothing to propose")).unwrap_or_else(|| panic!("{map}"));
    let end = map.find("\nassembled pieces, pages and finishing").unwrap_or_else(|| panic!("{map}"));
    map.get(start..end).unwrap()
}

#[test]
fn two_places_are_nothing_and_three_are_told() {
    let two = Project::new("two", &[("app.plm", &boxes(2, "#123456"))]);
    let map = two.map();
    assert_eq!(answer(&map, "colour"), "not needed");
    assert!(step(&map).contains("nothing to propose"), "{map}");

    let three = Project::new("three", &[("app.plm", &boxes(3, "#123456"))]);
    let map = three.map();
    assert_eq!(answer(&map, "colour"), "absent");
    assert!(step(&map).contains("#123456"), "{map}");
}

#[test]
fn a_value_named_and_not_repeated_is_present() {
    let scene = "scene App {\n  let ink = #112233\n  box { color: ink }\n  box { color: ink }\n}\n";
    let map = Project::new("present", &[("app.plm", scene)]).map();
    assert_eq!(answer(&map, "colour"), "present");
    assert_eq!(answer(&map, "duration"), "not needed");
    assert!(step(&map).contains("nothing to propose"), "{map}");
}

#[test]
fn code_that_ignores_a_name_is_bypassed_and_the_name_is_cited() {
    let scene = "scene App {\n  let ink = #fff\n  box { color: #FFF }\n  box { color: #ffffff }\n  box { border: 1, #FFFFFFFF }\n}\n";
    let map = Project::new("bypassed", &[("app.plm", scene)]).map();
    assert_eq!(answer(&map, "colour"), "bypassed");
    let step = step(&map);
    assert!(step.contains("ink"), "{map}");
    assert!(step.contains("at\n    app.plm:3 (written #FFF),4,5 (written #FFFFFFFF)"), "{map}");
}

#[test]
fn two_opacities_are_two_values_and_transparent_is_none() {
    let scene = "scene App {\n  box { color: #00000080 }\n  box { color: #000000 }\n  box { color: #00000080 }\n  box { color: #0000 }\n  box { color: #0000 }\n  box { color: #0000 }\n}\n";
    let map = Project::new("opacity", &[("app.plm", scene)]).map();
    assert_eq!(answer(&map, "colour"), "not needed", "{map}");
}

#[test]
fn a_text_size_is_a_sort_of_its_own() {
    let scene = "scene App {\n  text \"a\" { size: 13 }\n  text \"b\" { size: 13 }\n  text \"c\" { size: 13 }\n  box { size: 13, 13 }\n}\n";
    let map = Project::new("size", &[("app.plm", scene)]).map();
    assert_eq!(answer(&map, "text size"), "absent");
    assert_eq!(answer(&map, "colour"), "not needed");
    assert!(step(&map).contains("text_size_13"), "{map}");
}

#[test]
fn only_a_duration_of_a_calculation_is_proposed() {
    let calculated = "scene App {\n  fact t = 0\n  let a = t\n  box { show: t > 250ms }\n  box { show: t > 250ms }\n  box { show: t > 0.25s }\n}\n";
    let map = Project::new("calculated", &[("app.plm", calculated)]).map();
    assert_eq!(answer(&map, "duration"), "absent", "{map}");
    assert!(step(&map).contains("duration_250ms"), "{map}");

    let written =
        "scene App {\n  box { opacity: 1 ~200ms }\n  box { opacity: 0 ~200ms }\n  box { opacity: 1 ~200ms }\n}\n";
    let map = Project::new("written", &[("app.plm", written)]).map();
    assert_eq!(answer(&map, "duration"), "not needed", "{map}");
    assert!(map.contains("repeated, but the language takes no name here: 200ms ×3"), "{map}");
    assert!(!step(&map).contains("200ms"), "{map}");
}

#[test]
fn a_missing_import_and_a_generated_file_are_to_check() {
    let missing = "import \"gone.plm\"\nscene App { box { } }\n";
    let map = Project::new("missing", &[("app.plm", missing)]).map();
    assert_eq!(answer(&map, "colour"), "to check", "{map}");
    assert!(map.contains("app.plm:1: gone.plm"), "{map}");

    let library = "// Generated by make.py: do not edit.\nlibrary Lang {\n  component Mark() {\n    box { color: #abcdef }\n    box { color: #abcdef }\n    box { color: #abcdef }\n  }\n}\n";
    let scene = "import \"lang.plm\"\nscene App { Mark() }\n";
    let map = Project::new("generated", &[("app.plm", scene), ("lang.plm", library)]).map();
    assert_eq!(answer(&map, "colour"), "to check", "{map}");
    assert!(!step(&map).contains("lang.plm:4"), "{map}");
}

#[test]
fn two_scenes_share_a_library_and_an_example_does_not_count() {
    let scene = |name: &str| scene_with("import \"kit.plm\"\n", 3, "#445566").replace("App", name);
    let project = Project::new(
        "shared",
        &[
            ("kit.plm", "library Kit {\n  let gap = 4\n}\n"),
            ("one.plm", &scene("One")),
            ("two.plm", &scene("Two")),
            ("examples/three.plm", &boxes(3, "#778899")),
        ],
    );
    let map = project.map();
    let step = step(&map);
    assert!(step.contains("create theme.plm"), "{map}");
    assert!(step.contains("import \"theme.plm\""), "{map}");
    assert!(!step.contains("#778899"), "{map}");
    assert!(map.contains("test, example or prototype"), "{map}");
}

#[test]
fn a_value_a_prototype_scene_reads_too_goes_to_a_library() {
    let scene = |name: &str| format!("scene {name} {{\n  include \"boxes.plm\"\n}}\n");
    let part = "part Boxes {\n  box { color: #445566 }\n  box { color: #445566 }\n  box { color: #445566 }\n}\n";
    let project = Project::new(
        "prototype-reader",
        &[("app.plm", &scene("App")), ("try-prototype.plm", &scene("Try")), ("boxes.plm", part)],
    );
    let map = project.map();
    assert!(step(&map).contains("create theme.plm"), "{map}");
    assert!(step(&map).contains("try-prototype.plm adds `import \"theme.plm\"`"), "{map}");
}

#[test]
fn every_cited_place_holds_the_value() {
    let files = [
        (
            "app.plm",
            "import \"kit/a.plm\"\nscene App {\n  let ink = #101010\n  A()\n  B()\n  box { color: #101010 }\n}\n",
        ),
        (
            "kit/a.plm",
            "library Kit {\n  component A() {\n    box { color: #101010; shadow: 0, 1, 2, #202020 }\n    text \"x\" { size: 12; color: #202020 }\n  }\n  component B() {\n    text \"y\" { size: 12; color: #202020 }\n    text \"z\" { size: 12; color: #101010 }\n  }\n}\n",
        ),
    ];
    let project = Project::new("places", &files);
    let map = project.map();
    let mut cited = 0;
    let mut value = None;
    for line in step(&map).lines() {
        // `- #101010 ... at`, then `    app.plm:6 (written #111)` for each file of that value.
        if let Some(head) = line.strip_prefix("- ").and_then(|line| line.strip_suffix(" at")) {
            value = head.split_whitespace().next();
            continue;
        }
        let Some(file) = line.strip_prefix("    ").filter(|_| value.is_some()) else {
            value = None;
            continue;
        };
        let (value, (path, numbers)) = (value.unwrap(), file.split_once(':').unwrap());
        let content = files.iter().find(|(name, _)| *name == path).unwrap_or_else(|| panic!("{line}: {map}")).1;
        for number in numbers.split(',') {
            let number: String = number.chars().take_while(char::is_ascii_digit).collect();
            let written = content.lines().nth(number.parse::<usize>().unwrap() - 1).unwrap();
            assert!(written.contains(value), "{value} {path}:{number}: {written}");
            cited += 1;
        }
    }
    assert!(cited >= 9, "{map}");
    let json = project.told(&["--structure", "--format", "json"]);
    let mut listed = 0;
    for place in json.split("{\"path\":\"").skip(1) {
        let Some((path, rest)) = place.split_once("\",\"line\":") else { continue };
        let Some((number, rest)) = rest.split_once(",\"written\":\"") else { continue };
        let written = rest.split('"').next().unwrap();
        let content = files.iter().find(|(name, _)| *name == path).unwrap().1;
        assert!(
            content.lines().nth(number.parse::<usize>().unwrap() - 1).unwrap().contains(written),
            "{path}:{number}"
        );
        listed += 1;
    }
    assert!(listed >= 9, "{json}");
}

#[test]
fn json_says_what_the_text_says_twice_alike_and_writes_nothing() {
    let project = Project::new("json", &[("app.plm", &boxes(3, "#123456"))]);
    let before = project.content();
    let map = project.map();
    let json = project.told(&["--structure", "--format", "json"]);
    assert_eq!(map, project.map());
    assert_eq!(json, project.told(&["--structure", "--format", "json"]));
    assert_eq!(before, project.content());
    assert!(json.starts_with("{\"format_version\":1,"), "{json}");
    assert_eq!(json.lines().count(), 1, "{json}");
    assert!(json.contains("\"answer\":\"absent\""), "{json}");
    for line in map.lines() {
        let line = line.trim().replace('\\', "\\\\").replace('"', "\\\"");
        assert!(json.contains(&line), "{line}: {json}");
    }
    assert_eq!(project.run(&["--structure", "--format", "github"]).status.code(), Some(2));
}

const THEME: &str = "library Theme {\n  let INK = #f5f7f5\n}\n";

/// A scene that imports the theme, with `body` from its line 3.
fn themed(body: &str) -> String {
    format!("import \"theme.plm\"\nscene App {{\n{body}}}\n")
}

fn json_of(project: &Project) -> String {
    project.told(&["--structure", "--format", "json"])
}

#[test]
fn a_local_let_of_the_same_value_is_a_duplicate_to_delete() {
    let scene = themed("  let INK = #F5F7F5\n  box { color: INK }\n");
    let project = Project::new("dup-scene", &[("app.plm", &scene), ("theme.plm", THEME)]);
    let map = project.map();
    assert!(step(&map).contains("delete the local `let INK` at app.plm:3: it repeats theme.plm:2"), "{map}");
    let json = json_of(&project);
    assert!(json.contains("\"duplicates\":[{\"name\":\"INK\",\"path\":\"app.plm\",\"line\":3"), "{json}");

    let scene = themed("  component Tile() {\n    let INK = #f5f7f5\n    box { color: INK }\n  }\n  Tile()\n");
    let map = Project::new("dup-component", &[("app.plm", &scene), ("theme.plm", THEME)]).map();
    assert!(step(&map).contains("delete the local `let INK` at app.plm:4: it repeats theme.plm:2"), "{map}");
}

#[test]
fn a_local_let_of_another_value_is_kept_as_an_override() {
    let cases = [
        ("over-scene", themed("  let INK = #ff0000\n  box { color: INK }\n"), "app.plm:3"),
        (
            "over-component",
            themed("  component Tile() {\n    let INK = #ff0000\n    box { color: INK }\n  }\n  Tile()\n"),
            "app.plm:4",
        ),
    ];
    for (name, scene, place) in cases {
        let project = Project::new(name, &[("app.plm", &scene), ("theme.plm", THEME)]);
        let map = project.map();
        assert!(map.contains("local overrides, kept"), "{map}");
        assert!(map.contains(&format!("`INK` at {place}: #ff0000 here, #f5f7f5 in theme.plm:2")), "{map}");
        assert!(step(&map).contains("nothing to propose"), "{map}");
        assert_eq!(answer(&map, "colour"), "present", "{map}");
        let json = json_of(&project);
        assert!(json.contains("\"overrides\":[{\"name\":\"INK\""), "{json}");
        assert!(json.contains("\"duplicates\":[]"), "{json}");
    }
}

#[test]
fn a_parameter_whose_default_is_the_common_value_is_neither() {
    let scene = themed("  component Tile(ink: color = INK) { box { color: ink } }\n  Tile()\n  Tile(ink: #ff0000)\n");
    let project = Project::new("param", &[("app.plm", &scene), ("theme.plm", THEME)]);
    let map = project.map();
    assert!(!map.contains("local overrides"), "{map}");
    assert!(!map.contains("delete the local"), "{map}");
    assert_eq!(answer(&map, "colour"), "present", "{map}");
    assert!(json_of(&project).contains("\"overrides\":[]"));
}

#[test]
fn a_library_keeps_its_own_name_before_that_of_the_scene() {
    let kit = "library Kit {\n  let INK = #f5f7f5\n  component Card() {\n    box { color: #f5f7f5 }\n    box { color: #f5f7f5 }\n    box { color: #f5f7f5 }\n  }\n}\n";
    let scene = "import \"kit.plm\"\nscene App {\n  let INK = #f5f7f5\n  Card()\n}\n";
    let project = Project::new("visible", &[("app.plm", scene), ("kit.plm", kit)]);
    let map = project.map();
    assert!(step(&map).contains("use `INK`, declared in kit.plm:2"), "{map}");
    assert!(step(&map).contains("delete the local `let INK` at app.plm:3"), "{map}");
    assert!(json_of(&project).contains("\"destination\":\"kit.plm\""));
}

#[test]
fn a_place_in_a_library_takes_no_name_of_the_scene() {
    let kit = "library Kit {\n  component Card() {\n    box { color: #123456 }\n    box { color: #123456 }\n    box { color: #123456 }\n  }\n}\n";
    let scene = "import \"kit.plm\"\nscene App {\n  let INK = #123456\n  Card()\n}\n";
    let project = Project::new("in-library", &[("app.plm", scene), ("kit.plm", kit)]);
    let map = project.map();
    assert!(!step(&map).contains("use `INK`, declared in app.plm"), "{map}");
    assert!(step(&map).contains("move `INK` from app.plm:3 to kit.plm"), "{map}");
    assert!(step(&map).contains("complete kit.plm"), "{map}");
    assert!(json_of(&project).contains("\"destination\":\"kit.plm\""));
}

#[test]
fn a_scene_to_check_blocks_no_other() {
    let part = "part Boxes {\n  box { color: #445566 }\n  box { color: #445566 }\n  box { color: #445566 }\n}\n";
    let app = "scene App {\n  include \"boxes.plm\"\n}\n";
    let bench = "import \"gone.plm\"\nscene Bench {\n  include \"boxes.plm\"\n}\n";
    let project = Project::new("blocked", &[("app.plm", app), ("bench.plm", bench), ("boxes.plm", part)]);
    let map = project.map();
    assert_eq!(answer(&map, "colour"), "absent", "{map}");
    assert!(map.contains("values of the project: absent"), "{map}");
    assert!(map.contains("to check, not judged: scene Bench (bench.plm): not found bench.plm:1: gone.plm"), "{map}");
    assert!(step(&map).contains("also read by bench.plm, which is to check: bench.plm, boxes.plm"), "{map}");
    let json = json_of(&project);
    assert!(json.contains("\"answer\":\"absent\""), "{json}");
    assert!(json.contains("{\"file\":\"boxes.plm\",\"scenes\":[\"bench.plm\"]}"), "{json}");
}

#[test]
fn a_sort_of_a_scene_is_not_scattered() {
    let part =
        "part Shared {\n  text \"a\" { size: 11.5 }\n  text \"b\" { size: 11.5 }\n  text \"c\" { size: 11.5 }\n}\n";
    let one = "scene One {\n  include \"shared.plm\"\n  text \"d\" { size: 13 }\n  text \"e\" { size: 13 }\n  text \"f\" { size: 13 }\n}\n";
    let two = "scene Two {\n  include \"shared.plm\"\n}\n";
    let other = "scene Three {\n  text \"g\" { size: 17 }\n  text \"h\" { size: 17 }\n  text \"i\" { size: 17 }\n}\n";
    let files = [("one.plm", one), ("two.plm", two), ("shared.plm", part), ("three.plm", other)];
    let project = Project::new("scattered", &files);
    let map = project.map();
    let line = |value: &str| step(&map).lines().find(|line| line.starts_with(value)).unwrap().to_owned();
    assert!(line("- 11.5 ").contains("in theme.plm"), "{map}");
    assert!(line("- 13 ").contains("in theme.plm"), "{map}");
    assert!(line("- 17 ").contains("in three.plm"), "{map}");
    assert!(step(&map).contains("one.plm adds `import \"theme.plm\"`"), "{map}");
    assert!(json_of(&project).contains("\"destination\":\"three.plm\""));
}

#[test]
fn a_new_file_goes_beside_the_library_of_another_sort() {
    let palette = "library Palette {\n  let INK = #010203\n}\n";
    let scene = |name: &str| {
        format!(
            "import \"common/palette.plm\"\nscene {name} {{\n  text \"a\" {{ size: 13; color: INK }}\n  text \"b\" {{ size: 13 }}\n  text \"c\" {{ size: 13 }}\n}}\n"
        )
    };
    let project = Project::new(
        "beside",
        &[("one.plm", &scene("One")), ("two.plm", &scene("Two")), ("common/palette.plm", palette)],
    );
    let map = project.map();
    assert!(step(&map).contains("create common/theme.plm"), "{map}");
    assert!(json_of(&project).contains("\"path\":\"common/theme.plm\""));
}

#[test]
fn a_proposed_name_is_told_provisional_and_the_project_names_are_cited() {
    let scene = "scene App {\n  let ink = #000001\n  let paper = #000002\n  let edge = #000003\n  let last = #000004\n  box { color: #8b8f95 }\n  box { color: #8b8f95 }\n  box { border: 1, #8b8f95 }\n}\n";
    let project = Project::new("provisional", &[("app.plm", scene)]);
    let map = project.map();
    let step = step(&map);
    assert!(step.contains("provisional name `tint_8b8f95`"), "{map}");
    assert!(step.contains("name it after the role"), "{map}");
    assert!(step.contains("keep the provisional name only if no role stands out"), "{map}");
    assert!(step.contains("if they play several roles, one name per role"), "{map}");
    let names = step.lines().find(|line| line.contains("names the project already uses")).unwrap();
    assert_eq!(names.matches('`').count(), 6, "{map}");
    let json = json_of(&project);
    assert!(json.contains("\"provisional\":true"), "{json}");
    assert!(json.contains("\"known_names\":[\""), "{json}");
}

#[test]
fn places_are_grouped_by_file_in_the_text_only() {
    let project = Project::new("grouped", &[("app.plm", &boxes(3, "#123456"))]);
    let map = project.map();
    assert!(step(&map).contains("at\n    app.plm:2,3,4"), "{map}");
    let json = json_of(&project);
    for line in [2, 3, 4] {
        assert!(json.contains(&format!("{{\"path\":\"app.plm\",\"line\":{line},")), "{json}");
    }
}

#[test]
fn an_override_is_told_even_in_a_scene_to_check() {
    let scene = "import \"theme.plm\"\nimport \"gone.plm\"\nscene App {\n  let INK = max (1, 2)\n}\n";
    let map = Project::new("over-unchecked", &[("app.plm", scene), ("theme.plm", THEME)]).map();
    assert!(map.contains("`INK` at app.plm:4: max(1, 2) here"), "{map}");
}

/// A library that declares `names` and, when `boxes` is not zero, a component writing `#123456`.
fn kit(name: &str, head: &str, names: &str, boxes: usize) -> String {
    let inside = "    box { color: #123456 }\n".repeat(boxes);
    format!("{head}library {name} {{\n{names}  component {name}Card() {{\n{inside}  }}\n}}\n")
}

const APP_AB: &str = "import \"a.plm\"\nimport \"b.plm\"\nscene App {\n  ACard()\n  BCard()\n}\n";

#[test]
fn the_name_of_the_file_of_the_place_comes_first() {
    let first = kit("A", "", "  let A_INK = #123456\n", 0);
    let second = kit("B", "", "  let B_INK = #123456\n", 3);
    let map = Project::new("own-name", &[("app.plm", APP_AB), ("a.plm", &first), ("b.plm", &second)]).map();
    assert!(step(&map).contains("use `B_INK`, declared in b.plm:2"), "{map}");
    assert!(!step(&map).contains("b.plm adds"), "{map}");
}

#[test]
fn a_name_no_place_sees_comes_with_its_import() {
    let first = kit("A", "", "  let A_INK = #123456\n", 0);
    let second = kit("B", "", "", 3);
    let map = Project::new("import-name", &[("app.plm", APP_AB), ("a.plm", &first), ("b.plm", &second)]).map();
    assert!(step(&map).contains("use `A_INK`, declared in a.plm:2"), "{map}");
    assert!(step(&map).contains("b.plm adds `import \"a.plm\"`"), "{map}");
}

#[test]
fn an_import_that_would_close_a_circle_is_not_proposed() {
    let first = kit("A", "import \"b.plm\"\n", "  let A_INK = #123456\n", 0);
    let second = kit("B", "", "", 3);
    let map = Project::new("circle", &[("app.plm", APP_AB), ("a.plm", &first), ("b.plm", &second)]).map();
    assert!(!step(&map).contains("b.plm adds `import \"a.plm\"`"), "{map}");
    assert!(step(&map).contains("move `A_INK` from a.plm:3 to b.plm"), "{map}");
}

#[test]
fn a_library_the_readers_import_comes_before_the_one_that_names_more() {
    let big = "library Big {\n  let one = #000001\n  let two = #000002\n  let three = #000003\n}\n";
    let small = "library Small {\n  let four = #000004\n}\n";
    let scene = |name: &str, more: &str| {
        boxes(3, "#445566").replace("App", name).replacen("scene", &format!("import \"small.plm\"\n{more}scene"), 1)
    };
    let files = [
        ("one.plm", scene("One", "import \"big.plm\"\n")),
        ("two.plm", scene("Two", "")),
        ("big.plm", big.to_owned()),
        ("small.plm", small.to_owned()),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (*path, content.as_str())).collect();
    let map = Project::new("imported-first", &files).map();
    assert!(step(&map).contains("in small.plm"), "{map}");
}

#[test]
fn a_folder_named_after_an_example_is_aside() {
    for folder in ["theme-example", "theme-examples", "a-test", "a-tests", "a-prototype"] {
        let path = format!("{folder}/other.plm");
        let files = [("app.plm", boxes(1, "#111111")), (path.as_str(), boxes(3, "#222222"))];
        let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (*path, content.as_str())).collect();
        let map = Project::new(&format!("suffix-{folder}"), &files).map();
        assert_eq!(answer(&map, "colour"), "not needed", "{map}");
    }
}

#[test]
fn a_mounted_file_sees_no_import_of_the_scene() {
    let unit = "library Unit {\n  component Piece() {\n    let INK = #f5f7f5\n    box { color: INK }\n  }\n}\n";
    let scene = themed("  mount \"unit.plm\" Piece()\n");
    let map = Project::new("mounted-dup", &[("app.plm", &scene), ("theme.plm", THEME), ("unit.plm", unit)]).map();
    assert!(!map.contains("delete the local"), "{map}");
}

#[test]
fn a_part_of_two_scenes_loses_a_let_only_when_both_see_the_name() {
    let part = "part Shared {\n  let INK = #f5f7f5\n  box { color: INK }\n}\n";
    let one = "import \"theme.plm\"\nscene One {\n  include \"shared.plm\"\n}\n";
    let two = "scene Two {\n  include \"shared.plm\"\n}\n";
    let files = [("one.plm", one), ("two.plm", two), ("shared.plm", part), ("theme.plm", THEME)];
    let map = Project::new("part-dup", &files).map();
    assert!(!map.contains("delete the local"), "{map}");

    let two = "import \"theme.plm\"\nscene Two {\n  include \"shared.plm\"\n}\n";
    let files = [("one.plm", one), ("two.plm", two), ("shared.plm", part), ("theme.plm", THEME)];
    let map = Project::new("part-dup-both", &files).map();
    assert!(step(&map).contains("delete the local `let INK` at shared.plm:2"), "{map}");
}

#[test]
fn a_sort_is_not_scattered_by_a_value_beyond_the_cited_ones() {
    let many: String = (1..=10).map(|number| format!("  box {{ color: #0000{number:02} }}\n").repeat(4)).collect();
    let part = "part Shared {\n  box { color: #445566 }\n  box { color: #445566 }\n  box { color: #445566 }\n}\n";
    let one = format!("scene One {{\n  include \"shared.plm\"\n{many}}}\n");
    let two = "scene Two {\n  include \"shared.plm\"\n}\n";
    let files = [("one.plm", one.as_str()), ("two.plm", two), ("shared.plm", part)];
    let map = Project::new("beyond", &files).map();
    let cited: Vec<&str> = step(&map).lines().filter(|line| line.starts_with("- #")).collect();
    assert_eq!(cited.len(), 10, "{map}");
    assert!(cited.iter().all(|line| line.contains("in theme.plm")), "{map}");
}

#[test]
fn a_scene_to_check_for_one_sort_is_not_told_unjudged() {
    let library = "// Generated by make.py: do not edit.\nlibrary Lang {\n  component Mark() {\n    box { color: #abcdef }\n    box { color: #abcdef }\n  }\n}\n";
    let scene = "import \"lang.plm\"\nscene App {\n  Mark()\n  box { color: #abcdef }\n}\n";
    let map = Project::new("one-sort", &[("app.plm", scene), ("lang.plm", library)]).map();
    assert!(!map.contains("not judged: scene App"), "{map}");
    assert!(map.contains("to check for colour: scene App (app.plm)"), "{map}");
}

#[test]
fn a_step_of_duplicates_alone_speaks_of_duplicates() {
    let scene = themed("  let INK = #f5f7f5\n  box { color: INK }\n");
    let map = Project::new("dup-only", &[("app.plm", &scene), ("theme.plm", THEME)]).map();
    let step = step(&map);
    assert!(!step.contains("values above"), "{map}");
    assert!(!step.contains("each repeated value"), "{map}");
    assert!(step.contains("goal: no local `let` or `spring` repeats a common name"), "{map}");
    assert!(step.contains("the duplicates above are no longer told"), "{map}");
}

#[test]
fn a_value_inside_a_computed_let_is_counted_and_replaced_in_place() {
    let scene = "scene App {\n  fact g = 0\n  let st.faint = mix(#8b8f95, #ffffff, g)\n  component Tile() {\n    let tone = mix(#8b8f95, #000000, g)\n  }\n  box { color: #8b8f95 }\n  let ink = #8b8f95\n  let late = g > 250ms\n  let later = g > 250ms\n  let last = min(1, g / 250ms)\n  let n = 13 + g\n  let o = 13 + g\n  let p = 13 + g\n}\n";
    let map = Project::new("computed", &[("app.plm", scene)]).map();
    assert!(step(&map).contains("#8b8f95 (colour, 3 places"), "{map}");
    assert!(step(&map).contains("app.plm:3,5,7\n"), "{map}");
    assert!(step(&map).contains("250ms (duration, 3 places"), "{map}");
    assert_eq!(answer(&map, "text size"), "not needed", "{map}");
    assert!(!map.contains("local overrides") && !map.contains("delete the local"), "{map}");
}

#[test]
fn a_move_and_a_replacement_in_place_are_told_apart() {
    let map = Project::new("apart", &[("app.plm", &boxes(3, "#123456"))]).map();
    let step = step(&map);
    assert!(!step.contains("whose value is a literal)"), "{map}");
    assert!(step.contains("a calculation that holds it stays where it is"), "{map}");
    assert!(step.contains("only the written value is replaced by the name"), "{map}");
    let first = kit("A", "import \"b.plm\"\n", "  let A_INK = #123456\n", 0);
    let second = kit("B", "", "", 3);
    let map = Project::new("apart-move", &[("app.plm", APP_AB), ("a.plm", &first), ("b.plm", &second)]).map();
    assert!(map.contains("only a `let` whose whole value is one literal may be moved"), "{map}");
}

#[test]
fn a_prototype_that_writes_a_cited_value_is_told_left_aside() {
    let files = [("app.plm", boxes(3, "#123456")), ("ball-prototype.plm", boxes(4, "#123456"))];
    let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (*path, content.as_str())).collect();
    let project = Project::new("left-aside", &files);
    let map = project.map();
    assert!(step(&map).contains("left aside: ball-prototype.plm writes these values at 4 places"), "{map}");
    assert!(json_of(&project).contains("\"left_aside\":[{\"file\":\"ball-prototype.plm\",\"places\":4}]"));
}

#[test]
fn the_images_are_told_with_their_command_and_their_limits() {
    let map = Project::new("images", &[("app.plm", &boxes(3, "#123456"))]).map();
    let step = step(&map);
    assert!(step.contains("pleamar --scene app.plm --film <new folder> --seconds 2"), "{map}");
    assert!(step.contains("the logic of the scene really runs"), "{map}");
    assert!(step.contains("a scene at rest shows neither its pages nor its menus"), "{map}");
    assert!(step.contains("--mouse") && step.contains("emit:"), "{map}");
}

#[test]
fn a_property_is_not_asked_as_a_role() {
    let scene = "scene App {\n  box { color: #202021 }\n  box { fill: #202021 }\n  box { glow: #202021 }\n}\n";
    let map = Project::new("property", &[("app.plm", scene)]).map();
    assert!(!map.contains("one role or several?"), "{map}");
}

#[test]
fn the_step_says_it_comes_back_and_when_to_stop() {
    let map = Project::new("again", &[("app.plm", &boxes(3, "#123456"))]).map();
    let step = step(&map);
    assert!(step.contains("it gives a new step 1 with the next values"), "{map}");
    assert!(step.contains("the work is done when no value is told any more"), "{map}");
}

#[test]
fn the_answers_are_explained_at_their_first_use() {
    let map = Project::new("words", &[("app.plm", &boxes(3, "#123456"))]).map();
    let second = map.lines().nth(3).unwrap();
    for word in ["absent:", "bypassed:", "present:", "not needed:", "to check:"] {
        assert!(second.contains(word), "{map}");
    }
}

#[test]
fn a_name_may_hold_a_dot() {
    let map = Project::new("dot", &[("app.plm", &boxes(3, "#123456"))]).map();
    assert!(step(&map).contains("a name may hold a dot (`font.body`)"), "{map}");
}

#[test]
fn each_file_of_a_value_has_its_own_line() {
    let part = "part Boxes {\n  box { color: #445566 }\n  box { color: #445566 }\n}\n";
    let scene = "scene App {\n  include \"boxes.plm\"\n  box { color: #445566 }\n}\n";
    let map = Project::new("lines", &[("app.plm", scene), ("boxes.plm", part)]).map();
    assert!(step(&map).contains("at\n    app.plm:3\n    boxes.plm:2,3\n"), "{map}");
}

#[test]
fn a_theme_that_would_close_a_circle_is_not_the_destination() {
    let theme = "import \"b.plm\"\nlibrary Theme {\n  let other = #000001\n}\n";
    let second = kit("B", "", "", 3);
    let scene = "import \"theme.plm\"\nimport \"b.plm\"\nscene One {\n  BCard()\n}\n";
    let two = "import \"b.plm\"\nscene Two {\n  BCard()\n}\n";
    let files = [("one.plm", scene), ("two.plm", two), ("theme.plm", theme), ("b.plm", &second)];
    let map = Project::new("circle-theme", &files).map();
    assert!(!step(&map).contains("in theme.plm"), "{map}");
    assert!(!step(&map).contains("b.plm adds `import \"theme.plm\"`"), "{map}");
    assert!(step(&map).contains("create theme_2.plm"), "{map}");
}

#[test]
fn a_name_that_a_place_does_not_see_is_not_attached_to_the_value() {
    let unit = "library Unit {\n  let hidden = #123456\n  component Piece() {\n    box { color: #000001 }\n  }\n}\n";
    let scene = "scene App {\n  mount \"unit.plm\" Piece()\n  box { color: #123456 }\n  box { color: #123456 }\n  box { color: #123456 }\n}\n";
    let project = Project::new("unseen", &[("app.plm", scene), ("unit.plm", unit)]);
    let json = json_of(&project);
    let judged = json.split("\"instruction\"").next().unwrap();
    assert!(judged.contains("\"value\":\"#123456\",\"named\":null"), "{json}");
}

#[test]
fn both_parts_of_the_json_attach_the_name_of_the_file_of_the_places() {
    let part = "part P {\n  let b = #123456\n  box { color: #123456 }\n  box { color: #123456 }\n  box { color: #123456 }\n}\n";
    let scene = "scene App {\n  let a = #123456\n  include \"p.plm\"\n}\n";
    let project = Project::new("one-ranking", &[("app.plm", scene), ("p.plm", part)]);
    let json = json_of(&project);
    let (judged, told) = json.split_once("\"instruction\"").unwrap();
    assert!(judged.contains("\"named\":{\"name\":\"b\""), "{json}");
    assert!(!judged.contains("\"named\":{\"name\":\"a\""), "{json}");
    assert!(told.contains("\"values\":[{\"name\":\"b\""), "{json}");
}

#[test]
fn another_library_of_the_sort_is_tried_before_the_theme_when_one_closes_a_circle() {
    let first = kit("A", "import \"b.plm\"\n", "  let A_INK = #000001\n  let A_PAPER = #000002\n", 0);
    let second = kit("B", "", "", 3);
    let third = "library C {\n  let C_INK = #000003\n}\n";
    let scene = "import \"a.plm\"\nimport \"b.plm\"\nimport \"c.plm\"\nscene App {\n  ACard()\n  BCard()\n}\n";
    let two = "import \"b.plm\"\nscene Two {\n  BCard()\n}\n";
    let files = [("app.plm", scene), ("two.plm", two), ("a.plm", &first), ("b.plm", &second), ("c.plm", third)];
    let map = Project::new("circle-next", &files).map();
    assert!(step(&map).contains("in c.plm"), "{map}");
    assert!(!step(&map).contains("theme"), "{map}");
}

#[test]
fn a_scene_that_imports_a_changed_file_is_checked() {
    let scene = themed("  box { color: #123456 }\n  box { color: #123456 }\n  box { color: #123456 }\n");
    let other = "import \"theme.plm\"\nscene Other {\n  box { color: INK }\n}\n";
    let files = [("app.plm", scene.as_str()), ("theme.plm", THEME), ("ball-prototype.plm", other)];
    let project = Project::new("importer-checked", &files);
    let map = project.map();
    assert!(step(&map).contains("- pleamar --check ball-prototype.plm"), "{map}");
    assert!(!step(&map).contains("--scene ball-prototype.plm"), "{map}");
}

#[test]
fn the_text_check_comes_first_and_the_images_complete_it() {
    let map = Project::new("text-check", &[("app.plm", &boxes(3, "#123456"))]).map();
    let step = step(&map);
    let checks = step.split("\nchecks\n").nth(1).unwrap();
    assert!(checks.starts_with("- text first: put each value back"), "{map}");
    assert!(checks.contains("#fff"), "{map}");
    assert!(checks.contains("film both versions at the same time"), "{map}");
}

#[test]
fn the_end_of_a_step_and_of_the_work_are_said_once() {
    let map = Project::new("end", &[("app.plm", &boxes(3, "#123456"))]).map();
    let step = step(&map);
    assert!(
        step.contains("this step is done when the checks pass and the values cited above are no longer told"),
        "{map}"
    );
    assert!(step.contains("it gives a new step 1"), "{map}");
    assert!(step.contains("the work is done when no value is told any more"), "{map}");
    assert_eq!(step.matches("done when").count(), 2, "{map}");
}

#[test]
fn a_move_is_spoken_of_only_when_a_value_says_move() {
    let map = Project::new("no-move", &[("app.plm", &boxes(3, "#123456"))]).map();
    assert!(!step(&map).contains("says `move`"), "{map}");
}

#[test]
fn a_shared_scale_is_accepted_for_text_sizes() {
    let sizes = "  text \"x\" { size: 12 }\n".repeat(3);
    let map = Project::new("scale", &[("app.plm", &format!("scene App {{\n{sizes}}}\n"))]).map();
    assert!(step(&map).contains("`font.body`, `font.caption`"), "{map}");
    let map = Project::new("no-scale", &[("app.plm", &boxes(3, "#123456"))]).map();
    assert!(!step(&map).contains("`font.caption`"), "{map}");
}

#[test]
fn the_names_cited_are_told_as_examples() {
    let scene = "scene App {\n  let ink = #000001\n  box { color: #8b8f95 }\n  box { color: #8b8f95 }\n  box { color: #8b8f95 }\n}\n";
    let map = Project::new("examples", &[("app.plm", scene)]).map();
    assert!(step(&map).contains("these are only examples"), "{map}");
    assert!(step(&map).contains("search the whole project for the name you choose"), "{map}");
}

/// The destinations and imports of the step, in the text.
fn files_of_step(step: &str) -> Vec<&str> {
    let lines = step.lines().skip_while(|line| *line != "files").skip(1);
    lines.take_while(|line| line.starts_with("- ")).collect()
}

fn scene_with(imports: &str, count: usize, colour: &str) -> String {
    format!("{imports}{}", boxes(count, colour))
}

#[test]
fn scenes_that_share_no_file_are_not_linked_by_a_value() {
    let scene = boxes(3, "#123456");
    let files = [("horloge/horloge.plm", scene.as_str()), ("meteo/meteo.plm", scene.as_str())];
    let map = Project::new("apart", &files).map();
    let step = step(&map);
    let told = files_of_step(step);
    assert_eq!(told.len(), 2, "{map}");
    assert!(told[0].starts_with("- complete horloge/horloge.plm:"), "{map}");
    assert!(told[1].starts_with("- complete meteo/meteo.plm:"), "{map}");
    assert!(!step.contains("theme.plm") && !step.contains("adds `import"), "{map}");
    assert!(step.contains("#123456 is repeated in scenes that share no file"), "{map}");
    assert!(step.contains("Default: keep them apart"), "{map}");
}

#[test]
fn scenes_linked_by_a_library_keep_one_destination() {
    let library = "library Kit {\n  let gap = 4\n}\n";
    let scene = scene_with("import \"../kit.plm\"\n", 3, "#123456");
    let files = [("kit.plm", library), ("a/a.plm", scene.as_str()), ("b/b.plm", scene.as_str())];
    let map = Project::new("linked", &files).map();
    let step = step(&map);
    assert_eq!(files_of_step(step).len(), 1, "{map}");
    assert!(files_of_step(step)[0].starts_with("- create theme.plm:"), "{map}");
    assert!(!step.contains("share no file"), "{map}");
}

#[test]
fn scenes_linked_step_by_step_are_one_group_apart_from_the_others() {
    let kit = "library Kit {\n  let gap = 4\n}\n";
    let box_library = "library Box {\n  let side = 4\n}\n";
    let first = scene_with("import \"../one.plm\"\n", 3, "#123456");
    let middle = scene_with("import \"../one.plm\"\nimport \"../two.plm\"\n", 3, "#123456");
    let last = scene_with("import \"../two.plm\"\n", 3, "#123456");
    let alone = boxes(3, "#123456");
    let files = [
        ("m/one.plm", kit),
        ("m/two.plm", box_library),
        ("m/a/a.plm", first.as_str()),
        ("m/b/b.plm", middle.as_str()),
        ("m/c/c.plm", last.as_str()),
        ("n/n.plm", alone.as_str()),
    ];
    let map = Project::new("chain", &files).map();
    let step = step(&map);
    let told = files_of_step(step);
    assert_eq!(told.len(), 2, "{map}");
    assert!(told[0].starts_with("- create m/theme.plm:"), "{map}");
    assert!(told[1].starts_with("- complete n/n.plm:"), "{map}");
}

#[test]
fn an_existing_library_serves_only_the_group_that_reaches_it() {
    let theme = "library Theme {\n  let ink = #654321\n}\n";
    let reaching = scene_with("import \"theme.plm\"\n", 3, "#123456");
    let shared = "library Kit {\n  let gap = 4\n}\n";
    let other = scene_with("import \"kit.plm\"\n", 3, "#123456");
    let files = [
        ("a/theme.plm", theme),
        ("a/a.plm", reaching.as_str()),
        ("b/kit.plm", shared),
        ("b/one.plm", other.as_str()),
        ("b/two.plm", other.as_str()),
    ];
    let map = Project::new("reached", &files).map();
    let step = step(&map);
    let told = files_of_step(step);
    assert!(told.iter().any(|line| line.starts_with("- create b/theme.plm:")), "{map}");
    assert!(told.iter().any(|line| line.starts_with("- complete a/theme.plm:")), "{map}");
    assert!(!told.iter().any(|line| line.contains("a/theme.plm") && line.contains("b/")), "{map}");
}

#[test]
fn a_value_written_once_in_a_group_gives_it_nothing() {
    let often = boxes(3, "#123456");
    let once = boxes(1, "#123456");
    let map = Project::new("single", &[("a/a.plm", often.as_str()), ("b/b.plm", once.as_str())]).map();
    let step = step(&map);
    assert_eq!(files_of_step(step).len(), 1, "{map}");
    let instruction = step.split("\nthis step is done").next().unwrap();
    assert!(!instruction.contains("b/") && !instruction.contains("share no file"), "{map}");
}

/// A library with a component that writes the colour three times.
fn painted(name: &str, component: &str) -> String {
    let one = "    box { at: 2, 2; size: 4, 4; color: #123456 }\n";
    format!("library {name} {{\n  component {component}() {{\n    size: 4, 4\n{}  }}\n}}\n", one.repeat(3))
}

#[test]
fn a_scene_set_aside_that_reads_two_groups_gets_each_name_once() {
    let (first, second) = (painted("KitA", "Tile"), painted("KitB", "Chip"));
    let uses = |component: &str| format!("import \"kit.plm\"\nscene App {{\n  {component}()\n}}\n");
    let (tile, chip) = (uses("Tile"), uses("Chip"));
    let show = "import \"../a/kit.plm\"\nimport \"../b/kit.plm\"\nscene Show {\n  Tile()\n  Chip()\n}\n";
    let files = [
        ("a/kit.plm", first.as_str()),
        ("a/one.plm", tile.as_str()),
        ("a/two.plm", tile.as_str()),
        ("b/kit.plm", second.as_str()),
        ("b/one.plm", chip.as_str()),
        ("b/two.plm", chip.as_str()),
        ("examples/show.plm", show),
    ];
    let map = Project::new("aside-reads-two", &files).map();
    let step = step(&map);
    assert!(step.contains("`let tint_123456 = #123456`"), "{map}");
    assert!(step.contains("`let tint_123456_2 = #123456`"), "{map}");
}

#[test]
fn a_question_that_two_groups_share_is_asked_once() {
    let theme = "library Theme {\n  let INK = #123456\n}\n";
    let scene = scene_with("import \"theme.plm\"\n", 3, "#123456");
    let files =
        [("a/theme.plm", theme), ("a/a.plm", scene.as_str()), ("b/theme.plm", theme), ("b/b.plm", scene.as_str())];
    let map = Project::new("question", &files).map();
    assert_eq!(step(&map).matches("`INK` exists: does it mean").count(), 1, "{map}");
}

#[test]
fn two_groups_of_one_folder_get_two_files_of_values() {
    let kit = "library Kit {\n  let gap = 4\n}\n";
    let box_library = "library Box {\n  let side = 4\n}\n";
    let first = scene_with("import \"one.plm\"\n", 3, "#123456");
    let second = scene_with("import \"two.plm\"\n", 3, "#123456");
    let files = [
        ("m/one.plm", kit),
        ("m/two.plm", box_library),
        ("m/a.plm", first.as_str()),
        ("m/b.plm", first.as_str()),
        ("m/c.plm", second.as_str()),
        ("m/d.plm", second.as_str()),
    ];
    let map = Project::new("one-folder", &files).map();
    let told = files_of_step(step(&map));
    assert_eq!(told.len(), 2, "{map}");
    assert!(told[0].starts_with("- create m/theme.plm:"), "{map}");
    assert!(told[1].starts_with("- create m/theme_2.plm:"), "{map}");
}

#[test]
fn a_value_of_several_groups_counts_once_among_the_cited_ones() {
    let colours: String =
        (10..22).map(|one| format!("  box {{ size: 4, 4; color: #1234{one} }}\n").repeat(3)).collect();
    let scene = format!("scene App {{\n{colours}}}\n");
    let project = Project::new("cited", &[("a/a.plm", scene.as_str()), ("b/b.plm", scene.as_str())]);
    let map = project.map();
    let step = step(&map);
    assert!(step.contains("and 2 more:"), "{map}");
    assert_eq!(step.matches("`let tint_").count(), 20, "{map}");
    let json = json_of(&project);
    let apart: Vec<String> = (10..20).map(|one| format!("\"#1234{one}\"")).collect();
    assert!(json.contains(&format!("\"apart\":[{}]", apart.join(","))), "{json}");
}

/// Two groups, each with a `let INK` of a scene that moves to its library, and `show` set aside.
fn two_inks(name: &str, show: Option<&str>) -> Project {
    let scene = |component: &str, colour: &str| {
        let ink = format!("  let INK = {colour}\n  box {{ at: 2, 2; size: 4, 4; color: INK }}\n");
        format!(
            "import \"kit.plm\"\nscene App {{\n{ink}  box {{ at: 2, 2; size: 4, 4; color: {colour} }}\n  {component}()\n}}\n"
        )
    };
    let kit = |library: &str, component: &str, colour: &str| painted(library, component).replace("#123456", colour);
    let (first, second) = (kit("KitA", "Tile", "#123456"), kit("KitB", "Chip", "#654321"));
    let (tile, chip) = (scene("Tile", "#123456"), scene("Chip", "#654321"));
    let uses = |component: &str| format!("import \"kit.plm\"\nscene App {{\n  {component}()\n}}\n");
    let (other_tile, other_chip) = (uses("Tile"), uses("Chip"));
    let mut files = vec![
        ("a/kit.plm", first.as_str()),
        ("a/one.plm", tile.as_str()),
        ("a/two.plm", other_tile.as_str()),
        ("b/kit.plm", second.as_str()),
        ("b/one.plm", chip.as_str()),
        ("b/two.plm", other_chip.as_str()),
    ];
    files.extend(show.map(|show| ("examples/show.plm", show)));
    Project::new(name, &files)
}

#[test]
fn a_name_moved_by_two_groups_that_a_scene_set_aside_reads_is_told() {
    let show = "import \"../a/kit.plm\"\nimport \"../b/kit.plm\"\nscene Show {\n  Tile()\n  Chip()\n}\n";
    let project = two_inks("two-inks", Some(show));
    let map = project.map();
    let asked = "- `INK` moves to a/theme.plm (from a/one.plm:3) and to b/theme.plm (from b/one.plm:3), and examples/show.plm, set aside, reads both: it would get the name twice, and one value would win there. Default: name the one of b/theme.plm `INK_2`, at its `let` and wherever it is read: each scene then draws what it draws today";
    assert!(step(&map).contains(asked), "{map}");
    assert!(step(&map).contains("`let INK = #654321`"), "{map}");
    let json = json_of(&project);
    let told = "\"same_names\":[{\"name\":\"INK\",\"other_name\":\"INK_2\",\"files\":[{\"destination\":\"a/theme.plm\",\"moved_from\":\"a/one.plm:3\"},{\"destination\":\"b/theme.plm\",\"moved_from\":\"b/one.plm:3\"}],\"scenes\":[\"examples/show.plm\"]}]";
    assert!(json.contains(told), "{json}");
}

#[test]
fn a_name_moved_by_two_groups_that_nothing_reads_together_is_not_told() {
    let project = two_inks("two-inks-apart", None);
    let map = project.map();
    assert_eq!(step(&map).matches("move `INK` from").count(), 2, "{map}");
    assert!(!step(&map).contains("the name twice"), "{map}");
    assert!(!json_of(&project).contains("same_names"), "{map}");
}

#[test]
fn a_name_that_two_libraries_give_up_is_asked_once_with_both_moved() {
    // Each `INK` is in a library that imports the one painting the colour: it cannot stay there.
    let theme = |name: &str, colour: &str| format!("library {name} {{\n  let INK = {colour}\n}}\n");
    let kit = |library: &str, component: &str, colour: &str| painted(library, component).replace("#123456", colour);
    let theme_of = |name: &str, colour: &str| format!("import \"kit.plm\"\n{}", theme(name, colour));
    let (first, second) = (theme_of("ThemeA", "#123456"), theme_of("ThemeB", "#654321"));
    let (first_kit, second_kit) = (kit("KitA", "Tile", "#123456"), kit("KitB", "Chip", "#654321"));
    let uses = |component: &str| format!("import \"theme.plm\"\nscene App {{\n  {component}()\n}}\n");
    let (tile, chip) = (uses("Tile"), uses("Chip"));
    let show = "import \"../a/theme.plm\"\nimport \"../b/theme.plm\"\nscene Show {\n  Tile()\n  Chip()\n}\n";
    let files = [
        ("a/kit.plm", first_kit.as_str()),
        ("a/theme.plm", first.as_str()),
        ("a/one.plm", tile.as_str()),
        ("a/two.plm", tile.as_str()),
        ("b/kit.plm", second_kit.as_str()),
        ("b/theme.plm", second.as_str()),
        ("b/one.plm", chip.as_str()),
        ("b/two.plm", chip.as_str()),
        ("examples/show.plm", show),
    ];
    let project = Project::new("two-inks-given-up", &files);
    let map = project.map();
    assert_eq!(step(&map).matches("the name twice").count(), 1, "{map}");
    let json = json_of(&project);
    let told = "\"same_names\":[{\"name\":\"INK\",\"other_name\":\"INK_2\",\"files\":[{\"destination\":\"a/theme_2.plm\",\"moved_from\":\"a/theme.plm:3\"},{\"destination\":\"b/theme_2.plm\",\"moved_from\":\"b/theme.plm:3\"}],\"scenes\":[\"examples/show.plm\"]}]";
    assert!(json.contains(told), "{json}");
}

#[test]
fn a_name_moved_by_one_group_and_already_in_a_library_of_another_is_told() {
    let show = "import \"../a/kit.plm\"\nimport \"../b/theme.plm\"\nscene Show {\n  Tile()\n}\n";
    let project = one_ink("ink-in-place", show);
    let map = project.map();
    let asked = "- `INK` is in b/theme.plm already and moves to a/theme.plm (from a/one.plm:3), and examples/show.plm, set aside, reads both: it would get the name twice, and one value would win there. Default: name the one of a/theme.plm `INK_2`, at its `let` and wherever it is read: each scene then draws what it draws today";
    assert!(step(&map).contains(asked), "{map}");
    let json = json_of(&project);
    let told = "\"same_names\":[{\"name\":\"INK\",\"other_name\":\"INK_2\",\"files\":[{\"destination\":\"b/theme.plm\",\"moved_from\":null},{\"destination\":\"a/theme.plm\",\"moved_from\":\"a/one.plm:3\"}],\"scenes\":[\"examples/show.plm\"]}]";
    assert!(json.contains(told), "{json}");
}

#[test]
fn a_name_that_a_scene_set_aside_declares_with_another_value_is_told() {
    let show = "import \"../a/kit.plm\"\nscene Show {\n  let INK = #0000ff\n  Tile()\n}\n";
    let map = one_ink("ink-own", show).map();
    let asked = "- `INK` moves to a/theme.plm (from a/one.plm:3), and examples/show.plm, set aside, declares that name already: it would receive the moved one too, and one value would win there. Default: name the one of a/theme.plm `INK_2`, at its `let` and wherever it is read: each scene then draws what it draws today";
    assert!(step(&map).contains(asked), "{map}");
}

#[test]
fn a_name_that_a_scene_set_aside_declares_with_a_computed_value_is_told() {
    let show = "import \"../a/kit.plm\"\nscene Show {\n  let blue = 255\n  let INK = rgb(0, 0, blue)\n  Tile()\n}\n";
    let map = one_ink("ink-own-computed", show).map();
    assert!(step(&map).contains("examples/show.plm, set aside, declares that name already"), "{map}");
}

#[test]
fn a_name_that_a_scene_set_aside_declares_with_the_same_value_is_not_told() {
    let show = "import \"../a/kit.plm\"\nscene Show {\n  let INK = #123456\n  Tile()\n}\n";
    let project = one_ink("ink-own-same", show);
    let map = project.map();
    assert!(!step(&map).contains("the name twice"), "{map}");
    assert!(!json_of(&project).contains("same_names"), "{map}");
}

#[test]
fn the_second_step_asks_about_a_name_that_the_first_one_did_not_cite() {
    // Nine colours of `a` written more often than the `INK` of `b` leave it out of the first ten.
    let others: String =
        (10..19).map(|one| format!("  box {{ at: 2, 2; size: 4, 4; color: #2222{one} }}\n").repeat(8)).collect();
    let ink = |colour: &str, count: usize| {
        let places = format!("  box {{ at: 2, 2; size: 4, 4; color: {colour} }}\n").repeat(count);
        format!("  let INK = {colour}\n  box {{ at: 2, 2; size: 4, 4; color: INK }}\n{places}")
    };
    let scene =
        |component: &str, body: String| format!("import \"kit.plm\"\nscene App {{\n{body}  {component}()\n}}\n");
    let kit = |library: &str, component: &str, colour: &str| painted(library, component).replace("#123456", colour);
    let (first_kit, second_kit) = (kit("KitA", "Tile", "#123456"), kit("KitB", "Chip", "#654321"));
    let first = scene("Tile", format!("{}{others}", ink("#123456", 8)));
    let second = scene("Chip", ink("#654321", 3));
    let uses = |component: &str| scene(component, String::new());
    let (tile, chip) = (uses("Tile"), uses("Chip"));
    let show = "import \"../a/kit.plm\"\nimport \"../b/kit.plm\"\nscene Show {\n  Tile()\n  Chip()\n}\n";
    let before = [
        ("a/kit.plm", first_kit.as_str()),
        ("a/one.plm", first.as_str()),
        ("a/two.plm", tile.as_str()),
        ("b/kit.plm", second_kit.as_str()),
        ("b/one.plm", second.as_str()),
        ("b/two.plm", chip.as_str()),
        ("examples/show.plm", show),
    ];
    let map = Project::new("cut-before", &before).map();
    assert!(!step(&map).contains("#654321"), "{map}");
    assert!(!step(&map).contains("the name twice"), "{map}");
    // The first instruction is done: `a` has its values in its library.
    let lets: Vec<String> = (10..19).map(|one| format!("  let tint_{one} = #2222{one}\n")).collect();
    let theme = format!("library Theme {{\n  let INK = #123456\n{}}}\n", lets.concat());
    let done_kit = format!("import \"theme.plm\"\n{}", first_kit.replace("#123456", "INK"));
    let done = "import \"theme.plm\"\nimport \"kit.plm\"\nscene App {\n  box { at: 2, 2; size: 4, 4; color: INK }\n  Tile()\n}\n";
    let after = [
        ("a/theme.plm", theme.as_str()),
        ("a/kit.plm", done_kit.as_str()),
        ("a/one.plm", done),
        ("a/two.plm", tile.as_str()),
        ("b/kit.plm", second_kit.as_str()),
        ("b/one.plm", second.as_str()),
        ("b/two.plm", chip.as_str()),
        ("examples/show.plm", show),
    ];
    let map = Project::new("cut-after", &after).map();
    assert!(step(&map).contains("the name twice"), "{map}");
}

/// `a` moves a `let INK` to its library, `b` has one in its library already, and `show` is set aside.
fn one_ink(name: &str, show: &str) -> Project {
    let ink = "  let INK = #123456\n  box { at: 2, 2; size: 4, 4; color: INK }\n  box { at: 2, 2; size: 4, 4; color: #123456 }\n";
    let tile = format!("import \"kit.plm\"\nscene App {{\n{ink}  Tile()\n}}\n");
    let other_tile = "import \"kit.plm\"\nscene App {\n  Tile()\n}\n";
    let kit = painted("KitA", "Tile");
    let theme = "library Theme {\n  let INK = #654321\n}\n";
    let chip = "import \"theme.plm\"\nscene App {\n  box { at: 2, 2; size: 4, 4; color: INK }\n}\n";
    let files = [
        ("a/kit.plm", kit.as_str()),
        ("a/one.plm", tile.as_str()),
        ("a/two.plm", other_tile),
        ("b/theme.plm", theme),
        ("b/one.plm", chip),
        ("b/two.plm", chip),
        ("examples/show.plm", show),
    ];
    Project::new(name, &files)
}

#[test]
fn a_scene_set_aside_that_reaches_two_groups_without_both_files_is_not_asked() {
    let show = "import \"../a/kit.plm\"\nimport \"../b/extra.plm\"\nscene Show {\n  Tile()\n}\n";
    let project = two_inks("two-inks-filter", Some(show));
    let extra = "library Extra {\n  let gap = 4\n}\n";
    fs::write(project.0.join("b/extra.plm"), extra).unwrap();
    for scene in ["b/one.plm", "b/two.plm"] {
        let scene = project.0.join(scene);
        let text = fs::read_to_string(&scene).unwrap();
        fs::write(scene, format!("import \"extra.plm\"\n{text}")).unwrap();
    }
    let map = project.map();
    assert!(!step(&map).contains("the name twice"), "{map}");
}
