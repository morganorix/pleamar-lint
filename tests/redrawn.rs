//! `redrawn-shape` and `redrawn-motion`: a shape or an animation written again beside the component
//! that carries it.

mod common;

#[path = "common/repository.rs"]
mod repository;

use pleamar_lint::model::configuration::Configuration;
use pleamar_lint::model::finding::Finding;
use pleamar_lint::model::rule::Source;
use pleamar_lint::model::rules::{active_rules, check_together};
use repository::Project;

const SHAPE: &str = "redrawn-shape";
const MOTION: &str = "redrawn-motion";

fn found(name: &str, files: &[(&str, &str)]) -> Vec<Finding> {
    let text = format!("[rules.{name}]\nfiles = [\"**/*.plm\"]\n");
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

/// `Chip`, called by the scene and by `One`, draws a box of `40 × 2 * HALF`, corner 4.
const LIBRARY: &str = "library K {
    let HALF = 10
    component Chip() {
        box { from: 0, 0; size: 40, 2 * HALF; corner: 4 }
    }
    component One() { Chip() }
}
";

fn scene(body: &str) -> String {
    format!("import \"k.plm\"\nscene S {{\n    Chip()\n    One()\n{body}}}\n")
}

#[test]
fn shape_of_a_component_drawn_again_is_a_fault_that_names_it() {
    let scene = scene("    box { from: 5, 5; size: 40, 20; corner: 4; color: #fff }\n");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 5)], vec![]), "{findings:?}");
    assert!(findings[0].message.contains("`Chip`") && findings[0].message.contains("k.plm:3"), "{findings:?}");
}

#[test]
fn shape_with_fill_and_border_at_one_place_is_one_finding() {
    let scene = scene(
        "    box { from: 5, 5; size: 40, 20; corner: 4; color: #fff }\n    box { from: 5, 5; size: 40, 20; corner: 4; stroke: 1 }\n",
    );
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![("s.plm", 5)], vec![]), "{findings:?}");
}

#[test]
fn shape_known_by_a_default_value_is_a_doubt() {
    let library = "library K {
    let WIDE = 40
    component Chip(w: number = WIDE) {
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
    component Chip() { box { from: 0, 0; size: 40, 20; corner: 4 } }
    component Tag() { box { from: 0, 0; size: 40, 20; corner: 4 } }
    component One() {
        Chip()
        Tag()
    }
}
";
    let scene = scene("    Tag()\n    box { from: 5, 5; size: 40, 20; corner: 4 }\n");
    let findings = found(SHAPE, &[("k.plm", library), ("s.plm", &scene)]);
    assert_eq!(lines(&findings), (vec![], vec![("s.plm", 6)]), "{findings:?}");
    assert!(findings[0].message.contains("`Chip`") && findings[0].message.contains("`Tag`"), "{findings:?}");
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
    component Chip() { box { from: 0, 0; size: 10, 10; color: #fff } box { from: 0, 0; size: 10, 10; stroke: 1 } }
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
    let generated = "// generated: do not edit\nbox { from: 5, 5; size: 40, 20; corner: 4 }\n";
    let scene = scene("    include \"g.plm\"\n");
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("g.plm", generated), ("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn shape_allowed_with_a_reason_is_silent() {
    let scene = scene(
        "    // pleamar-lint: allow redrawn-shape -- a shadow of the chip\n    box { from: 5, 5; size: 40, 20; corner: 4 }\n",
    );
    let findings = found(SHAPE, &[("k.plm", LIBRARY), ("s.plm", &scene)]);
    assert!(findings.is_empty(), "{findings:?}");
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
    let scene = scene("    box { from: 5, 5; size: 40, 20; corner: 4 }\n");
    let files = [(".pleamar-lint/config.toml", config.as_str()), ("k.plm", LIBRARY), ("s.plm", scene.as_str())];
    let project = Project::new("redrawn-report", &files);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 0, "{shown}");
    assert!(shown.contains("1 in report (redrawn-shape 1)"), "{shown}");
    let (code, plan) = project.run(&["--plan"]);
    assert_eq!(code, 0, "{plan}");
    assert!(plan.contains("redrawn-shape"), "{plan}");
}
