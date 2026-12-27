//! `redrawn-shape` and `redrawn-motion`: a shape or an animation written again beside the component
//! that carries it.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rules::{active_rules, check_together};
use pleamar_lint::model::source::Source;
use repository::Project;

const SHAPE: &str = "redrawn-shape";
const MOTION: &str = "redrawn-motion";

/// The findings of the rule `name` on `files`, in order.
fn found(name: &str, files: &[(&str, &str)]) -> Vec<Finding> {
    found_with(name, "", files)
}

/// The findings of the rule `name` with these `options`, in order.
fn found_with(name: &str, options: &str, files: &[(&str, &str)]) -> Vec<Finding> {
    let text = format!("[rules.{name}]\nfiles = [\"**/*.plm\"]\n[rules.{name}.options]\n{options}\n");
    let rules = active_rules(&Configuration::parse(&text).unwrap());
    let rule = rules.first().unwrap();
    let sources: Vec<Source<'_>> = files.iter().map(|&(path, text)| Source { path, text }).collect();
    let mut findings = check_together(rule, &sources, &[rule.name()]);
    findings.sort();
    findings
}

type Lines<'found> = Vec<(&'found str, usize)>;

/// The faults then the doubts, as `(path, line)`.
fn lines(findings: &[Finding]) -> (Lines<'_>, Lines<'_>) {
    let of = |doubt: bool| {
        findings.iter().filter(|one| one.doubt == doubt).map(|one| (one.path.as_str(), one.line)).collect()
    };
    (of(false), of(true))
}

/// `Chip`, called by the scene and by `One`, is `40 × 2 * HALF` and draws a box of that size, corner 4.
const LIBRARY: &str = "library K {
    let HALF = 10
    component Chip() { size: 40, 2 * HALF
        box { from: 0, 0; size: 40, 2 * HALF; corner: 4 }
    }
    component One() { Chip() }
}
";

/// A scene that reaches `Chip` of `LIBRARY`, then writes `body`.
fn scene(body: &str) -> String {
    format!("import \"k.plm\"\nscene S {{\n    Chip()\n    One()\n{body}}}\n")
}

#[test]
fn shape_of_a_component_drawn_again_is_a_fault_that_names_it() {
    let scene = scene("    box { from: 5, 5; size: 40, 2 * HALF; corner: 4; color: #fff }\n");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 5)], vec![]), "{findings:?}");
    assert!(findings[0].message.contains("`Chip`") && findings[0].message.contains("k.plm:3"), "{findings:?}");
}

#[test]
fn shape_with_fill_and_border_at_one_place_is_one_finding() {
    let scene = scene(
        "    box { from: 5, 5; size: 40, 2 * HALF; corner: 4; color: #fff }\n    box { from: 5, 5; size: 40, 2 * HALF; corner: 4; stroke: 1 }\n",
    );
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 5)], vec![]), "{findings:?}");
}

#[test]
fn shape_known_by_a_default_value_is_a_doubt() {
    let library = "library K {
    let WIDE = 40
    component Chip(w: number = WIDE) {
        size: w, 20
        box { from: 0, 0; size: w, 20; corner: 4 }
    }
    component One() { Chip() }
}
";
    let scene = scene("    box { from: 5, 5; size: WIDE, 20; corner: 4 }\n");
    let findings = found(SHAPE, &[("k.plm", library), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 5)]), "{findings:?}");
}

#[test]
fn shape_of_several_components_is_a_doubt_that_names_them() {
    let library = "library K {
    component Chip() { size: 40, 20
        box { from: 0, 0; size: 40, 20; corner: 4 } }
    component Tag() { size: 40, 20
        box { from: 0, 0; size: 40, 20; corner: 4 } }
    component One() {
        Chip()
        Tag()
    }
}
";
    let scene = scene("    Tag()\n    box { from: 5, 5; size: 40, 20; corner: 4 }\n");
    let findings = found(SHAPE, &[("k.plm", library), ("s.plm", &scene)]);
    let doubts = vec![("k.plm", 3), ("k.plm", 5), ("s.plm", 6)];
    assert_eq!(lines(&findings), (vec![], doubts), "{findings:?}");
    assert!(findings[2].message.contains("`Chip`") && findings[2].message.contains("`Tag`"), "{findings:?}");
}

