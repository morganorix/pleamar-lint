//! Which sequences of calls `--structure` tells: one for each group of lines, without those of
//! strokes only or left on purpose (`docs/structure.md`).

mod common;
#[path = "common/repository.rs"]
mod repository;

use repository::Project;

const ATOMS: &str = "library Atoms {\n  component Glyph(n: number = 0) { box { size: n, 1 } }\n  component Caption(n: number = 0) { box { size: 1, n } }\n  component Badge() { box { size: 2, 2 } }\n}\n";

/// A scene that writes each of `groups` in a `group` of its own.
fn scene(groups: &[&str]) -> String {
    let mut scene = String::from("import \"atoms.plm\"\nscene App {\n  surface { size: 100, 100 }\n");
    for group in groups {
        scene.push_str("  group {\n");
        for call in group.split(' ') {
            scene.push_str("    ");
            scene.push_str(call);
            scene.push('\n');
        }
        scene.push_str("  }\n");
    }
    scene.push_str("}\n");
    scene
}

/// The output of `arguments` on a project of `files`, the same at each run.
fn told(name: &str, files: &[(&str, &str)], arguments: &[&str]) -> String {
    let project = Project::new(name, files);
    let (code, shown) = project.run(arguments);
    assert_eq!(code, 0, "{shown}");
    assert_eq!(
        project.run(arguments).1.replace(&project.0.display().to_string(), ""),
        shown.replace(&project.0.display().to_string(), "")
    );
    shown
}

/// The text of `--structure`.
fn map(name: &str, files: &[(&str, &str)]) -> String {
    told(name, files, &["--structure"])
}

/// The text of `--structure` for `scene` and the atoms.
fn of_scene(name: &str, scene: &str) -> String {
    map(name, &[("app.plm", scene), ("atoms.plm", ATOMS)])
}

#[test]
fn the_cuts_of_one_block_make_one_sequence_which_counts_the_others() {
    let block = "Glyph() Caption() Glyph() Caption()";
    let shown = of_scene("sequences-cuts", &scene(&[block, block, block]));
    assert!(shown.contains("(1 sequence in 6 places)"), "{shown}");
    assert!(shown.contains("1 other cut of these lines folded here: Glyph + Caption + Glyph + Caption"), "{shown}");
}

#[test]
fn a_sequence_with_three_places_of_its_own_stays() {
    let groups = [
        "Glyph() Caption()",
        "Glyph() Caption()",
        "Glyph() Caption()",
        "Glyph() Caption()",
        "Caption() Badge()",
        "Caption() Badge()",
        "Caption() Badge()",
        "Glyph() Caption() Badge()",
    ];
    let shown = of_scene("sequences-own", &scene(&groups));
    assert!(shown.contains("(2 sequences in "), "{shown}");
    assert!(shown.contains("Glyph + Caption: 5 places"), "{shown}");
    assert!(shown.contains("Caption + Badge: 4 places"), "{shown}");
}

#[test]
fn a_sequence_with_an_original_is_not_folded_into_one_without() {
    let atoms = ATOMS.replace(
        "library Atoms {\n",
        "library Atoms {\n  component Pair() {\n    Glyph()\n    Caption()\n  }\n  component Holder() {\n    Pair()\n  }\n",
    );
    let groups = [
        "Glyph() Caption() Badge()",
        "Glyph() Caption() Badge()",
        "Glyph() Caption() Badge()",
        "Glyph() Caption()",
        "Caption() Badge()",
        "Caption() Badge()",
    ];
    let app = scene(&groups).replace("size: 100, 100 }\n", "size: 100, 100 }\n  Pair()\n");
    let shown = map("sequences-original", &[("app.plm", &app), ("atoms.plm", &atoms)]);
    assert!(shown.contains("Caption + Badge: 5 places"), "{shown}");
    assert!(shown.contains("Glyph + Caption: 4 places"), "{shown}");
    assert!(shown.contains("call `Pair`"), "{shown}");
}

#[test]
fn two_scenes_that_share_a_file_tell_its_sequences_once() {
    let group = "  group {\n    Glyph()\n    Caption()\n  }\n";
    let part = format!("part Rows {{\n{}}}\n", group.repeat(3));
    let first = "import \"atoms.plm\"\nscene First {\n  surface { size: 1, 1 }\n  include \"rows.plm\"\n}\n";
    // The second scene writes two more places of the same sequence.
    let second = format!(
        "import \"atoms.plm\"\nscene Second {{\n  surface {{ size: 1, 1 }}\n  include \"rows.plm\"\n{}}}\n",
        group.repeat(2)
    );
    let files =
        [("first.plm", first), ("second.plm", second.as_str()), ("rows.plm", part.as_str()), ("atoms.plm", ATOMS)];
    let shown = map("sequences-scenes", &files);
    assert!(shown.contains("(1 sequence in 5 places)"), "{shown}");
    assert_eq!(shown.matches("Glyph + Caption: ").count(), 1, "{shown}");
    let json = told("sequences-scenes-json", &files, &["--structure", "--format", "json"]);
    let project_wide = json.split_once("\"later\":{\"assemblies\"").unwrap().1.split(",\"scenes\":").next().unwrap();
    assert_eq!(project_wide.matches("\"calls\":").count(), 1, "{json}");
}

