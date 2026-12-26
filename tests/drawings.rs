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
    let end = map.find("\nassembled pieces, pages and finishing").unwrap_or_else(|| panic!("{map}"));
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
    let mut size = None;
    let mut cited = 0;
    for line in told(&map).lines().map(str::trim) {
        if let Some(shape) = line.strip_prefix("box ") {
            size = Some(format!("size: {};", shape.split(", corner").next().unwrap()));
        } else if let Some(numbers) = line.strip_prefix("app.plm:") {
            cited += 1;
            let size = size.as_deref().unwrap();
            for number in numbers.split(',') {
                let number: usize = number.parse().unwrap();
                assert!(lines[number - 1].contains(size), "{number} {size}: {map}");
            }
        }
    }
    assert_eq!(cited, 5, "{map}");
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

/// An animation whose follow reads `target` when `there`.
fn follows(name: &str, lets: &str, target: &str) -> String {
    format!(
        "  component {name}(there: bool, mode: choice) {{\n{lets}    prop fade_{name} = 0 ~quick\n    follow fade_{name} = if({target}, 0)\n    on change there while not there {{ fade_{name}: 0 ~0ms }}\n  }}\n"
    )
}

#[test]
fn an_animation_keeps_the_values_of_its_lets() {
    let lets = "  let HEIGHT = 10\n  let WIDTH = 20\n";
    let body = lets.to_owned()
        + &follows("A", "", "there, HEIGHT")
        + &follows("B", "", "there, HEIGHT")
        + &follows("C", "", "there, WIDTH");
    let map = run("motion-lets", &body);
    assert!(!told(&map).contains("animation"), "{map}");
    let body = lets.to_owned()
        + &follows("A", "", "there, HEIGHT")
        + &follows("B", "", "there, 10")
        + &follows("C", "    let own = 10\n", "there, own");
    let map = run("motion-values", &body);
    assert!(told(&map).contains("animation ~quick: 3 places"), "{map}");
}

#[test]
fn an_animation_keeps_the_names_nothing_declares() {
    let body =
        follows("A", "", "mode == low, 1") + &follows("B", "", "mode == low, 1") + &follows("C", "", "mode == high, 1");
    let map = run("motion-choice", &body);
    assert!(!told(&map).contains("animation"), "{map}");
    let body = "  fact open = 0\n  fact shut = 0\n".to_owned()
        + &follows("A", "", "open, 1")
        + &follows("B", "", "shut, 1")
        + &follows("C", "", "there, 1");
    let map = run("motion-state", &body);
    assert!(told(&map).contains("animation ~quick: 3 places"), "{map}");
}

#[test]
fn a_chain_of_local_lets_is_followed_to_a_limited_depth() {
    let chain = |length: usize, choice: &str| {
        (1..length)
            .fold(format!("    let v0 = mode == {choice}\n"), |body, at| format!("{body}    let v{at} = v{}\n", at - 1))
    };
    let three = |length: usize| {
        let target = format!("v{}, 1", length - 1);
        follows("A", &chain(length, "low"), &target)
            + &follows("B", &chain(length, "low"), &target)
            + &follows("C", &chain(length, "high"), &target)
    };
    // Within the limit, what the chain starts from tells the third one apart.
    let map = run("depth-short", &three(3));
    assert!(!told(&map).contains("animation"), "{map}");
    // Beyond it, a name stays written: the three read the same.
    let map = run("depth-long", &three(20));
    assert!(told(&map).contains("animation ~quick: 3 places"), "{map}");
}

#[test]
fn a_text_that_ends_with_a_percent_sign_is_one_word() {
    // 64 words, as many as a `let` keeps: with one more, the three would read the same.
    let value = |choice: &str| format!("    let v = - \"{choice} %\"{}\n", " + 1".repeat(31));
    let three = follows("A", &value("low"), "there, v")
        + &follows("B", &value("low"), "there, v")
        + &follows("C", &value("high"), "there, v");
    let map = run("percent-text", &three);
    assert!(!told(&map).contains("animation"), "{map}");
}

/// `count` progress rings, each a track and a second arc of `second`.
fn rings(from: usize, count: usize, second: &str) -> String {
    let mut found = String::new();
    for at in from..from + count {
        writeln!(found, "  arc {{ at: {at}, 0; radius: 10; width: 2; span: 360deg }}").unwrap();
        writeln!(found, "  arc {{ at: {at}, 0; radius: 10; {second} }}").unwrap();
    }
    found
}

#[test]
fn the_width_and_span_of_an_arc_are_measures() {
    let map = run("arc-same", &rings(0, 3, "width: 2; span: 90deg"));
    assert!(told(&map).contains("arc radius 10, width 2"), "{map}");
    assert!(told(&map).contains("3 places"), "{map}");
    let map = run("arc-width", &(rings(0, 2, "width: 2; span: 90deg") + &rings(2, 1, "width: 4; span: 90deg")));
    assert!(told(&map).contains("nothing drawn or animated"), "{map}");
    let map = run("arc-span", &(rings(0, 2, "width: 2; span: 90deg") + &rings(2, 1, "width: 2; span: 180deg")));
    assert!(told(&map).contains("nothing drawn or animated"), "{map}");
    let body = "  fact p = 0\n".to_owned() + &rings(0, 3, "width: 2; span: p * 360deg");
    let map = run("arc-unfixed", &body);
    assert!(told(&map).contains("nothing drawn or animated"), "{map}");
}