#[test]
fn shape_drawn_by_several_components_of_one_size_asks_for_a_component_of_its_own() {
    let icons = ["Wifi", "Bell", "Sound"]
        .map(|name| format!("component {name}() {{ size: W, 20\n box {{ from: 0, 0; size: W, 20; corner: 4 }} }}\n"));
    let findings = shapes_beside(&icons.concat(), "Wifi()\nBell()\nSound()", "");
    assert_eq!(lines(&findings).1.len(), 3, "{findings:?}");
    let asked = |one: &Finding| one.message.ends_with("should one component draw it for all?");
    assert!(findings.iter().all(asked), "{findings:?}");
}

#[test]
fn shape_of_the_original_and_of_an_unrelated_scene_is_silent() {
    let other = "scene T {\n    box { from: 0, 0; size: 40, 20; corner: 4 }\n}\n";
    let scene = scene("");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene), ("t.plm", other)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn shape_measures_are_compared_by_value() {
    let scene = scene("    box { from: 5, 5; size: 40, 3 * HALF; corner: 4 }\n");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn shape_without_corner_nor_named_measure_or_not_computable_is_silent() {
    let library = "library K {
    component Chip() { size: 10, 10
        box { from: 0, 0; size: 10, 10; color: #fff } box { from: 0, 0; size: 10, 10; stroke: 1 } }
    component One() { Chip() }
}
";
    let scene = scene(
        "    box { from: 5, 5; size: 10, 10 }\n    box { from: 5, 5; size: 10, 10; stroke: 1 }\n    box { from: 9, 9; size: unknown, 10; corner: 4 }\n",
    );
    let findings = found(SHAPE, &[("k.plm", library), ("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn shape_in_a_generated_file_is_silent() {
    let generated = "// generated: do not edit\nbox { from: 5, 5; size: 40, 2 * HALF; corner: 4 }\n";
    let scene = scene("    include \"g.plm\"\n");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("g.plm", generated), ("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn shape_allowed_with_a_reason_is_silent() {
    let scene = scene(
        "    // pleamar-lint: allow redrawn-shape -- a shadow of the chip\n    box { from: 5, 5; size: 40, 2 * HALF; corner: 4 }\n",
    );
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

/// The findings of `redrawn-shape` for a scene that draws `shapes` and calls `calls`, the
/// components `library` being declared in the scene file.
fn shapes_beside(library: &str, calls: &str, shapes: &str) -> Vec<Finding> {
    let scene = format!("scene S {{ let W = 40\n{calls}\n{shapes}\n}}\n{library}");
    found(SHAPE, &[("s.plm", &scene)])
}

const BOX: &str = "box { from: 5, 5; size: W, 20; corner: 4 }";

#[test]
fn several_originals_with_an_unknown_corner_are_not_called_the_same_shape() {
    let library = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }
component B() { size: W, 20\n children }";
    let findings = shapes_beside(library, "A()\nB()", BOX);
    let message = &findings.iter().find(|one| one.path == "s.plm").unwrap().message;
    assert!(message.starts_with("same size as ") && message.contains("corner is unknown"), "{findings:?}");
    assert!(message.contains("`A`") && message.contains("`B`"), "{findings:?}");
}

#[test]
fn face_takes_the_corner_of_a_shape_of_its_own_size_and_computes_the_measures() {
    let library = "component A() { let D = W
    size: D, 20
    box { from: 0, 0; size: 8, 8; corner: 2 }
    box { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(library, "A()", BOX);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    let inner = shapes_beside(library, "A()", "box { from: 5, 5; size: 8, 8; corner: 2 }");
    assert!(inner.is_empty(), "{inner:?}");
}

#[test]
fn face_takes_the_corner_of_a_zone_of_its_size() {
    let library = "component A() { size: W, 20
    zone box hit { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(library, "A()", BOX);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    let square = shapes_beside(library, "A()", "box { from: 5, 5; size: W, 20; corner: 9 }");
    assert!(square.is_empty(), "{square:?}");
}

#[test]
fn face_takes_the_corner_of_a_component_called_with_its_measures() {
    let library = "component A() { size: W, 20
    B(40, 20) }
component B(w: number, h: number) { C(w: w, h: h) }
component C(w: number, h: number, r: number = 4) { box { from: 0, 0; size: w, h; corner: r } }";
    let findings = shapes_beside(library, "A()", BOX);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    let other = shapes_beside(library, "A()", "box { from: 5, 5; size: W, 20; corner: 9 }");
    assert!(other.is_empty(), "{other:?}");
}

#[test]
fn face_with_an_unknown_corner_is_a_doubt() {
    let findings = shapes_beside("component A() { size: W, 20\n children }", "A()", BOX);
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 3)]), "{findings:?}");
    let endless = "component A() { size: W, 20\n B(40, 20) }\ncomponent B(w: number, h: number) { B(w, h) }";
    let findings = shapes_beside(endless, "A()", BOX);
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 3)]), "{findings:?}");
}

