//! `--structure`: the drawings and animations written several times, and the answer about the
//! generic components.

mod common;

use common::text;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-drawings-{name}-{}", std::process::id()));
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
    let mut found = String::new();
    for number in 0..count {
        writeln!(found, "  box {{ at: {number}, {}; size: {size}; corner: 16 }}", number * 90).unwrap();
    }
    found
}

fn run(name: &str, body: &str) -> String {
    Project::new(name, &[("app.plm", &scene(body))]).map()
}

/// The line of the summary about the generic components, without its start.
fn summary(map: &str) -> &str {
    let start = "summary: generic components: ";
    map.lines().find_map(|line| line.strip_prefix(start)).unwrap_or_else(|| panic!("{map}"))
}

/// What the output says of the drawings and animations.
fn told(map: &str) -> &str {
    let start = map.find("\ngeneric components of the project").unwrap_or_else(|| panic!("{map}"));
    let end = map.find("\nassembled pieces and pages").unwrap_or_else(|| panic!("{map}"));
    map.get(start..end).unwrap()
}

#[test]
fn two_heights_are_two_drawings() {
    let body = cards(2, "456, 64") + &cards(2, "456, 36");
    let map = run("heights", &body);
    assert_eq!(summary(&map), "not needed (0 repeated drawings in 0 places, 0 generic components)");

    let map = run("height", &(cards(3, "456, 64") + &cards(2, "456, 36")));
    assert_eq!(summary(&map), "absent (1 repeated drawings in 3 places, 0 generic components)");
    assert!(told(&map).contains("box 456, 64, corner 16: 3 places"), "{map}");
    assert!(!told(&map).contains("456, 36"), "{map}");
}

#[test]
fn a_let_of_a_number_is_that_number() {
    let body = "  let BUTTON_WIDTH = 88\n  let HALF = BUTTON_WIDTH / 2\n".to_owned()
        + "  box { at: 0, 0; size: BUTTON_WIDTH, 30; corner: 16 }\n  box { at: 0, 40; size: 88, 30; corner: 16 }\n  box { at: 0, 80; size: 2 * HALF, 30; corner: 16 }\n";
    let map = run("lets", &body);
    assert!(told(&map).contains("box 88, 30, corner 16: 3 places"), "{map}");
}

#[test]
fn fill_border_and_zone_are_one_place() {
    let stack = |at: usize| {
        format!(
            "  box {{ at: {at}, 0; size: 40, 40 }}\n  box {{ at: {at}, 0; size: 40, 40; stroke: 1 }}\n  zone box hit{at} {{ at: {at}, 0; size: 40, 40 }}\n"
        )
    };
    let map = run("stack-two", &(stack(1) + &stack(2)));
    assert!(told(&map).contains("nothing drawn or animated three times or more"), "{map}");
    let map = run("stack-three", &(stack(1) + &stack(2) + &stack(3)));
    assert!(told(&map).contains("box 40, 40: 3 places"), "{map}");
}

#[test]
fn what_depends_on_a_parameter_a_state_or_a_turn_is_not_compared() {
    let body = "  fact wide = 1\n  component Tile(w: number) {\n    box { at: 0, 0; size: w, 9; corner: 2 }\n    box { at: 0, 1; size: w, 9; corner: 2 }\n    box { at: 0, 2; size: w, 9; corner: 2 }\n  }\n".to_owned()
        + &cards(3, "wide, 9")
        + "  repeat i in 0..3 {\n    box { at: 0, 0; size: i, 9; corner: 2 }\n    box { at: 0, 1; size: i, 9; corner: 2 }\n    box { at: 0, 2; size: i, 9; corner: 2 }\n  }\n";
    let map = run("unfixed", &body);
    assert!(told(&map).contains("nothing drawn or animated"), "{map}");
}

#[test]
fn a_plain_rectangle_is_not_a_drawing() {
    let body: String = (0..4).fold(String::new(), |body, at| format!("{body}  box {{ at: {at}, 0; size: 4, 4 }}\n"));
    let map = run("plain", &body);
    assert!(told(&map).contains("nothing drawn or animated"), "{map}");
}

#[test]
fn a_repeat_is_one_place_and_what_varies_is_told() {
    let body = "  fact on = 0\n  repeat i in 0..9 {\n    box { at: 0, i; size: 5, 5; corner: 1 }\n  }\n  box { at: 1, 0; size: 5, 5; corner: 1; color: #111; show: on }\n  box { at: 2, 0; size: 5, 5; corner: 1; color: #222; opacity: 0.5 }\n";
    let map = run("varies", body);
    let found = told(&map);
    assert!(found.contains("box 5, 5, corner 1: 3 places"), "{map}");
    assert!(found.contains("varies: position, colour, opacity, show"), "{map}");
    assert!(found.contains("state read: on"), "{map}");
}