const STROKES: &str = "library Strokes {\n  component Ln() { line { from: 0, 0; to: 1, 1 } }\n  component Bow(n: number = 1) {\n    let wide = n * 2\n    repeat k in 0..2 {\n      arc { radius: wide; width: 1 }\n    }\n  }\n  component Both() {\n    Ln()\n    path { stroke: 1; move 0, 0; line 1, 1 }\n  }\n  component Word() {\n    line { from: 0, 0; to: 1, 1 }\n    text \"a\" { }\n  }\n}\n";

/// Three groups of `group`, calls of the strokes library.
fn strokes(name: &str, group: &str, arguments: &[&str]) -> String {
    let app = scene(&[group, group, group]).replace("atoms.plm", "strokes.plm");
    told(name, &[("app.plm", &app), ("strokes.plm", STROKES)], arguments)
}

#[test]
fn a_sequence_of_strokes_only_is_counted_and_not_told() {
    let shown = strokes("sequences-strokes", "Bow() Both()", &["--structure"]);
    assert!(shown.contains("assembled pieces: not needed (0 sequences in 0 places)"), "{shown}");
    assert!(shown.contains("  1 sequence of strokes only, not told"), "{shown}");
    assert!(!shown.contains("step 3: "), "{shown}");
    let json = strokes("sequences-strokes-json", "Bow() Both()", &["--structure", "--format", "json"]);
    assert!(json.contains("\"strokes_only\":1"), "{json}");
}

#[test]
fn a_component_that_writes_a_text_makes_the_sequence_told() {
    let shown = strokes("sequences-words", "Ln() Word()", &["--structure"]);
    assert!(shown.contains("(1 sequence in 3 places)"), "{shown}");
    assert!(!shown.contains("strokes only"), "{shown}");
}

/// Three groups, with `comment` above the first call of the second one.
fn commented(comment: &str) -> String {
    let group = "Glyph() Caption()";
    scene(&[group, group, group]).replacen("  }\n  group {\n", &format!("  }}\n  group {{\n{comment}\n"), 1)
}

const MARKED: &str = "    // pleamar-lint: allow repeated-sequence -- alike by chance";

#[test]
fn a_sequence_left_on_purpose_is_told_in_one_line_with_its_reason() {
    let app = commented(MARKED);
    let line = app.lines().position(|line| line == MARKED).unwrap() + 1;
    let shown = of_scene("sequences-left", &app);
    assert!(shown.contains("assembled pieces: not needed (0 sequences in 0 places)"), "{shown}");
    let expected = format!("  1 sequence left on purpose: Glyph + Caption: alike by chance (app.plm:{line})");
    assert!(shown.contains(&expected), "{shown}");
    assert!(!shown.contains("leaves no sequence told here"), "{shown}");
    let json =
        told("sequences-left-json", &[("app.plm", &app), ("atoms.plm", ATOMS)], &["--structure", "--format", "json"]);
    assert!(json.contains("\"reason\":\"alike by chance\""), "{json}");
}

#[test]
fn a_marker_that_covers_no_sequence_is_told_by_structure() {
    let app = scene(&["Glyph()"]).replace("    Glyph()\n", &format!("{MARKED}\n    Glyph()\n"));
    let shown = of_scene("sequences-useless", &app);
    assert!(shown.contains("`repeated-sequence` at app.plm:5 leaves no sequence told here"), "{shown}");
}

#[test]
fn a_sequence_left_on_purpose_still_names_its_folded_cuts() {
    let block = "Glyph() Caption() Glyph() Caption()";
    let app = scene(&[block, block, block]).replacen("  group {\n", &format!("  group {{\n{MARKED}\n"), 1);
    let files = [("app.plm", app.as_str()), ("atoms.plm", ATOMS)];
    let shown = map("sequences-left-folded", &files);
    let line = shown.lines().find(|line| line.contains("left on purpose")).unwrap();
    assert!(line.contains("1 other cut of these lines folded here: Glyph + Caption + Glyph + Caption"), "{shown}");
    assert!(!shown.contains("folded into another"), "{shown}");
    let json = told("sequences-left-folded-json", &files, &["--structure", "--format", "json"]);
    let left = json.split_once("\"left_on_purpose\":[").unwrap().1.split("\"unused_markers\"").next().unwrap();
    assert!(left.contains("\"folded\":[[\"Glyph\",\"Caption\",\"Glyph\",\"Caption\"]]"), "{json}");
}

#[test]
fn the_folded_cuts_are_named_with_their_sequence_even_without_a_step() {
    let block = "Glyph() Caption() Glyph() Caption()";
    let shown = of_scene("sequences-folded-line", &scene(&[block, block, block]));
    let line = "  1 cut folded into another sequence: Glyph + Caption + Glyph + Caption in Glyph + Caption";
    assert!(shown.lines().any(|one| one == line), "{shown}");
}