#[test]
fn a_component_called_once_is_an_original_and_one_the_scene_does_not_reach_is_not() {
    let library = "component A() { size: W, 20
    box { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(library, "A()", BOX);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    let other = format!("scene T {{ let W = 40\n    A()\n}}\n{library}");
    let unrelated = found(SHAPE, &[("s.plm", &format!("scene S {{ let W = 40\n{BOX}\n}}\n")), ("t.plm", &other)]);
    assert!(unrelated.is_empty(), "{unrelated:?}");
}

#[test]
fn shape_in_the_component_that_declares_the_size_is_silent_unless_two_declare_it() {
    let one = "component A() { size: W, 20
    box { from: 0, 0; size: W, 20; corner: 4 }
    box { from: 1, 1; size: W, 20; corner: 9 } }";
    let findings = shapes_beside(one, "A()", "");
    assert!(findings.is_empty(), "{findings:?}");
    let two = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }
component B() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(two, "A()\nB()", "");
    assert_eq!(lines(&findings).0, vec![], "{findings:?}");
    assert_eq!(lines(&findings).1.len(), 2, "{findings:?}");
}

#[test]
fn component_with_a_measure_that_cannot_be_worked_out_is_silent() {
    let library = "component A(w: number) { size: w, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(library, "A(40)", BOX);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn a_ring_is_not_a_full_shape() {
    let full = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let ring = "box { from: 5, 5; size: W, 20; corner: 4; stroke: 1 }";
    let findings = shapes_beside(full, "A()", ring);
    assert!(findings.is_empty(), "{findings:?}");
    let ringed = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4; stroke: 1 } }";
    let findings = shapes_beside(ringed, "A()", BOX);
    assert!(findings.is_empty(), "{findings:?}");
    let findings = shapes_beside(ringed, "A()", ring);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
}

#[test]
fn two_shapes_of_one_line_are_judged_apart() {
    let library = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }
component B() { size: W - 10, 20\n box { from: 0, 0; size: W - 10, 20; corner: 4 } }";
    let shapes = "box { from: 5, 5; size: W, 20; corner: 4 } box { from: 50, 5; size: W - 10, 20; corner: 4 }";
    let findings = shapes_beside(library, "A()\nB()", shapes);
    assert_eq!(lines(&findings).0, vec![("s.plm", 4), ("s.plm", 4)], "{findings:?}");
}

#[test]
fn a_let_of_a_component_is_a_named_measure() {
    let library = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20 } }