#[test]
fn a_generic_component_that_draws_it_is_the_candidate_and_does_not_count() {
    let card = "component Card() {\n    size: 10, 10\n    box { at: 0, 0; size: 456, 64; corner: 16 }\n  }\n";
    let calls = "  component One() { Card() }\n  component Two() { Card() }\n  One()\n  Two()\n";
    let body = format!("  {card}{calls}{}", cards(2, "456, 64"));
    let map = run("inside", &body);
    assert!(summary(&map).starts_with("present (0 repeated"), "{map}");

    let body = format!("  {card}{calls}{}", cards(3, "456, 64"));
    let map = run("candidate", &body);
    assert!(summary(&map).starts_with("bypassed (1 repeated drawings in 3 places"), "{map}");
    assert!(told(&map).contains("candidate: Card (app.plm:2)"), "{map}");
}

#[test]
fn a_missing_import_or_a_generated_file_is_to_check() {
    let app = format!("import \"gone.plm\"\n{}", scene(&cards(2, "8, 8")));
    let map = Project::new("missing", &[("app.plm", &app)]).map();
    assert!(summary(&map).starts_with("to check"), "{map}");

    let part = format!("// generated\n{}", cards(2, "8, 8"));
    let app = scene(&format!("  include \"made.plm\"\n{}", cards(1, "8, 8")));
    let map = Project::new("generated", &[("app.plm", &app), ("made.plm", &format!("part Made {{\n{part}}}\n"))]).map();
    assert!(summary(&map).starts_with("to check"), "{map}");
    assert!(!told(&map).contains("made.plm"), "{map}");
}

#[test]
fn scenes_that_share_no_file_are_never_added_up() {
    let two = scene(&cards(2, "8, 8"));
    let map = Project::new("apart", &[("a.plm", &two), ("b.plm", &two)]).map();
    assert!(summary(&map).starts_with("not needed"), "{map}");
    let three = scene(&cards(3, "8, 8"));
    let map = Project::new("apart-three", &[("a.plm", &three), ("b.plm", &three)]).map();
    assert!(summary(&map).starts_with("absent (2 repeated drawings in 6 places"), "{map}");
    assert!(told(&map).contains("share no file"), "{map}");
}

#[test]
fn five_drawings_then_the_others_are_counted_and_each_line_holds_the_shape() {
    let body: String = (1..8).map(|width| cards(3, &format!("{width}, 5"))).collect();
    let source = scene(&body);
    let project = Project::new("many", &[("app.plm", &source)]);
    let map = project.map();
    assert!(told(&map).contains("and 2 more"), "{map}");
    let lines: Vec<&str> = source.lines().collect();
    let cited: Vec<&str> = told(&map).lines().filter_map(|line| line.trim().strip_prefix("app.plm:")).collect();
    assert_eq!(cited.len(), 5, "{map}");
    for number in cited.iter().flat_map(|line| line.split(',')) {
        let number: usize = number.parse().unwrap();
        assert!(lines[number - 1].contains("box"), "{number}: {map}");
    }
    assert_eq!(map, project.map());
    let json = project.told(&["--structure", "--format", "json"]);
    assert!(json.contains("\"components\":{\"answer\":\"absent\""), "{json}");
    assert_eq!(fs::read_dir(&project.0).unwrap().count(), 1);
}

#[test]
fn an_animation_written_three_times_is_listed_and_a_spring_apart_is_not() {
    let animation = |name: &str, spring: &str| {
        format!(
            "  component {name}(there: bool) {{\n    prop fade_{name} = 0 ~{spring}\n    follow fade_{name} = if(there, 1, 0)\n    on change there while not there {{ fade_{name}: 0 ~0ms }}\n  }}\n"
        )
    };
    let body = animation("A", "quick") + &animation("B", "quick") + &animation("C", "slow");
    let map = run("motion-two", &body);
    assert!(told(&map).contains("nothing drawn or animated"), "{map}");
    let body = animation("A", "quick") + &animation("B", "quick") + &animation("C", "quick");
    let map = run("motion-three", &body);
    assert!(told(&map).contains("animation ~quick: 3 places"), "{map}");
    assert!(summary(&map).starts_with("not needed"), "{map}");
}

#[test]
fn a_long_chain_of_local_lets_is_read_at_once() {
    let chain = (1..60).fold("  let v0 = 1\n".to_owned(), |body, at| {
        let before = at - 1;
        format!("{body}  let v{at} = v{before} + v{before}\n")
    });
    let text = format!("scene App {{\n}}\ncomponent Chain() {{\n{chain}}}\n");
    let project = Project::new("chain", &[("app.plm", &text)]);
    assert!(project.map().contains("generic components of the project"));
}