#[test]
fn only_five_folded_cuts_are_named() {
    let mut atoms = String::from("library Atoms {\n");
    let mut groups = Vec::new();
    for number in 0..6 {
        for (letter, size) in [("A", "{number}, 1"), ("B", "1, {number}")] {
            let size = size.replace("{number}", &number.to_string());
            atoms.extend(["  component ", letter, &number.to_string(), "() { box { size: ", &size, " } }\n"]);
        }
        groups.extend(vec![format!("A{number}() B{number}() A{number}() B{number}()"); 3]);
    }
    atoms.push_str("}\n");
    let groups: Vec<&str> = groups.iter().map(String::as_str).collect();
    let shown = map("sequences-folded-five", &[("app.plm", &scene(&groups)), ("atoms.plm", &atoms)]);
    let line = shown.lines().find(|line| line.contains("folded into another sequence")).unwrap();
    assert!(line.contains("6 cuts folded"), "{shown}");
    assert_eq!(line.matches(" in A").count(), 5, "{shown}");
    assert!(line.ends_with("; … and 1 more (every one: --structure --format json)"), "{shown}");
}

#[test]
fn two_scenes_that_would_fold_differently_are_folded_together() {
    let group = |calls: &str| format!("  group {{\n    {}\n  }}\n", calls.replace(' ', "\n    "));
    let part = format!("part Rows {{\n{}}}\n", group("Glyph() Caption() Badge()").repeat(3));
    let with = |name: &str, own: String| {
        format!("import \"atoms.plm\"\nscene {name} {{\n  surface {{ size: 1, 1 }}\n  include \"rows.plm\"\n{own}}}\n")
    };
    // Alone, `First` tells `Glyph + Caption` and `Second` tells `Caption + Badge`.
    let first = with("First", group("Glyph() Caption()").repeat(2));
    let second = with("Second", group("Caption() Badge()").repeat(3));
    for (name, scene, told) in
        [("first", &first, "Glyph + Caption: 5 places"), ("second", &second, "Caption + Badge: 6 places")]
    {
        let files = [("app.plm", scene.as_str()), ("rows.plm", part.as_str()), ("atoms.plm", ATOMS)];
        let shown = map(&format!("sequences-alone-{name}"), &files);
        assert!(shown.contains("(1 sequence in "), "{shown}");
        assert!(shown.contains(told), "{shown}");
    }
    let files = [
        ("first.plm", first.as_str()),
        ("second.plm", second.as_str()),
        ("rows.plm", part.as_str()),
        ("atoms.plm", ATOMS),
    ];
    let shown = map("sequences-both", &files);
    assert!(shown.contains("(1 sequence in 6 places)"), "{shown}");
    assert!(shown.contains("Caption + Badge: 6 places"), "{shown}");
    let json = told("sequences-both-json", &files, &["--structure", "--format", "json"]);
    let project_wide = json.split_once("\"later\":{\"assemblies\"").unwrap().1.split(",\"scenes\":").next().unwrap();
    assert!(project_wide.contains("[\"Glyph\",\"Caption\"]"), "{json}");
    assert!(project_wide.contains("[\"Glyph\",\"Caption\",\"Badge\"]"), "{json}");
}

const CONFIGURATION: &str = "[rules.whitespace]\nfiles = [\"**/*.plm\"]\n";

#[test]
fn the_check_accepts_the_marker_and_wants_its_reason() {
    let app = commented(MARKED);
    let files = [(".pleamar-lint/config.toml", CONFIGURATION), ("app.plm", &app), ("atoms.plm", ATOMS)];
    let project = Project::new("sequences-check", &files);
    for arguments in [&["--all"][..], &["--all", "--fix"][..]] {
        let (code, shown) = project.run(arguments);
        assert_eq!(code, 0, "{arguments:?}: {shown}");
        assert!(!shown.contains("repeated-sequence"), "{shown}");
    }
    assert_eq!(std::fs::read_to_string(project.0.join("app.plm")).unwrap(), app);

    let bare = commented("    // pleamar-lint: allow repeated-sequence");
    project.write("app.plm", &bare);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 1, "{shown}");
    assert!(shown.contains("exception for `repeated-sequence` without a reason"), "{shown}");
    let (_, shown) = project.run(&["--structure"]);
    assert!(shown.contains("(1 sequence in 3 places)"), "{shown}");
}

#[test]
fn no_rule_of_a_project_takes_the_name() {
    let configuration = "[rules.repeated-sequence]\nkind = \"whitespace\"\nfiles = [\"**/*.plm\"]\n";
    let project = Project::new("sequences-name", &[(".pleamar-lint/config.toml", configuration)]);
    let (code, shown) = project.run(&["--all"]);
    assert_eq!(code, 2, "{shown}");
    assert!(shown.contains("rule name `repeated-sequence`"), "{shown}");
}