component B() { let W = 40\n box { from: 0, 0; size: W, 20 } }";
    let findings = shapes_beside(library, "A()\nB()", "");
    assert_eq!((lines(&findings).0.len(), lines(&findings).1.len()), (0, 1), "{findings:?}");
}

#[test]
fn an_image_is_never_compared_and_gives_no_face() {
    let library = "component A() { size: W, 20\n image { from: 0, 0; size: W, 20; corner: 9 } }";
    let findings = shapes_beside(library, "A()", BOX);
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 3)]), "{findings:?}");
    assert!(findings[0].message.contains("corner is unknown"), "{findings:?}");
    let full = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(full, "A()", "image { from: 5, 5; size: W, 20; corner: 4 }");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn an_ellipse_covers_twice_its_radius_with_a_corner_of_it() {
    let zone = "component A() { size: W - 6, W - 6\n zone ellipse hit { from: 0, 0; radius: W - 23 } }";
    let round = "box { from: 5, 5; size: W - 6, W - 6; corner: W - 23 }";
    let findings = shapes_beside(zone, "A()", round);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    let findings = shapes_beside(zone, "A()", "box { from: 5, 5; size: W - 6, W - 6; corner: 9 }");
    assert!(findings.is_empty(), "{findings:?}");
    let boxed = "component A() { size: W - 6, W - 6\n box { from: 0, 0; size: W - 6, W - 6; corner: W - 23 } }";
    let findings = shapes_beside(boxed, "A()", "ellipse { at: 5, 5; radius: (W - 6) / 2 }");
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
}

#[test]
fn equal_numbers_without_a_common_let_are_a_doubt() {
    let library = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let findings = shapes_beside(library, "A()", "box { from: 5, 5; size: 40, 20; corner: 4 }");
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 3)]), "{findings:?}");
    assert!(findings[0].message.starts_with("same numbers as `A`"), "{findings:?}");
    // The same word, but another declaration.
    let other = "library K {\n    let HALF = 20\n    component Tag() { size: 2 * HALF, 20\n        box { from: 0, 0; size: 40, 20; corner: 4 } }\n    component Two() { Tag() }\n}\n";
    let scene = "import \"k.plm\"\nscene S { let HALF = 20\n    Tag()\n    Two()\n    box { from: 5, 5; size: 2 * HALF, 20; corner: 4 }\n}\n";
    let findings = found(SHAPE, &[("k.plm", other), ("s.plm", scene)]);
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 5)]), "{findings:?}");
}

/// The findings of `redrawn-shape` as by default, then without the questions that rest on numbers alone.
fn asked_and_not(library: &str, calls: &str, shapes: &str) -> [Vec<Finding>; 2] {
    let scene = format!("scene S {{ let W = 40\n{calls}\n{shapes}\n}}\n{library}");
    ["", "ask_unsure = false"].map(|options| found_with(SHAPE, options, &[("s.plm", &scene)]))
}

#[test]
fn ask_unsure_false_leaves_out_an_unknown_corner_and_equal_numbers() {
    let unknown = "component A() { size: W, 20\n children }";
    let known = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let bare = "box { from: 5, 5; size: 40, 20; corner: 4 }";
    for (library, shape) in [(unknown, BOX), (known, bare)] {
        let [asked, not_asked] = asked_and_not(library, "A()", shape);
        assert_eq!(lines(&asked), (vec![], vec![("s.plm", 3)]), "{asked:?}");
        assert!(not_asked.is_empty(), "{not_asked:?}");
    }
}

#[test]
fn ask_unsure_false_keeps_an_unknown_corner_when_the_component_writes_the_shape() {
    // The face of `A` is unknown by its second shape, but its first one is the shape of the scene.
    let library = "component A(r: number) { size: W, 20
    box { from: 0, 0; size: W, 20; corner: 0 }
    box { from: 0, 30; size: W, 20; corner: r } }";
    let [asked, not_asked] = asked_and_not(library, "A(4)", "box { from: 5, 5; size: W, 20 }");
    assert_eq!(lines(&asked), (vec![], vec![("s.plm", 3)]), "{asked:?}");
    assert_eq!(asked, not_asked);
}

