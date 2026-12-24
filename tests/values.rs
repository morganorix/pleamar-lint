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
    let end = map.find("\ncomponents, assembled pieces and pages").unwrap_or_else(|| panic!("{map}"));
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
    for place in ["app.plm:3", "app.plm:4", "app.plm:5"] {
        assert!(step.contains(place), "{place}: {map}");
    }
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
    let scene = |name: &str| boxes(3, "#445566").replace("App", name);
    let project = Project::new(
        "shared",
        &[("one.plm", &scene("One")), ("two.plm", &scene("Two")), ("examples/three.plm", &boxes(3, "#778899"))],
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
    for line in step(&map).lines() {
        // `- #101010 ... written #101010: app.plm:6, kit/a.plm:3`
        let Some((value, places)) = line.strip_prefix("- ").and_then(|line| line.split_once(" at ")) else { continue };
        let value = value.split_whitespace().next().unwrap();
        for place in places.split(", ") {
            let place = place.split_whitespace().next().unwrap();
            let (path, number) = place.rsplit_once(':').unwrap();
            let content = files.iter().find(|(name, _)| *name == path).unwrap().1;
            let written = content.lines().nth(number.parse::<usize>().unwrap() - 1).unwrap();
            assert!(written.contains(value), "{value} {place}: {written}");
            cited += 1;
        }
    }
    assert!(cited >= 9, "{map}");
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