#[test]
fn a_row_or_a_column_with_a_size_and_a_fill_is_a_shape() {
    for kind in ["row", "column"] {
        let layouts = |fill: &str| {
            (0..3).fold(String::new(), |body, at| {
                format!("{body}  {kind} {{ at: {at}, 0; size: 50, 20; corner: 8{fill} }}\n")
            })
        };
        let map = run(&format!("{kind}-filled"), &layouts("; fill: #222222"));
        assert!(told(&map).contains(&format!("{kind} 50, 20, corner 8: 3 places")), "{map}");
        let map = run(&format!("{kind}-bare"), &layouts(""));
        assert!(told(&map).contains("nothing drawn or animated"), "{map}");
    }
}

#[test]
fn a_default_value_in_a_header_hides_no_let() {
    let body =
        "  let CARD_W = 100\n  component Deck(w: number = CARD_W) {\n".to_owned() + &cards(3, "CARD_W, 9") + "  }\n";
    let map = run("default", &body);
    assert!(told(&map).contains("box 100, 9, corner 16: 3 places"), "{map}");
}

#[test]
fn a_drawing_in_several_generic_components_is_copied() {
    let component = |name: &str, count: usize| {
        format!("component {name}() {{\n    size: 10, 10\n{}  }}\n", cards(count, "456, 64"))
    };
    let calls = "  component One() {\n    Card()\n    Tile()\n  }\n  component Two() {\n    Card()\n    Tile()\n  }\n  One()\n  Two()\n";
    let body = format!("  {}  {}{calls}", component("Card", 2), component("Tile", 1));
    let map = run("two-carriers", &body);
    assert!(summary(&map).starts_with("bypassed (1 repeated drawings in 3 places"), "{map}");
    assert!(told(&map).contains("candidate: Card (app.plm:2)"), "{map}");
    assert!(told(&map).contains("candidate: Tile ("), "{map}");

    let body = format!("  {}{}", component("Card", 3), calls.replace("    Tile()\n", ""));
    let map = run("one-carrier", &body);
    assert!(summary(&map).starts_with("present (0 repeated"), "{map}");
}

#[test]
fn places_of_one_line_are_told_as_for_the_values() {
    let one = |at: usize| format!("box {{ at: {at}, 0; size: 8, 8; corner: 1 }}");
    let body = format!("  {}; {}\n  {}\n", one(1), one(2), one(3));
    let map = run("one-line", &body);
    assert!(told(&map).contains("app.plm:2×2,3"), "{map}");
    assert!(summary(&map).starts_with("absent (1 repeated drawings in 3 places"), "{map}");
}

#[test]
fn a_chain_of_lets_deeper_than_the_limit_hides_no_other_name() {
    let chain = (0..12).fold(String::new(), |body, at| format!("{body}  let a{at} = a{}\n", at + 1));
    let body = chain + "  let a12 = 5\n" + &cards(3, "a0, 9") + &cards(3, "a5, 9");
    let map = run("deep", &body);
    assert!(told(&map).contains("box 5, 9, corner 16: 3 places"), "{map}");
}

#[test]
fn a_local_let_is_never_erased_in_an_animation() {
    let own = |value: &str| format!("    let own = {value}\n");
    // Colours, durations and calls are not numbers: what the `let` holds is compared.
    for (same, other) in
        [("#111111", "#222222"), ("200ms", "300ms"), ("50%", "60%"), ("min(1, 2)", "max(1, 2)"), ("low", "high")]
    {
        let body = follows("A", &own(same), "there, own")
            + &follows("B", &own(same), "there, own")
            + &follows("C", &own(other), "there, own");
        let map = run("motion-let-kept", &body);
        assert!(!told(&map).contains("animation"), "{same} {other}: {map}");
        let body = follows("A", &own(same), "there, own")
            + &follows("B", &own(same), "there, own")
            + &follows("C", &own(same), "there, own");
        let map = run("motion-let-same", &body);
        assert!(told(&map).contains("animation ~quick: 3 places"), "{same}: {map}");
    }
}

#[test]
fn a_let_of_the_file_that_reads_a_state_is_not_a_state() {
    let body = "  fact open = 0\n  fact shut = 0\n  let one = min(open, 1)\n  let two = min(shut, 1)\n  let same = min(open, 1)\n".to_owned()
        + &follows("A", "", "there, one")
        + &follows("B", "", "there, same")
        + &follows("C", "", "there, two");
    let map = run("motion-derived", &body);
    assert!(told(&map).contains("animation ~quick: 3 places"), "{map}");
    let body = "  let one = #111111\n  let two = #222222\n".to_owned()
        + &follows("A", "", "there, one")
        + &follows("B", "", "there, one")
        + &follows("C", "", "there, two");
    let map = run("motion-file-colour", &body);
    assert!(!told(&map).contains("animation"), "{map}");
}

#[test]
fn what_a_let_is_worth_does_not_depend_on_what_was_asked_before() {
    let chain =
        (0..13).fold(String::new(), |body, at| format!("{body}  let a{at} = a{}\n", at + 1)) + "  let a13 = 5\n";
    let deep = |first: &str, second: &str| {
        let map = run("order", &(chain.clone() + &cards(3, first) + &cards(3, second)));
        told(&map).contains("box 5, 9")
    };
    assert_eq!(deep("a0, 9", "a7, 8"), deep("a7, 8", "a0, 9"));
    let map = run("order-both", &(chain + &cards(3, "a7, 8") + &cards(3, "a0, 9")));
    assert!(!told(&map).contains("box 5, 9"), "{map}");
}