#[test]
fn ask_unsure_false_keeps_the_faults_and_the_other_doubts() {
    let known = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }";
    let [asked, not_asked] = asked_and_not(known, "A()", BOX);
    assert_eq!(lines(&asked), (vec![("s.plm", 3)], vec![]), "{asked:?}");
    assert_eq!(asked, not_asked);
    let two = format!("{known}\n{}", known.replace("component A", "component B"));
    let [asked, not_asked] = asked_and_not(&two, "A()\nB()", BOX);
    assert_eq!(lines(&asked).1.len(), 3, "{asked:?}");
    assert_eq!(asked, not_asked);
}

#[test]
fn ask_unsure_false_never_turns_a_question_into_a_fault() {
    let library = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20; corner: 4 } }
component B() { size: W, 20\n children }";
    let [asked, not_asked] = asked_and_not(library, "A()\nB()", BOX);
    let at_scene = |findings: &[Finding]| findings.iter().find(|one| one.line == 4).cloned();
    let question = at_scene(&asked).unwrap();
    assert!(question.doubt && question.message.contains("`A`") && question.message.contains("`B`"), "{asked:?}");
    assert_eq!(at_scene(&not_asked), Some(question));
    // Beside two originals that are sure, the unknown one says nothing more: it is left out of the question.
    let more = format!("{library}\ncomponent C() {{ size: W, 20\n box {{ from: 0, 0; size: W, 20; corner: 4 }} }}");
    let [_, not_asked] = asked_and_not(&more, "A()\nB()\nC()", BOX);
    let question = not_asked.iter().find(|one| one.line == 5).unwrap();
    assert!(question.doubt && question.message.contains("`C`") && !question.message.contains("`B`"), "{not_asked:?}");
}

#[test]
fn a_zone_does_not_name_the_measures_of_a_bare_shape() {
    let library = "component A() { size: W, 20\n box { from: 0, 0; size: W, 20 } }";
    let shapes = "box { at: 5, 5; size: 40, 20 }\nzone box hit { at: 5, 5; size: W, 20 }";
    let findings = shapes_beside(library, "A()", shapes);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn shape_is_judged_scene_by_scene() {
    let measures = "library M {\n    let W = 40\n}\n";
    let library = |name: &str, user: &str| {
        format!(
            "import \"m.plm\"\nlibrary K {{\n    component {name}() {{ size: W, 20\n        box {{ from: 0, 0; size: W, 20; corner: 4 }} }}\n    component {user}() {{ {name}() }}\n}}\n"
        )
    };
    let (one, two) = (library("Chip", "One"), library("Tag", "Two"));
    let part = "part C {\n    box { from: 5, 5; size: W, 20; corner: 4 }\n}\n";
    let scene = |library: &str, name: &str, user: &str| {
        format!(
            "import \"m.plm\"\nimport \"{library}\"\nscene S {{\n    include \"c.plm\"\n    {name}()\n    {user}()\n}}\n"
        )
    };
    let (first, second) = (scene("k.plm", "Chip", "One"), scene("l.plm", "Tag", "Two"));
    let files =
        [("c.plm", part), ("k.plm", &one), ("l.plm", &two), ("m.plm", measures), ("s.plm", &first), ("t.plm", &second)];
    let findings = found(SHAPE, &files);
    assert_eq!(lines(&findings), (vec![("c.plm", 2)], vec![]), "{findings:?}");
}

#[test]
fn two_animations_of_one_line_are_judged_apart() {
    let both = |name: &str| {
        format!(
            "component {name}(isOn: bool) {{\n    prop a = 0 ~quick; prop b = 0 ~400ms\n    follow a = if(isOn, 1, 0); follow b = if(isOn, 1, 0)\n    on change isOn while not isOn {{ a: 0 ~0ms; b: 0 ~0ms }}\n}}\n"
        )
    };
    let scene = format!("scene S {{\n    A(true)\n    B(true)\n}}\n{}{}", both("A"), both("B"));
    let findings = found(MOTION, &[("s.plm", &scene)]);
    let faults = vec![("s.plm", 6), ("s.plm", 6), ("s.plm", 11), ("s.plm", 11)];
    assert_eq!(lines(&findings), (faults, vec![]), "{findings:?}");
}

#[test]
fn members_of_a_group_are_compared_in_any_order() {
    let member = |axis: &str, to: u8| {
        format!(
            "    prop lag.{axis} = 0 ~quick\n    follow lag.{axis} = if(isOn, {to}, 0)\n    on change isOn while not isOn {{ lag.{axis}: 0 ~0ms }}\n"
        )
    };
    let component =
        |name: &str, first: String, second: String| format!("component {name}(isOn: bool) {{\n{first}{second}}}\n");
    let one = component("A", member("x", 1), member("y", 2));
    let two = component("B", member("y", 2), member("x", 1));
    let scene = format!("scene S {{\n    A(true)\n    B(true)\n}}\n{one}{two}");
    let findings = found(MOTION, &[("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 6), ("s.plm", 14)], vec![]), "{findings:?}");
}

/// A component that fades two members of one group.
fn lagging(name: &str) -> String {
    let member = |axis: &str| {
        format!(
            "    prop lag.{axis} = 0 ~quick\n    follow lag.{axis} = if(isOn, 1, 0)\n    on change isOn while not isOn {{ lag.{axis}: 0 ~0ms }}\n"
        )
    };
    format!("component {name}(isOn: bool) {{\n{}{}}}\n", member("x"), member("y"))
}

#[test]
fn members_of_one_group_are_one_animation() {
    let scene = format!("scene S {{\n    A(true)\n}}\n{}", lagging("A"));
    let findings = found(MOTION, &[("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
    let scene = format!("scene S {{\n    A(true)\n    B(true)\n}}\n{}{}", lagging("A"), lagging("B"));
    let findings = found(MOTION, &[("s.plm", &scene)]);
    assert_eq!(lines(&findings).0, vec![("s.plm", 6), ("s.plm", 14)], "{findings:?}");
}

#[test]
fn motion_written_twice_in_the_only_component_that_carries_it_faults_the_second() {
    let library = "library K {
component Fade(isOn: bool) {
    prop a = 0 ~quick
    follow a = if(isOn, 1, 0)
    on change isOn while not isOn { a: 0 ~0ms }
    prop b = 0 ~quick
    follow b = if(isOn, 1, 0)
    on change isOn while not isOn { b: 0 ~0ms }
}
component One() { Fade(true) }
}
";
    let scene = "import \"k.plm\"\nscene S {\n    Fade(true)\n    One()\n}\n";
    let findings = found(MOTION, &[("k.plm", library), ("s.plm", scene)]);
    assert_eq!(lines(&findings), (vec![("k.plm", 6)], vec![]), "{findings:?}");
}

#[test]
fn motion_is_judged_scene_by_scene() {
    let library = |name: &str, user: &str| {
        format!("library K {{\n{}component {user}() {{ {name}(true) }}\n}}\n", fading(name, "quick", "isOn"))
    };
    let (one, two) = (library("Fade", "FadeTwo"), library("Show", "ShowTwo"));
    let part = "part C {\nrepeat isShown in 0..1 {\nprop a = 0 ~quick\nfollow a = if(isShown, 1, 0)\non change isShown while not isShown { a: 0 ~0ms }\n}\n}\n";
    let scene = |library: &str, name: &str| {
        format!("import \"{library}\"\nscene {name} {{\n    include \"c.plm\"\n    {name}(true)\n    {name}Two()\n}}\n")
    };
    let (first, second) = (scene("k.plm", "Fade"), scene("l.plm", "Show"));
    let files = [("c.plm", part), ("k.plm", &one), ("l.plm", &two), ("s.plm", &first), ("t.plm", &second)];
    let findings = found(MOTION, &files);
    assert_eq!(lines(&findings), (vec![("c.plm", 3)], vec![]), "{findings:?}");
}

/// A component that fades in, `spring` being that of its property.
fn fading(name: &str, spring: &str, flag: &str) -> String {
    format!(
        "component {name}({flag}: bool) {{
    prop fade = 0 ~{spring}
    follow fade = if({flag}, 1, 0)
    on change {flag} while not {flag} {{ fade: 0 ~0ms }}
    box {{ from: 0, 0; size: 4, 4; opacity: fade }}
}}
"
    )
}

#[test]
fn motion_written_twice_without_an_original_is_a_fault_at_each_place() {
    let scene = format!(
        "scene S {{\n    A(true)\n    B(true)\n}}\n{}{}",
        fading("A", "quick", "isOn"),
        fading("B", "quick", "isThere")
    );
    let findings = found(MOTION, &[("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 6), ("s.plm", 12)], vec![]), "{findings:?}");
    assert!(findings[0].message.contains("s.plm:12") && findings[0].message.contains("shared"), "{findings:?}");
}

#[test]
fn motion_of_a_component_written_again_names_it() {
    let library = format!("library K {{\n{}component One() {{ Fade(true) }}\n}}\n", fading("Fade", "quick", "isOn"));
    let scene = format!(
        "import \"k.plm\"\nscene S {{\n    Fade(true)\n    One()\n    A(true)\n}}\n{}",
        fading("A", "quick", "isOn")
    );
    let findings = found(MOTION, &[("k.plm", &library), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 8)], vec![]), "{findings:?}");
    assert!(findings[0].message.contains("`Fade`") && findings[0].message.contains("k.plm:2"), "{findings:?}");
}

#[test]
fn motion_of_several_components_is_a_doubt() {
    let library = format!(
        "library K {{\n{}{}component One() {{\nFade(true)\nShow(true)\n}}\n}}\n",
        fading("Fade", "quick", "isOn"),
        fading("Show", "quick", "isOn")
    );
    let scene = "import \"k.plm\"\nscene S {\n    Fade(true)\n    Show(true)\n    One()\n}\n";
    let findings = found(MOTION, &[("k.plm", &library), ("s.plm", scene)]);
    assert_eq!(lines(&findings), (vec![], vec![("k.plm", 3), ("k.plm", 9)]), "{findings:?}");
}

#[test]
fn motion_springs_are_distinguished() {
    let scene = format!(
        "scene S {{\n    A(true)\n    B(true)\n}}\n{}{}",
        fading("A", "0ms", "isOn"),
        fading("B", "400ms", "isOn")
    );
    let findings = found(MOTION, &[("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn motion_of_unrelated_scenes_is_silent_and_an_exception_is_accepted() {
    let one = format!("scene S {{\n    A(true)\n}}\n{}", fading("A", "quick", "isOn"));
    let two = format!("scene T {{\n    B(true)\n}}\n{}", fading("B", "quick", "isOn"));
    let findings = found(MOTION, &[("s.plm", &one), ("t.plm", &two)]);
    assert!(findings.is_empty(), "{findings:?}");
    let allowed = "    // pleamar-lint: allow redrawn-motion -- two on purpose\n    prop";
    let scene = format!(
        "scene S {{\n    A(true)\n    B(true)\n}}\n{}{}",
        fading("A", "quick", "isOn").replacen("    prop", allowed, 1),
        fading("B", "quick", "isOn").replacen("    prop", allowed, 1)
    );
    let findings = found(MOTION, &[("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn redrawn_rules_in_report_mode_are_listed_by_the_plan_only() {
    let config = format!("[rules.{SHAPE}]\nfiles = [\"**/*.plm\"]\nreport = true\n");
    let scene = scene("    box { from: 5, 5; size: 40, 2 * HALF; corner: 4 }\n");
    let files = [(".pleamar-lint/config.toml", config.as_str()), ("k.plm", LIBRARY), ("s.plm", scene.as_str())];
    let project = Project::new("redrawn-report", &files);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("1 in report (redrawn-shape 1)"), "{shown}");
    let (code, plan) = project.run(&["--plan"]);
    assert_eq!(code, 0, "{plan}");
    assert!(plan.contains("redrawn-shape"), "{plan}");
}

#[test]
fn a_scaled_ellipse_is_never_taken_for_a_round_one() {
    let boxed = "component A() { size: W - 6, W - 6\n box { from: 0, 0; size: W - 6, W - 6; corner: W - 23 } }";
    let findings = shapes_beside(boxed, "A()", "ellipse { at: 5, 5; radius: (W - 6) / 2; scale: 2, 1 }");
    assert!(findings.is_empty(), "{findings:?}");
    let findings = shapes_beside(boxed, "A()", "ellipse { at: 5, 5; radius: (W - 6) / 2; scale: 1, 1 }");
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    let findings = shapes_beside(boxed, "A()", "ellipse { at: 5, 5; radius: (W - 6) / 2; scale: 1.0 }");
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
}

#[test]
fn two_same_animations_of_one_line_have_a_full_message() {
    let scene = "scene S {\n    fact on = false\n    prop a = 0 ~quick; prop b = 0 ~quick\n    follow a = if(on, 1, 0); follow b = if(on, 1, 0)\n    on change on while not on { a: 0 ~0ms; b: 0 ~0ms }\n}\n";
    let findings = found(MOTION, &[("s.plm", scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 3)], vec![]), "{findings:?}");
    assert!(findings[0].message.contains("twice on this line"), "{findings:?}");
}

#[test]
fn a_component_above_is_told_to_move_down_before_it_is_called() {
    let row = "import \"../high/k.plm\"\nlibrary R {\n    component Row() {\n        box { from: 5, 5; size: 40, \
               2 * HALF; corner: 4; color: #fff }\n    }\n}\n";
    let page = "import \"v/high/k.plm\"\nimport \"v/high/top.plm\"\nimport \"v/low/r.plm\"\nimport \"v/low/base.plm\"\nscene S {\n    Chip()\n    \
                One()\n    Row()\n    Top()\n}\n";
    let top = "import \"../low/base.plm\"\nlibrary T {\n    component Top() { Base() }\n}\n";
    let base = "library B {\n    component Base() { }\n}\n";
    let files = |home: &'static str| {
        [
            ("s.plm", page.to_owned()),
            (home, LIBRARY.to_owned()),
            ("v/low/r.plm", row.to_owned()),
            ("v/high/top.plm", top.to_owned()),
            ("v/low/base.plm", base.to_owned()),
        ]
    };
    let above = files("v/high/k.plm");
    let above: Vec<(&str, &str)> = above.iter().map(|(path, text)| (*path, text.as_str())).collect();
    let findings = found(SHAPE, &above);
    assert_eq!(findings.len(), 1, "{findings:?}");
    let options = &findings[0].options;
    assert_eq!(options.len(), 2, "{findings:?}");
    assert_eq!(options[0], "before calling `Chip`, move it down: `v/high` is above `v/low`");
    assert!(options[1].starts_with("keep it, with this comment above it"), "{findings:?}");
}

#[test]
fn a_component_that_is_not_above_is_only_called_or_the_shape_kept() {
    let scene = scene("    box { from: 5, 5; size: 40, 2 * HALF; corner: 4; color: #fff }\n");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert_eq!(findings[0].options.len(), 1, "{findings:?}");
    let kept = "`// pleamar-lint: allow redrawn-shape -- `";
    assert!(findings[0].options[0].ends_with(kept), "{findings:?}");
}
