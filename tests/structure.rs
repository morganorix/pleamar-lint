//! `--structure`: the map of how a project is built.

mod common;

use common::text;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-structure-{name}-{}", std::process::id()));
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

    fn map(&self) -> String {
        let output = self.run(&["--structure"]);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The line of the map about the unit `name`.
fn line_of<'map>(map: &'map str, name: &str) -> &'map str {
    map.lines().find(|line| line.split_whitespace().next() == Some(name)).unwrap_or_else(|| panic!("{name}: {map}"))
}

/// The role under which the unit `name` is listed.
fn group_of<'map>(map: &'map str, name: &str) -> &'map str {
    let mut group = "";
    for line in map.lines() {
        if line.starts_with("  ") && !line.starts_with("   ") {
            group = line.trim();
        }
        if line.starts_with("      ") && line.split_whitespace().next() == Some(name) {
            return group;
        }
    }
    panic!("{name}: {map}")
}

#[test]
fn roles_follow_the_callers_and_the_state_read() {
    let project = Project::new(
        "roles",
        &[
            (
                "app.plm",
                "import \"kit/a.plm\"\nscene App {\n  fact open = 0\n  let gap = 4\n  let shown = open * 2\n  One()\n  Two()\n}\n",
            ),
            (
                "kit/a.plm",
                "library Kit {\n  component Plain() { box { size: gap, gap } }\n  component Reads() { box { size: open, 1 } }\n  component Derived() { box { size: shown, 1 } }\n  component One() {\n    Plain()\n    Reads()\n    Derived()\n  }\n  component Two() {\n    Plain()\n    Reads()\n    Derived()\n  }\n  component Unused() { box { } }\n}\n",
            ),
        ],
    );
    let map = project.map();
    assert!(group_of(&map, "Plain").starts_with("generic"), "{map}");
    assert!(group_of(&map, "Reads").starts_with("shared"), "{map}");
    assert!(group_of(&map, "Derived").starts_with("shared"), "{map}");
    assert!(group_of(&map, "One").starts_with("own"), "{map}");
    assert!(line_of(&map, "Unused").contains("never called"), "{map}");
    assert!(line_of(&map, "Plain").contains("kit/a.plm:2"), "{map}");
    assert!(line_of(&map, "Reads").contains("open"), "{map}");
    assert!(map.contains("unresolved calls and missing files: 0"), "{map}");
}

#[test]
fn as_include_while_mount_and_lib_are_followed() {
    let project = Project::new(
        "links",
        &[
            (
                "app.plm",
                "import \"menu.plm\" as menu\nimport \"lib:tide/parts/button\" as tide\nscene App {\n  fact panel = 0\n  menu.Row()\n  tide.Press()\n  include \"pages/wifi.plm\" while panel == 1\n  mount \"clock.plm\" Clock() as clock\n}\n",
            ),
            ("menu.plm", "library Menu {\n  component Row() { box { } }\n}\n"),
            ("lib/tide/pleamar-lib", "name tide\nversion 1.0.0\nlanguage 0.11\n"),
            (
                "lib/tide/parts/button.plm",
                "library Button {\n  component Press() { box { } }\n  component Spare() { box { } }\n}\n",
            ),
            ("pages/wifi.plm", "part Wifi {\n  menu.Row()\n}\n"),
            ("clock.plm", "library Time {\n  component Clock() { box { } }\n}\n"),
        ],
    );
    let map = project.map();
    assert!(group_of(&map, "Row").starts_with("generic"), "{map}");
    assert!(line_of(&map, "Press").contains("only called by App"), "{map}");
    assert!(line_of(&map, "Clock").contains("only called by App"), "{map}");
    assert!(line_of(&map, "Wifi").contains("included by App"), "{map}");
    assert!(line_of(&map, "Spare").contains("public library"), "{map}");
    assert!(map.contains("unresolved calls and missing files: 0"), "{map}");
}

#[test]
fn a_circle_of_imports_two_names_and_unknown_calls_are_told() {
    let project = Project::new(
        "doubts",
        &[
            (
                "app.plm",
                "import \"a.plm\" as a\nimport \"b.plm\" as b\nimport \"gone.plm\"\nscene App {\n  a.Row()\n  b.Row()\n  Ghost()\n}\n",
            ),
            ("a.plm", "import \"b.plm\"\nlibrary A {\n  component Row() { box { } }\n}\n"),
            ("b.plm", "import \"a.plm\"\nlibrary B {\n  component Row() { box { } }\n}\n"),
        ],
    );
    let map = project.map();
    assert_eq!(map.lines().filter(|line| line.trim_start().starts_with("Row ")).count(), 2, "{map}");
    assert!(map.contains("app.plm:7: `Ghost`"), "{map}");
    assert!(map.contains("app.plm:3: `gone.plm`"), "{map}");
    assert!(map.contains("unresolved calls and missing files: 2"), "{map}");
}

#[test]
fn an_ambiguous_name_is_not_guessed() {
    let project = Project::new(
        "ambiguous",
        &[
            ("app.plm", "import \"a.plm\"\nimport \"b.plm\"\nscene App {\n  Row()\n}\n"),
            ("a.plm", "library A {\n  component Row() { box { } }\n}\n"),
            ("b.plm", "library B {\n  component Row() { box { } }\n}\n"),
        ],
    );
    let map = project.map();
    assert!(map.contains("app.plm:4: `Row` is ambiguous"), "{map}");
    assert_eq!(map.lines().filter(|line| line.ends_with("  never called")).count(), 2, "{map}");
}

#[test]
fn a_call_to_the_library_of_the_engine_is_told_as_such() {
    let project = Project::new("engine", &[("app.plm", "import \"pleamar:ui\"\nscene App {\n  Switch()\n}\n")]);
    let map = project.map();
    assert!(map.contains("app.plm:3: `Switch` is not among the files of the project: it may be of a library"), "{map}");
    assert!(map.contains("unresolved calls and missing files: 0"), "{map}");
}

#[test]
fn a_dotted_name_of_the_scene_is_a_state_too() {
    let project = Project::new(
        "dotted",
        &[(
            "app.plm",
            "scene App {\n  prop kp.o = 0\n  component Row() {\n    box { opacity: kp.o }\n  }\n  \
             component Own() {\n    prop kp.o = 1\n    box { opacity: kp.o }\n  }\n  \
             component One() {\n    Row()\n    Own()\n  }\n  component Two() {\n    Row()\n    Own()\n  }\n  \
             One()\n  Two()\n}\n",
        )],
    );
    let map = project.map();
    assert!(map.contains("Row  app.plm:3  2 callers: One, Two; uses kp.o"), "{map}");
    assert!(map.contains("(1 generic, 1 shared"), "{map}");
}

#[test]
fn what_follows_an_event_of_the_logic_is_read() {
    let project = Project::new(
        "arrow",
        &[(
            "app.plm",
            "scene App {\n  event opened ->\n  prop shown = 0\n  component Row() {\n    box { opacity: shown }\n  }\n  \
             event closed ->\n  component Other() {\n  }\n  Row()\n  Other()\n}\n",
        )],
    );
    let map = project.map();
    assert!(map.contains("only called by App; uses shown"), "{map}");
    assert!(map.contains("2 components"), "{map}");
}

#[test]
fn a_project_without_scene_or_without_files_has_a_map() {
    let library = Project::new("library", &[("kit.plm", "library Kit {\n  component Card() { box { } }\n}\n")]);
    let map = library.map();
    assert!(map.contains("files no scene reaches"), "{map}");
    assert!(line_of(&map, "Card").contains("never called, in a library no scene reaches"), "{map}");
    let empty = Project::new("empty", &[("notes.md", "nothing\n")]);
    assert!(empty.map().contains("0 scenes, 0 components, 0 parts"));
}

#[test]
fn the_map_is_the_same_twice_writes_nothing_and_respects_ignore() {
    let project = Project::new(
        "stable",
        &[
            (".pleamar-lint/config.toml", "[project]\nignore = [\"old/**\"]\n"),
            ("app.plm", "scene App {\n}\n"),
            ("old/app.plm", "scene Old {\n}\n"),
        ],
    );
    let first = project.map();
    assert_eq!(first, project.map());
    assert!(!first.contains("Old"), "{first}");
    assert_eq!(fs::read_dir(&project.0).unwrap().count(), 3);
    assert_eq!(fs::read_dir(project.0.join(".pleamar-lint")).unwrap().count(), 1);
}

#[test]
fn it_goes_with_no_other_action_and_fails_on_a_missing_folder() {
    let project = Project::new("usage", &[("app.plm", "scene App {\n}\n")]);
    for others in [
        &["--all"][..],
        &["--scope"],
        &["--fix"],
        &["--write-baseline"],
        &["--plan"],
        &["--init"],
        &["--dry-run"],
        &["--format", "github"],
    ] {
        let mut arguments = vec!["--structure"];
        arguments.extend(others);
        let output = project.run(&arguments);
        assert_eq!(output.status.code(), Some(2), "{others:?}");
        assert!(text(&output.stderr).contains("pleamar-lint: error:"), "{others:?}");
    }
    let missing = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
        .args(["--structure", "/nonexistent-pleamar-project"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
}

/// The line about a library component called by two others, in a scene that declares `state`.
fn subject(name: &str, state: &str, body: &str) -> String {
    let scene = format!(
        "import \"w.plm\"\nscene App {{\n  {state}\n  component One() {{\n    Subject()\n  }}\n  \
         component Two() {{\n    Subject()\n  }}\n  One()\n  Two()\n}}\n"
    );
    let library = format!("library W {{\n  component Subject(given: number = 0) {{\n    {body}\n  }}\n}}\n");
    let project = Project::new(name, &[("app.plm", &scene), ("w.plm", &library)]);
    line_of(&project.map(), "Subject").to_owned()
}

const ZONE: &str = "zone box z { size: 1, 1 }\n";

#[test]
fn every_way_of_depending_on_the_scene_is_a_use() {
    let on_press = |effect: &str| format!("{ZONE}    on press z {{\n      {effect}\n    }}");
    let cases: [(&str, &str, String, &str); 16] = [
        ("bare-service", "service bluetooth { on: bool }", "box { opacity: bluetooth.on }".into(), "bluetooth"),
        (
            "dotted-service",
            "service audio.level { level: number }",
            "box { opacity: audio.level.level }".into(),
            "audio.level",
        ),
        ("windows", "windows win max 6", "box { opacity: win.0.open }".into(), "win"),
        ("write", "fact open = 0", on_press("open = 1"), "open"),
        ("add", "fact open = 0", on_press("open += 1"), "open"),
        ("transition", "prop slide = 0", on_press("slide: 1"), "slide"),
        ("follow", "prop slide = 0", "follow slide = 1".into(), "slide"),
        ("toggle", "fact open = 0", on_press("toggle open"), "open"),
        ("emit", "event done", on_press("emit done"), "done"),
        ("listen", "event done", "on done {\n    }".into(), "done"),
        ("listen-change", "fact open = 0", "on change open {\n    }".into(), "open"),
        ("listen-zone", "zone box stage { size: 1, 1 }", "on press stage {\n    }".into(), "stage"),
        ("double-zone", "zone box stage { size: 1, 1 }", "on double stage {\n    }".into(), "stage"),
        ("pinch-zone", "zone box stage { size: 1, 1 }", "on pinch stage {\n    }".into(), "stage"),
        ("event-double", "event double", "on double {\n    }".into(), "double"),
        ("layer", "prop slide = 0", "layer face {\n      up while true { slide: 1 }\n    }".into(), "slide"),
    ];
    for (name, state, body, used) in cases {
        let line = subject(name, state, &body);
        assert!(line.ends_with(&format!("; uses {used}")), "{name}: {line}");
    }
}

#[test]
fn what_a_component_receives_or_declares_is_not_a_use() {
    let cases = [
        ("parameter", "fact given = 0", "box { opacity: given }".to_owned()),
        ("click", "fact open = 0", "on click {\n    }".to_owned()),
        ("key", "fact Escape = 0", "on keyup Escape {\n    }".to_owned()),
        ("own-zone", "zone box z { size: 1, 1 }", format!("on press z {{\n    }}\n    {ZONE}")),
        (
            "own-fact",
            "fact open = 0",
            format!(
                "fact open = 0\n    {ZONE}    on press z {{ open = 1; toggle open }}\n    on change open {{\n    }}"
            ),
        ),
        (
            "own-event",
            "event done",
            format!("event done\n    {ZONE}    on press z {{ emit done }}\n    on done {{\n    }}"),
        ),
        ("own-prop", "prop slide = 0", format!("prop slide = 0\n    {ZONE}    on press z {{ slide: 1 }}")),
        ("element-key", "prop opacity = 0", "box { opacity: 1 }".to_owned()),
    ];
    for (name, state, body) in cases {
        let line = subject(name, state, &body);
        assert!(line.ends_with("  2 callers: One, Two"), "{name}: {line}");
    }
}

#[test]
fn the_summary_comes_first_and_counts_the_engine_names_apart() {
    let project = Project::new(
        "summary",
        &[
            ("app.plm", "import \"pleamar:ui\"\nimport \"gone.plm\"\nscene App {\n  Switch()\n}\n"),
            ("alone.plm", "component Alone() { box { } }\n"),
            ("kit.plm", "library Kit {\n  component Card() { box { } }\n}\n"),
        ],
    );
    let map = project.map();
    let head: Vec<&str> = map.lines().take(2).collect();
    assert_eq!(
        head,
        [
            "summary: 1 scenes, 2 components, 0 parts (0 generic, 0 shared, 0 of one caller, 2 never called)",
            "summary: 1 unresolved calls and missing files, 1 names that may be of the engine's library",
        ],
        "{map}"
    );
    // The answers about the values and their first step come between the summary and the map.
    let mut after = map.lines().skip_while(|line| *line != "assembled pieces, pages and finishing");
    // The lines of the last three stages are indented under their title: the map comes right after them.
    let next = after.nth(1).and_then(|_| after.find(|line| !line.starts_with("  ")));
    assert_eq!(next, Some("scene App (app.plm:3)"), "{map}");
    assert!(map.contains("names that may be of the engine's library: 1\n  app.plm:4: `Switch`"), "{map}");
    assert!(line_of(&map, "Alone").ends_with("never called, no scene reaches its file"), "{map}");
    assert!(line_of(&map, "Card").ends_with("never called, in a library no scene reaches"), "{map}");
}

#[test]
fn state_of_another_library_of_the_scene_is_a_use() {
    let project = Project::new(
        "library-state",
        &[
            ("app.plm", "import \"clock.plm\"\nimport \"kit.plm\"\nscene App {\n  One()\n  Two()\n}\n"),
            (
                "clock.plm",
                "library Clock {\n  fact seconds = 0\n  component Face() { box { size: seconds, 1 } }\n  component Left() { Face() }\n  component Right() { Face() }\n}\n",
            ),
            (
                "kit.plm",
                "library Kit {\n  component Reads() { box { size: Clock.seconds, 1 } }\n  component One() {\n    Reads()\n    Left()\n  }\n  component Two() {\n    Reads()\n    Right()\n  }\n}\n",
            ),
        ],
    );
    let map = project.map();
    assert!(group_of(&map, "Reads").starts_with("shared"), "{map}");
    assert!(line_of(&map, "Reads").contains("Clock.seconds"), "{map}");
    // The state of its own library never counts.
    assert!(group_of(&map, "Face").starts_with("generic"), "{map}");
}

#[test]
fn state_of_a_library_the_component_imports_itself_is_no_use() {
    let scene = "import \"w.plm\"\nimport \"clock.plm\"\nscene App {\n  One()\n  Two()\n}\n";
    let library = "import \"mid.plm\"\nlibrary W {\n  component Subject() { box { size: Clock.seconds, 1 } }\n  component One() { Subject() }\n  component Two() { Subject() }\n}\n";
    let mid = "import \"clock.plm\"\nlibrary Mid { }\n";
    let clock = "library Clock {\n  fact seconds = 0\n}\n";
    let files = [("app.plm", scene), ("w.plm", library), ("mid.plm", mid), ("clock.plm", clock)];
    let map = Project::new("own-import-state", &files).map();
    assert!(group_of(&map, "Subject").starts_with("generic"), "{map}");
}

/// Two atoms, then three rows that call them in the same order.
const ATOMS: &str = "library Atoms {\n  component Glyph(n: number = 0) { box { size: n, 1 } }\n  component Caption(n: number = 0) { box { size: 1, n } }\n}\n";

fn rows(count: usize, between: &str) -> String {
    let mut scene = String::from("import \"atoms.plm\"\nscene App {\n  surface { size: 100, 100 }\n");
    for number in 0..count {
        writeln!(scene, "  group {{\n    Glyph({number})\n{between}    Caption(7)\n  }}").unwrap();
    }
    scene.push_str("}\n");
    scene
}

/// The line numbers that the output cites for `path`, below the line that holds `title`.
fn cited(map: &str, title: &str, path: &str) -> Vec<usize> {
    let mut after = map.lines().skip_while(|line| !line.contains(title));
    let prefix = format!("{path}:");
    let found = after.find_map(|line| line.trim().strip_prefix(&prefix).map(str::to_owned));
    let found = found.unwrap_or_else(|| panic!("{title} {path}: {map}"));
    found.split(',').map(|one| one.split('×').next().unwrap().parse().unwrap()).collect()
}

#[test]
fn a_sequence_of_calls_written_three_times_is_an_assembled_piece() {
    let scene = rows(3, "");
    let project = Project::new("assembly", &[("app.plm", &scene), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("assembled pieces: absent (1 sequence in 3 places)"), "{map}");
    assert!(map.contains("step 3: "), "{map}");
    assert!(map.contains("Glyph + Caption: 3 places"), "{map}");
    assert!(map.contains("varies: Glyph argument 1"), "{map}");
    for line in cited(&map, "Glyph + Caption: 3 places", "app.plm") {
        assert!(scene.lines().nth(line - 1).unwrap().contains("Glyph("), "{line}: {map}");
    }
    assert_eq!(map, project.map());

    let twice = Project::new("assembly-twice", &[("app.plm", &rows(2, "")), ("atoms.plm", ATOMS)]);
    let map = twice.map();
    assert!(map.contains("assembled pieces: not needed (0 sequences in 0 places)"), "{map}");
    assert!(!map.contains("step 3: "), "{map}");

    let apart = rows(3, "    box { size: 1, 1 }\n");
    let apart = Project::new("assembly-apart", &[("app.plm", &apart), ("atoms.plm", ATOMS)]);
    let map = apart.map();
    assert!(map.contains("assembled pieces: not needed"), "{map}");
}

#[test]
fn a_shared_component_that_calls_others_makes_the_sequence_bypassed() {
    let atoms = ATOMS.replace("library Atoms {\n", "library Atoms {\n  component Pair() {\n    Caption(1)\n    Caption(2)\n  }\n  component Holder() {\n    Pair()\n  }\n");
    let scene = rows(3, "").replace("scene App {\n", "scene App {\n  Pair()\n  group { Pair() }\n");
    let project = Project::new("assembly-bypassed", &[("app.plm", &scene), ("atoms.plm", &atoms)]);
    let map = project.map();
    assert!(map.contains("assembled pieces: bypassed (1 sequence in 3 places)"), "{map}");
}

#[test]
fn a_sequence_inside_a_longer_one_at_the_same_places_is_told_once() {
    let scene = rows(3, "").replace("    Caption(7)\n", "    Caption(7)\n    Glyph(9)\n");
    let project = Project::new("assembly-longer", &[("app.plm", &scene), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("Glyph + Caption + Glyph: 3 places"), "{map}");
    assert!(map.contains("assembled pieces: absent (1 sequence in 3 places)"), "{map}");
}

/// A scene of `lines` lines of code that writes two pages in place.
fn pages(lines: usize, second: &str) -> String {
    let mut scene = String::from("scene App {\n  surface { size: 100, 100 }\n  pages view {\n");
    scene.push_str("    page one \"One\" {\n      box { size: 1, 1 }\n    }\n");
    scene.push_str(second);
    scene.push_str("  }\n");
    let written = scene.lines().count() + 1;
    for number in written..lines {
        writeln!(scene, "  fact f{number} = 0").unwrap();
    }
    scene.push_str("  // a comment is no code\n\n}\n");
    scene
}

const SECOND_PAGE: &str = "    page two \"Two\" {\n      box { size: 2, 2 }\n    }\n";

#[test]
fn a_long_file_with_several_pages_written_in_place_is_told() {
    let scene = pages(1001, SECOND_PAGE);
    let project = Project::new("pages", &[("app.plm", &scene)]);
    let map = project.map();
    assert!(map.contains("pages and scenes: absent (1 file)"), "{map}");
    assert!(map.contains("step 4: "), "{map}");
    assert!(map.contains("app.plm: 1001 lines of code"), "{map}");
    assert!(map.contains("lines 4 to 6 of the file"), "{map}");
    for line in cited(&map, "app.plm: 1001 lines of code", "app.plm") {
        assert!(scene.lines().nth(line - 1).unwrap().trim().starts_with("page "), "{line}: {map}");
    }

    for (name, scene) in [("pages-short", pages(1000, SECOND_PAGE)), ("pages-one", pages(1001, ""))] {
        let project = Project::new(name, &[("app.plm", &scene)]);
        let map = project.map();
        assert!(map.contains("pages and scenes: not needed (0 files)"), "{name}: {map}");
        assert!(!map.contains("step 4: "), "{map}");
    }

    let with_part = pages(1001, SECOND_PAGE).replace("  pages view {\n", "  include \"extra.plm\"\n  pages view {\n");
    let project = Project::new("pages-part", &[("app.plm", &with_part), ("extra.plm", "part Extra {\n  box { }\n}\n")]);
    let map = project.map();
    assert!(map.contains("pages and scenes: bypassed (1 file)"), "{map}");

    let shown = pages(1001, "").replace(
        "  pages view {\n",
        "  group {\n    show: tab == 1\n    box { size: 3, 3 }\n  }\n  group {\n    show: tab == 2\n    box { size: 4, 4 }\n  }\n  pages view {\n",
    );
    let project = Project::new("pages-doubt", &[("app.plm", &shown)]);
    let map = project.map();
    assert!(map.contains("doubt: app.plm"), "{map}");
}

/// The part of a long file with two pages, and the scene that includes it after `imports`.
fn long_part(name: &str, imports: &str) -> Project {
    let part = pages(1002, SECOND_PAGE).replace("scene App {\n  surface { size: 100, 100 }\n", "part Long {\n");
    let scene = format!("{imports}scene App {{\n  surface {{ size: 100, 100 }}\n  include \"long.plm\"\n}}\n");
    Project::new(name, &[("app.plm", &scene), ("long.plm", &part), ("atoms.plm", ATOMS)])
}

/// The same movement written `count` times: a property, what it follows and the reset.
fn moving(count: usize) -> String {
    let mut scene = String::new();
    for number in 0..count {
        writeln!(
            scene,
            "  prop fade{number} = 0 ~quick\n  follow fade{number} = if(there, 1, 0)\n  on change there while not there {{ fade{number}: 0 ~0ms }}"
        )
        .unwrap();
    }
    scene
}

#[test]
fn copied_animations_are_the_finishing_step() {
    let head = "scene App {\n  surface { size: 100, 100 }\n  fact there = 0\n";
    let project = Project::new("finishing", &[("app.plm", &format!("{head}{}}}\n", moving(3)))]);
    let map = project.map();
    assert!(map.contains("finishing: to do (1 repeated animation)"), "{map}");
    assert!(map.contains("step 5: "), "{map}");

    let project = Project::new("finishing-none", &[("app.plm", &format!("{head}{}}}\n", moving(1)))]);
    let map = project.map();
    assert!(map.contains("finishing: not needed (0 repeated animations)"), "{map}");
    assert!(!map.contains("step 5: "), "{map}");
}

#[test]
fn only_the_first_stage_to_do_gives_its_step_and_generated_or_aside_files_are_left_alone() {
    let scene = rows(3, "").replace("scene App {\n", &format!("scene App {{\n  fact there = 0\n{}", moving(3)));
    let project = Project::new("one-step", &[("app.plm", &scene), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("step 3: "), "{map}");
    assert!(!map.contains("step 5: "), "{map}");
    assert!(map.contains("finishing: to do (1 repeated animation)"), "{map}");

    let generated = format!("// generated, do not edit\n{}", rows(3, ""));
    let project = Project::new("assembly-generated", &[("app.plm", &generated), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("assembled pieces: to check"), "{map}");
    assert!(!map.contains("step 3: "), "{map}");

    let main = "scene Main {\n  surface { size: 1, 1 }\n}\n";
    let aside = rows(3, "").replace("\"atoms.plm\"", "\"../atoms.plm\"");
    let project = Project::new("assembly-aside", &[("app.plm", main), ("tests/app.plm", &aside), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("assembled pieces: not needed"), "{map}");
    assert!(!map.contains("step 3: "), "{map}");
}

#[test]
fn the_later_stages_are_in_the_json_and_nothing_is_written() {
    let scene = rows(3, "");
    let project = Project::new("later-json", &[("app.plm", &scene), ("atoms.plm", ATOMS)]);
    let output = project.run(&["--structure", "--format", "json"]);
    let json = text(&output.stdout);
    assert!(
        json.contains(
            "\"later\":{\"assemblies\":{\"answer\":\"absent\",\"sequences\":[{\"calls\":[\"Glyph\",\"Caption\"]"
        ),
        "{json}"
    );
    assert!(json.contains("step 3: "), "{json}");
    assert_eq!(json, text(&project.run(&["--structure", "--format", "json"]).stdout));
    let mut names: Vec<_> = fs::read_dir(&project.0).unwrap().map(|one| one.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, ["app.plm", "atoms.plm"]);
    assert_eq!(fs::read_to_string(project.0.join("app.plm")).unwrap(), scene);
}

/// The text from the line that starts with `title` on.
fn from<'map>(map: &'map str, title: &str) -> &'map str {
    map.find(title).and_then(|at| map.get(at..)).unwrap_or_else(|| panic!("no {title}: {map}"))
}

/// A long scene: `body`, then facts up to `lines` lines of code.
fn long(body: &str, lines: usize) -> String {
    let mut scene = format!("scene App {{\n{body}");
    let written = scene.lines().count() + 1;
    for number in written..lines {
        writeln!(scene, "  fact f{number} = 0").unwrap();
    }
    scene.push_str("}\n");
    scene
}

#[test]
fn a_surface_drawn_by_its_pages_alone_is_not_counted_as_one_more_page() {
    let paged = "    pages view {\n      page one \"One\" {\n        box { size: 1, 1 }\n      }\n    }\n";
    let only = long(&format!("  surface main {{\n    size: 100, 100\n{paged}  }}\n"), 1001);
    let project = Project::new("pages-once", &[("app.plm", &only)]);
    let map = project.map();
    assert!(map.contains("pages and scenes: not needed (0 files)"), "{map}");

    let drawn = long(&format!("  surface main {{\n    size: 100, 100\n    box {{ size: 9, 9 }}\n{paged}  }}\n"), 1001);
    let project = Project::new("pages-and-surface", &[("app.plm", &drawn)]);
    let map = project.map();
    assert!(map.contains("pages and scenes: absent (1 file)"), "{map}");
    let step = from(&map, "step 4: ");
    assert!(step.contains("1. page one of app.plm"), "{map}");
    assert!(!step.contains("1. surface main"), "{map}");
    assert!(!step.contains("later, one at a time: surface main"), "{map}");
}

/// Three groups of `Glyph` then `Caption`, after `head`.
fn triples(head: &str) -> String {
    let mut found = head.to_owned();
    for number in 0..3 {
        writeln!(found, "  group {{\n    Glyph({number})\n    Caption(7)\n  }}").unwrap();
    }
    found
}

#[test]
fn an_original_is_called_from_its_own_file() {
    let atoms = ATOMS.replace(
        "library Atoms {\n",
        "library Atoms {\n  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n  component Holder() {\n    Pair()\n  }\n",
    );
    let scene = format!("{}  Pair()\n}}\n", triples("import \"atoms.plm\"\nscene App {\n  surface { size: 1, 1 }\n"));
    let other = format!("{}}}\n", triples("import \"atoms.plm\"\nscene Other {\n  surface { size: 1, 1 }\n"));
    let project = Project::new("original", &[("app.plm", &scene), ("other.plm", &other), ("atoms.plm", &atoms)]);
    let map = project.map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("destination: atoms.plm (complete)"), "{map}");
    assert!(step.contains("call `Pair`"), "{map}");
    assert!(!step.contains("write the component in the destination"), "{map}");
    assert!(!step.contains("widgets.plm"), "{map}");

    let project = Project::new("original-none", &[("app.plm", &rows(3, "")), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("write the component in the destination"), "{map}");
    assert!(!map.contains("call `"), "{map}");
}

#[test]
fn an_original_that_would_close_a_circle_is_said_and_not_proposed() {
    let kit = "import \"atoms.plm\"\nimport \"places.plm\"\nlibrary Kit {\n  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n  component Holder() {\n    Pair()\n  }\n}\n";
    let mut places = String::from("import \"atoms.plm\"\nlibrary Places {\n");
    for number in 0..3 {
        writeln!(
            places,
            "  component Row{number}() {{\n    group {{\n      Glyph({number})\n      Caption(7)\n    }}\n  }}"
        )
        .unwrap();
    }
    places.push_str("}\n");
    let scene = "import \"atoms.plm\"\nimport \"places.plm\"\nimport \"kit.plm\"\nscene App {\n  surface { size: 1, 1 }\n  Pair()\n  Row0()\n  Row1()\n  Row2()\n}\n";
    let files = [("app.plm", scene), ("atoms.plm", ATOMS), ("kit.plm", kit), ("places.plm", &places)];
    let map = Project::new("original-circle", &files).map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("`Pair` (kit.plm) already writes Glyph + Caption"), "{map}");
    assert!(step.contains("circle"), "{map}");
    assert!(!step.contains("destination: "), "{map}");
}

#[test]
fn folders_of_tests_generated_files_and_other_groups_are_never_a_destination() {
    let part = "part Rows {\n  group {\n    Glyph(5)\n    Caption(7)\n  }\n}\n";
    let scene = rows(2, "").replace("scene App {\n", "scene App {\n  include \"rows.plm\"\n");
    let library = "library Extra { }\n";
    let generated = "// generated, do not edit\nlibrary Made { }\n";
    let files = [
        ("app.plm", scene.as_str()),
        ("rows.plm", part),
        ("atoms.plm", ATOMS),
        ("tests/widgets/t.plm", library),
        ("build/widgets/made.plm", generated),
        ("other.plm", "import \"far/widgets/w.plm\"\nscene Other {\n  surface { size: 1, 1 }\n}\n"),
        ("far/widgets/w.plm", library),
    ];
    let map = Project::new("widgets-elsewhere", &files).map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("destination: widgets.plm (new file)"), "{map}");

    // Without the other group: a folder that no group reaches is nobody's in a project of two.
    let mut near = files[..5].to_vec();
    near.push(("widgets/w.plm", library));
    let map = Project::new("widgets-here", &near).map();
    assert!(from(&map, "step 3: ").contains("destination: widgets/widgets.plm (new file)"), "{map}");

    let paged = pages(1001, SECOND_PAGE);
    let files = [("app.plm", paged.as_str()), ("tests/pages/t.plm", "part T {\n}\n")];
    let map = Project::new("pages-folder-aside", &files).map();
    assert!(from(&map, "step 4: ").contains("destination: pages/one.plm (new file)"), "{map}");
    let files = [("app.plm", paged.as_str()), ("page/kept.plm", "part Kept {\n}\n")];
    let map = Project::new("pages-folder-here", &files).map();
    assert!(from(&map, "step 4: ").contains("destination: page/one.plm (new file)"), "{map}");
}

#[test]
fn a_new_library_says_what_it_imports() {
    let part = "part Rows {\n  group {\n    Glyph(5)\n    Switch()\n    Caption(7)\n  }\n}\n";
    let scene = rows(2, "    Switch()\n").replace("\"atoms.plm\"\n", "\"lib/atoms.plm\"\nimport \"pleamar:ui\"\n");
    let scene = scene.replace("scene App {\n", "scene App {\n  include \"rows.plm\"\n");
    let project = Project::new("new-imports", &[("app.plm", &scene), ("rows.plm", part), ("lib/atoms.plm", ATOMS)]);
    let map = project.map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("in widgets.plm, write: import \"lib/atoms.plm\""), "{map}");
    assert!(!step.contains("write: import \"pleamar:ui\""), "{map}");

    let project = Project::new("same-file-imports", &[("app.plm", &rows(3, "")), ("atoms.plm", ATOMS)]);
    assert!(!project.map().contains(", write: import"));
}

#[test]
fn the_page_step_gives_the_include_line() {
    let project = Project::new("include-line", &[("app.plm", &pages(1001, SECOND_PAGE))]);
    let map = project.map();
    let step = from(&map, "step 4: ");
    assert!(step.contains("in app.plm, where the block was, write: include \"pages/one.plm\""), "{map}");
    assert!(step.contains("the new file needs no `import`"), "{map}");

    let big = pages(1001, SECOND_PAGE).replace("scene App {", "part Big {");
    let files = [
        ("app.plm", "scene App {\n  include \"ui/big.plm\"\n}\n"),
        ("ui/big.plm", &big),
        ("pages/kept.plm", "part Kept {\n}\n"),
    ];
    let map = Project::new("include-up", &files).map();
    assert!(from(&map, "step 4: ").contains("write: include \"../pages/one.plm\""), "{map}");
}

#[test]
fn finishing_says_what_the_drawings_vary() {
    let mut cards = String::new();
    for number in 0..3 {
        writeln!(cards, "  box {{ at: {number}, 0; size: 456, 64; corner: 16; fill: #00000{number} }}").unwrap();
    }
    // Two copies by hand and one generated: the scene is to check for drawings.
    let hidden = "  box { at: 0, 200; size: 33, 33; corner: 3 }\n  box { at: 50, 200; size: 33, 33; corner: 3 }\n";
    let made = "// generated, do not edit\npart Made {\n  box { at: 90, 200; size: 33, 33; corner: 3 }\n}\n";
    let scene = format!("scene App {{\n  include \"made.plm\"\n{cards}{hidden}}}\n");
    let files = [("app.plm", scene.as_str()), ("made.plm", made), ("other.plm", "scene Other { }\n")];
    let map = Project::new("finishing-varies", &files).map();
    let step = from(&map, "step 5: ");
    assert!(step.contains("varies: position; colour"), "{map}");
    assert!(!step.contains("varies: nothing"), "{map}");
}

#[test]
fn a_stage_to_check_is_named_instead_of_nothing_alone() {
    let generated = format!("// generated, do not edit\n{}", rows(3, ""));
    let project = Project::new("blocked", &[("app.plm", &generated), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.contains("nothing to propose until assembled pieces, `to check`, is checked"), "{map}");
    assert!(map.contains("  to check first: "), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("\"to_check_first\":\"assembled pieces\""), "{json}");

    let project = Project::new("not-blocked", &[("app.plm", &rows(2, "")), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(map.lines().any(|line| line == "nothing to propose"), "{map}");
    assert!(!map.contains("to check first"), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("\"to_check_first\":null"), "{json}");
}

#[test]
fn the_json_tells_each_sequence_once_and_the_text_counts_the_quiet_scenes() {
    let part = "part Rows {\n  group {\n    Glyph(1)\n    Caption(7)\n  }\n  group {\n    Glyph(2)\n    Caption(7)\n  }\n  group {\n    Glyph(3)\n    Caption(7)\n  }\n}\n";
    let scene = |name: &str| {
        format!("import \"atoms.plm\"\nscene {name} {{\n  surface {{ size: 1, 1 }}\n  include \"rows.plm\"\n}}\n")
    };
    let (first, second) = (scene("First"), scene("Second"));
    let files = [
        ("first.plm", first.as_str()),
        ("second.plm", &second),
        ("quiet.plm", "scene Quiet {\n  surface { size: 1, 1 }\n}\n"),
        ("tests/t.plm", "scene T {\n  surface { size: 1, 1 }\n}\n"),
        ("rows.plm", part),
        ("atoms.plm", ATOMS),
    ];
    let project = Project::new("once", &files);
    let map = project.map();
    assert!(map.contains("assembled pieces: absent (1 sequence in 3 places)"), "{map}");
    let block = from(&map, "assembled pieces, pages and finishing");
    let block = block.split("step 3: ").next().unwrap();
    assert!(block.contains("scene First (first.plm): assembled pieces absent"), "{map}");
    assert!(!block.contains("scene Quiet"), "{map}");
    assert!(!block.contains("scene T "), "{map}");
    assert!(block.contains("  1 other scene: no piece to assemble, no page to move"), "{map}");
    assert!(block.contains("  1 test, example or prototype: not told, see the JSON"), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    let later = from(&json, "\"later\":{\"assemblies\"");
    let project_wide = later.split(",\"scenes\":").next().unwrap();
    assert_eq!(project_wide.matches("\"calls\":").count(), 1, "{json}");
    assert!(later.contains("\"name\":\"Quiet\""), "{json}");

    // No scene apart from the one told: no line counts zero.
    let project = Project::new("no-other-scene", &[("app.plm", &first), ("rows.plm", part), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(!map.contains("other scene"), "{map}");
    assert!(!map.contains("not told, see the JSON"), "{map}");
}

#[test]
fn a_scene_tells_five_entries_and_how_many_more() {
    let mut atoms = String::from("library Atoms {\n");
    let mut scene = String::from("import \"atoms.plm\"\nscene App {\n  surface { size: 1, 1 }\n");
    for pair in 0..7 {
        writeln!(
            atoms,
            "  component A{pair}() {{ box {{ size: 1, 1 }} }}\n  component B{pair}() {{ box {{ size: 2, 2 }} }}"
        )
        .unwrap();
        for _ in 0..3 {
            writeln!(scene, "  group {{\n    A{pair}()\n    B{pair}()\n  }}").unwrap();
        }
    }
    atoms.push_str("}\n");
    scene.push_str("}\n");
    let map = Project::new("five", &[("app.plm", &scene), ("atoms.plm", &atoms)]).map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("  5. "), "{map}");
    assert!(!step.contains("  6. A"), "{map}");
    assert!(step.contains("    and 2 more"), "{map}");

    let paged: String = (0..7).fold(String::from("  pages view {\n"), |mut all, one| {
        writeln!(all, "    page p{one} \"P\" {{\n      box {{ size: 1, 1 }}\n    }}").unwrap();
        all
    });
    let project = Project::new("five-pages", &[("app.plm", &long(&format!("{paged}  }}\n"), 1001))]);
    let map = project.map();
    assert!(from(&map, "step 4: ").contains(" and 2 more"), "{map}");
}

/// The whole instruction: from its title to its end criterion.
fn instruction(map: &str, title: &str) -> String {
    let mut found = String::new();
    for line in from(map, title).lines() {
        writeln!(found, "{line}").unwrap();
        if line.starts_with("this step is done") {
            break;
        }
    }
    found
}

#[test]
fn the_assembly_instruction_reads_whole() {
    let atoms = "library Atoms {\n  component Glyph(n: number = 0) {\n    size: 20, 20\n    box { from: 0, 0; size: n, 20 }\n  }\n  component Caption(n: number = 0) {\n    size: 20, 20\n    box { from: 0, 0; size: 20, n }\n  }\n}\n";
    let row = |number: usize, height: usize| {
        format!("    group {{\n      move: 0, {height}\n      Glyph({number})\n      Caption(7)\n    }}\n")
    };
    let scene = format!(
        "import \"lib/atoms.plm\"\nscene App {{\n  surface {{ size: 300, 300 }}\n{}{}  include \"rows.plm\"\n}}\n",
        row(1, 0),
        row(2, 30)
    );
    let part = format!("part Rows {{\n{}}}\n", row(5, 60));
    let project = Project::new("whole-assembly", &[("app.plm", &scene), ("rows.plm", &part), ("lib/atoms.plm", atoms)]);
    let map = project.map();
    assert_eq!(instruction(&map, "step 3: "), include_str!("fixtures/instructions/step3.txt"), "{map}");
}

#[test]
fn the_page_instruction_reads_whole() {
    let project = Project::new("whole-page", &[("app.plm", &pages(1001, SECOND_PAGE))]);
    let map = project.map();
    assert_eq!(instruction(&map, "step 4: "), include_str!("fixtures/instructions/step4.txt"), "{map}");
}

#[test]
fn the_finishing_instruction_reads_whole() {
    let mut scene =
        String::from("scene App {\n  surface { size: 300, 100 }\n  spring quick = 170, 20\n  fact there = false\n");
    for number in 0..3 {
        writeln!(
            scene,
            "  prop fade{number} = 0 ~quick\n  follow fade{number} = if(there, 1, 0)\n  on change there while not there {{ fade{number}: 0 ~0ms }}\n  box {{ from: {}, 0; size: {}, 20; opacity: fade{number} }}",
            number * 30,
            20 + number
        )
        .unwrap();
    }
    scene.push_str("}\n");
    let project = Project::new("whole-finishing", &[("app.plm", &scene)]);
    let map = project.map();
    assert_eq!(instruction(&map, "step 5: "), include_str!("fixtures/instructions/step5.txt"), "{map}");
}

const HIDDEN_DRAWINGS: &str = "scene App {\n  surface { size: 100, 100 }\n  include \"made.plm\"\n  box { at: 0, 200; size: 33, 33; corner: 3 }\n  box { at: 50, 200; size: 33, 33; corner: 3 }\n}\n";

#[test]
fn drawings_to_check_are_named_instead_of_nothing_alone() {
    let made = "// generated, do not edit\npart Made {\n  box { at: 90, 200; size: 33, 33; corner: 3 }\n}\n";
    let project = Project::new("drawings-blocked", &[("app.plm", HIDDEN_DRAWINGS), ("made.plm", made)]);
    let map = project.map();
    assert!(map.contains("nothing to propose until generic components, `to check`, is checked"), "{map}");
    assert!(map.contains("  to check first: "), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("\"to_check_first\":\"generic components\""), "{json}");

    let scene = "scene App {\n  surface { size: 100, 100 }\n  box { size: 33, 33 }\n}\n";
    let project = Project::new("drawings-judged", &[("app.plm", scene)]);
    let map = project.map();
    assert!(!map.contains("nothing to propose until "), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("\"to_check_first\":null"), "{json}");
}

#[test]
fn values_to_check_are_named_before_drawings_to_check() {
    let scene = "scene App {\n  surface { size: 100, 100 }\n  include \"gone.plm\"\n}\n";
    let project = Project::new("values-blocked", &[("app.plm", scene)]);
    let map = project.map();
    assert!(map.contains("generic components: to check"), "{map}");
    assert!(map.contains("nothing to propose until values, `to check`, is checked"), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("\"to_check_first\":\"values\""), "{json}");
}

/// Three copies of a box, each in its group, `paint` giving what each one writes beside its
/// measures. A generated copy of another box leaves the scene to check, so that the project's
/// drawings are not and the finishing step is reached.
fn boxes(name: &str, paint: impl Fn(usize) -> String) -> Project {
    let mut scene = String::from("scene App {\n  surface { size: 100, 100 }\n  include \"made.plm\"\n");
    for number in 0..3 {
        let paint = paint(number);
        writeln!(scene, "  group {{\n    box {{ at: 0, 0; size: 456, 64; corner: 16{paint} }}\n  }}").unwrap();
    }
    scene
        .push_str("  box { at: 0, 200; size: 33, 33; corner: 3 }\n  box { at: 50, 200; size: 33, 33; corner: 3 }\n}\n");
    let made = "// generated, do not edit\npart Made {\n  box { at: 90, 200; size: 33, 33; corner: 3 }\n}\n";
    Project::new(name, &[("app.plm", &scene), ("made.plm", made), ("other.plm", "scene Other { }\n")])
}

fn painted(number: usize) -> String {
    format!("; fill: #00000{number}")
}

#[test]
fn what_is_not_compared_in_an_animation_is_not_said_to_vary_nothing() {
    let mut scene = String::from("scene App {\n  surface { size: 300, 100 }\n  spring quick = 170, 20\n");
    for number in 0..3 {
        writeln!(
            scene,
            "  prop fade{number} = 0 ~quick\n  follow fade{number} = 1\n  on change go {{ fade{number}: 0 ~0ms }}\n  box {{ from: {}, 0; size: {}, 20; opacity: fade{number} }}",
            number * 30,
            20 + number
        )
        .unwrap();
    }
    scene.push_str("}\n");
    let map = Project::new("not-compared", &[("app.plm", &scene)]).map();
    let step = from(&map, "step 5: ");
    assert!(step.contains("varies: not compared: read the places"), "{map}");
    assert!(!step.contains("varies: nothing"), "{map}");

    assert!(!step.contains("not compared further"), "{map}");

    let map = boxes("identical-drawings", |_| String::new()).map();
    assert!(from(&map, "step 5: ").contains("varies: nothing"), "{map}");
}

#[test]
fn an_animation_that_reads_a_state_is_not_compared_further() {
    let head = "scene App {\n  surface { size: 100, 100 }\n  fact there = 0\n";
    let map = Project::new("state-read", &[("app.plm", &format!("{head}{}}}\n", moving(3)))]).map();
    let step = from(&map, "step 5: ");
    assert!(
        step.contains("varies: the state `there`, passed by the caller; not compared further: read the places"),
        "{map}"
    );

    let drawn = boxes("state-drawings", |_| "; show: there".to_owned());
    let scene = fs::read_to_string(drawn.0.join("app.plm")).unwrap();
    fs::write(drawn.0.join("app.plm"), scene.replace("scene App {\n", "scene App {\n  fact there = 0\n")).unwrap();
    let map = drawn.map();
    let step = from(&map, "step 5: ");
    assert!(step.contains("the state `there`"), "{map}");
    assert!(!step.contains("not compared further"), "{map}");
}

#[test]
fn finishing_tells_five_entries_and_how_many_more() {
    let mut scene = String::from("scene App {\n  surface { size: 100, 100 }\n  fact there = 0\n");
    for spring in 0..7 {
        writeln!(scene, "  spring s{spring} = 170, {}", 20 + spring).unwrap();
        for copy in 0..3 {
            let name = format!("v{spring}_{copy}");
            writeln!(
                scene,
                "  prop {name} = 0 ~s{spring}\n  follow {name} = if(there, 1, 0)\n  on change there while not there {{ {name}: 0 ~0ms }}"
            )
            .unwrap();
        }
    }
    scene.push_str("}\n");
    let map = Project::new("five-finishing", &[("app.plm", &scene)]).map();
    let step = from(&map, "step 5: ");
    assert!(step.contains("  5. "), "{map}");
    assert!(!step.contains("  6. animation"), "{map}");
    assert!(step.contains("    and 2 more"), "{map}");
}

/// The scene of `an_original_is_called_from_its_own_file`, with a second sequence to write when
/// `written` is set.
fn original_project(name: &str, written: bool) -> Project {
    let atoms = ATOMS.replace(
        "library Atoms {\n",
        "library Atoms {\n  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n  component Holder() {\n    Pair()\n  }\n  component Dot() { box { size: 1, 1 } }\n  component Bar() { box { size: 2, 1 } }\n",
    );
    let mut scene = triples("import \"atoms.plm\"\nscene App {\n  surface { size: 1, 1 }\n");
    if written {
        for _ in 0..3 {
            scene.push_str("  group {\n    Dot()\n    Bar()\n  }\n");
        }
    }
    scene.push_str("  Pair()\n}\n");
    Project::new(name, &[("app.plm", &scene), ("atoms.plm", &atoms)])
}

#[test]
fn mixed_gestures_say_which_entries_each_list_is_for() {
    let map = original_project("mixed", true).map();
    let step = from(&map, "gestures, in order");
    assert!(step.contains("to write a component (scene App: "), "{map}");
    assert!(step.contains("to call `Pair` (scene App: "), "{map}");

    let map = original_project("unmixed", false).map();
    let step = from(&map, "gestures, in order");
    assert!(!step.contains("to call `Pair` ("), "{map}");
    assert!(!step.contains("to write a component ("), "{map}");
}

#[test]
fn a_stage_with_nothing_to_propose_gives_way_to_the_next() {
    let kit = "import \"atoms.plm\"\nimport \"places.plm\"\nlibrary Kit {\n  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n  component Holder() {\n    Pair()\n  }\n}\n";
    let mut places = String::from("import \"atoms.plm\"\nlibrary Places {\n");
    for number in 0..3 {
        writeln!(
            places,
            "  component Row{number}() {{\n    group {{\n      Glyph({number})\n      Caption(7)\n    }}\n  }}"
        )
        .unwrap();
    }
    places.push_str("}\n");
    let head = "import \"atoms.plm\"\nimport \"places.plm\"\nimport \"kit.plm\"\nscene App {\n  Pair()\n  Row0()\n  Row1()\n  Row2()\n";
    let scene = pages(1001, SECOND_PAGE).replacen("scene App {\n", head, 1);
    let files = [("app.plm", scene.as_str()), ("atoms.plm", ATOMS), ("kit.plm", kit), ("places.plm", &places)];
    let project = Project::new("left-then-pages", &files);
    let map = project.map();
    assert!(!map.contains("step 3: "), "{map}");
    let step = from(&map, "step 4: ");
    assert!(step.contains("left as it is: `Pair` (kit.plm)"), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("\"step\":{\"step\":4,"), "{json}");
    assert!(from(&json, "\"step\":{\"step\":4,").contains("\"left\":[\"`Pair` (kit.plm)"), "{json}");

    // One sequence can be proposed: step 3 stays.
    let atoms = ATOMS.replace(
        "library Atoms {\n",
        "library Atoms {\n  component Dot() { box { size: 1, 1 } }\n  component Bar() { box { size: 2, 1 } }\n",
    );
    let written = "  group {\n    Dot()\n    Bar()\n  }\n".repeat(3);
    let scene = scene.replacen("  Row2()\n", &format!("  Row2()\n{written}"), 1);
    let files = [("app.plm", scene.as_str()), ("atoms.plm", &atoms), ("kit.plm", kit), ("places.plm", &places)];
    let map = Project::new("one-still-possible", &files).map();
    assert!(from(&map, "step 3: ").contains("Dot + Bar"), "{map}");
    assert!(!map.contains("step 4: "), "{map}");
}

#[test]
fn pages_with_nothing_to_cut_give_way_to_finishing() {
    // Two pages that open and close on the same lines: each holds the other, neither can be cut.
    let nested = "    page one \"One\" { box { size: 1, 1 } page two \"Two\" { box { size: 2, 2 } } }\n";
    let head = "scene App {\n  fact there = 0\n";
    let scene = |written: &str| {
        let found = pages(1001, "").replace("    page one \"One\" {\n      box { size: 1, 1 }\n    }\n", written);
        found.replace("scene App {\n", &format!("{head}{}", moving(3)))
    };
    let map = Project::new("nothing-to-cut", &[("app.plm", &scene(nested))]).map();
    assert!(map.contains("pages and scenes: absent"), "{map}");
    assert!(!map.contains("step 4: "), "{map}");
    assert!(map.contains("step 5: "), "{map}");

    let apart = format!("    page one \"One\" {{\n      box {{ size: 1, 1 }}\n    }}\n{SECOND_PAGE}");
    let map = Project::new("something-to-cut", &[("app.plm", &scene(&apart))]).map();
    assert!(map.contains("step 4: "), "{map}");
    assert!(!map.contains("step 5: "), "{map}");
}

#[test]
fn import_lines_are_only_spoken_of_when_one_is_given() {
    let project = Project::new("no-import-line", &[("app.plm", &rows(3, "")), ("atoms.plm", ATOMS)]);
    let map = project.map();
    assert!(!from(&map, "step 3: ").contains("`import` lines given above"), "{map}");

    let map = boxes("no-import-line-five", painted).map();
    let step = from(&map, "step 5: ");
    assert!(!step.contains("`import` lines given above"), "{map}");
    assert!(step.contains("replace one place by a call"), "{map}");

    let part = "part Rows {\n  group {\n    Glyph(5)\n    Caption(7)\n  }\n}\n";
    let scene = rows(2, "").replace("scene App {\n", "scene App {\n  include \"rows.plm\"\n");
    let map = Project::new("import-line", &[("app.plm", &scene), ("rows.plm", part), ("atoms.plm", ATOMS)]).map();
    assert!(from(&map, "step 3: ").contains("`import` lines given above"), "{map}");
}

#[test]
fn a_test_folder_or_file_never_holds_the_component() {
    let part = |name: &str, count: usize| {
        let mut found = format!("part {name} {{\n");
        for number in 0..count {
            writeln!(found, "  group {{\n    Glyph({number})\n    Caption(7)\n  }}").unwrap();
        }
        found.push_str("}\n");
        found
    };
    let head = "import \"atoms.plm\"\nscene App {\n  surface { size: 1, 1 }\n";
    let one = format!("{head}  include \"tests/rows.plm\"\n}}\n");
    let files = [("app.plm", one.as_str()), ("tests/rows.plm", &part("Rows", 3)), ("atoms.plm", ATOMS)];
    let map = Project::new("one-test-file", &files).map();
    assert!(map.contains("left as it is: Glyph + Caption"), "{map}");
    assert!(!map.contains("destination: tests/"), "{map}");

    let two = format!("{head}  include \"tests/a.plm\"\n  include \"tests/b.plm\"\n}}\n");
    let files = [
        ("app.plm", two.as_str()),
        ("tests/a.plm", &part("A", 2)),
        ("tests/b.plm", &part("B", 1)),
        ("atoms.plm", ATOMS),
    ];
    let map = Project::new("two-test-files", &files).map();
    assert!(map.contains("left as it is: Glyph + Caption"), "{map}");
    assert!(!map.contains("destination: tests/"), "{map}");
}

#[test]
fn what_is_left_on_purpose_ends_a_step() {
    let ending = "or is left with its reason noted";
    let map = Project::new("end-three", &[("app.plm", &rows(3, "")), ("atoms.plm", ATOMS)]).map();
    assert!(instruction(&map, "step 3: ").contains(ending), "{map}");
    let map = boxes("end-five", painted).map();
    assert!(instruction(&map, "step 5: ").contains(ending), "{map}");
    let map = Project::new("end-four", &[("app.plm", &pages(1001, SECOND_PAGE))]).map();
    assert!(!instruction(&map, "step 4: ").contains(ending), "{map}");
}

#[test]
fn a_new_library_keeps_the_surname_of_an_import() {
    let part = "part Rows {\n  group {\n    atoms.Glyph(5)\n    atoms.Caption(7)\n  }\n}\n";
    let mut scene = String::from("import \"lib/atoms.plm\" as atoms\nscene App {\n  include \"rows.plm\"\n");
    for number in 0..2 {
        writeln!(scene, "  group {{\n    atoms.Glyph({number})\n    atoms.Caption(7)\n  }}").unwrap();
    }
    scene.push_str("}\n");
    let map = Project::new("surname", &[("app.plm", &scene), ("rows.plm", part), ("lib/atoms.plm", ATOMS)]).map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("in widgets.plm, write: import \"lib/atoms.plm\" as atoms"), "{map}");
}

#[test]
fn the_page_step_says_how_a_surnamed_import_is_read_in_the_part() {
    let said = "a component imported `as name` is called `name.Component` there too";
    let scene = format!("import \"atoms.plm\" as k\n{}", pages(1001, SECOND_PAGE));
    let map = Project::new("page-surname", &[("app.plm", &scene), ("atoms.plm", ATOMS)]).map();
    assert!(from(&map, "step 4: ").contains(said), "{map}");

    let map = long_part("part-surname", "import \"atoms.plm\" as k\n").map();
    assert!(from(&map, "step 4: ").contains("in long.plm, where the block was"), "{map}");
    assert!(from(&map, "step 4: ").contains(said), "{map}");
    let map = long_part("part-no-surname", "import \"atoms.plm\"\n").map();
    assert!(!from(&map, "step 4: ").contains(said), "{map}");

    let scene = format!("import \"atoms.plm\"\n{}", pages(1001, SECOND_PAGE));
    let map = Project::new("page-no-surname", &[("app.plm", &scene), ("atoms.plm", ATOMS)]).map();
    assert!(!from(&map, "step 4: ").contains(said), "{map}");
}

/// `ATOMS` with `Pair` declared as `pair`, and a second caller so that it is shared.
fn paired(name: &str, pair: &str, scene: &str) -> Project {
    let atoms = ATOMS
        .replace("library Atoms {\n", &format!("library Atoms {{\n{pair}  component Holder() {{\n    Pair()\n  }}\n"));
    let scene = scene.replacen("  surface { size: 100, 100 }\n", "  surface { size: 100, 100 }\n  Pair()\n", 1);
    Project::new(name, &[("app.plm", &scene), ("atoms.plm", &atoms)])
}

/// The step 3 of `paired` with the rows of `ATOMS`.
fn paired_step(name: &str, pair: &str) -> String {
    let map = paired(name, pair, &rows(3, "")).map();
    from(&map, "step 3: ").to_owned()
}

#[test]
fn a_component_that_writes_more_than_the_sequence_is_not_its_original() {
    for (name, more) in [
        ("more-shape", "    box { size: 1, 1 }\n"),
        ("more-call", "    group { Glyph(1) }\n"),
        ("more-rule", "    prop seen = 0\n"),
    ] {
        let pair = format!("  component Pair(n: number = 0) {{\n    Glyph(n)\n    Caption(7)\n{more}  }}\n");
        let step = paired_step(name, &pair);
        assert!(step.contains("Glyph + Caption: 4 places"), "{name}: {step}");
        assert!(!step.contains("call `Pair`"), "{name}: {step}");
        assert!(step.contains("write the component in the destination"), "{name}: {step}");
    }
    let filled = "  component Pair(n: number = 0) {\n    row {\n      fill: #111\n      Glyph(n)\n      Caption(7)\n    }\n  }\n";
    let step = paired_step("more-fill", filled);
    assert!(!step.contains("call `Pair`"), "{step}");
}

#[test]
fn a_component_that_writes_all_that_varies_hard_is_not_the_original() {
    let step = paired_step("hard", "  component Pair() {\n    Glyph(0)\n    Caption(7)\n  }\n");
    assert!(step.contains("Glyph + Caption: 4 places"), "{step}");
    assert!(!step.contains("call `Pair`"), "{step}");
}

#[test]
fn a_component_with_a_part_of_the_parameters_is_near_and_names_its_own_values() {
    let pair = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n";
    let mut scene = rows(3, "");
    for number in 0..3 {
        scene = scene.replacen(
            &format!("Glyph({number})\n    Caption(7)"),
            &format!("Glyph({number})\n    Caption({number})"),
            1,
        );
    }
    let map = paired("lacks", pair, &scene).map();
    let step = from(&map, "step 3: ");
    assert!(step.contains("Glyph + Caption: 4 places"), "{map}");
    assert!(!step.contains("call `Pair`"), "{map}");
    let note = "note: `Pair` writes only this sequence, with its own values for: Caption argument 1; if";
    assert!(step.contains(note), "{map}");
}

#[test]
fn an_original_that_is_parameterized_is_called() {
    let exact = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n";
    let wrapped = "  component Pair(n: number = 0) {\n    size: 10, 10\n    let twice = n * 2\n    row {\n      gap: 2\n      Glyph(twice)\n      Caption(7)\n    }\n  }\n";
    for (name, pair) in [("exact", exact), ("wrapped", wrapped)] {
        let step = paired_step(name, pair);
        assert!(step.contains("call `Pair`"), "{name}: {step}");
        assert!(step.contains("Glyph + Caption: 3 places"), "{name}: {step}");
        assert!(!step.contains("writes only this sequence"), "{name}: {step}");
    }
}

#[test]
fn a_cut_library_does_not_read_the_surnames_of_the_scene() {
    let said = "a component imported `as name` is called";
    let library = pages(1002, SECOND_PAGE)
        .replace("scene App {\n  surface { size: 100, 100 }\n", "library Big {\n component Long() {\n")
        + "}\n";
    let scene =
        "import \"atoms.plm\" as k\nimport \"big.plm\"\nscene App {\n  surface { size: 100, 100 }\n  Long()\n}\n";
    let files = [("app.plm", scene), ("big.plm", &library), ("atoms.plm", ATOMS)];
    let map = Project::new("cut-library", &files).map();
    let step = from(&map, "step 4: ");
    assert!(step.contains("in big.plm, where the block was"), "{map}");
    assert!(!step.contains(said), "{map}");
}

#[test]
fn a_long_file_with_nothing_to_cut_leaves_the_next_one() {
    // Two pages that open and close on the same lines: each holds the other, neither can be cut.
    let nested = "    page one \"One\" { box { size: 1, 1 } page two \"Two\" { box { size: 2, 2 } } }\n";
    let first = pages(1100, "").replace("    page one \"One\" {\n      box { size: 1, 1 }\n    }\n", nested);
    let first = first.replacen("scene App {\n", "scene App {\n  include \"long.plm\"\n", 1);
    let second = pages(1002, SECOND_PAGE).replace("scene App {\n  surface { size: 100, 100 }\n", "part Long {\n");
    let map = Project::new("next-long", &[("app.plm", &first), ("long.plm", &second)]).map();
    assert!(from(&map, "step 4: ").contains("in long.plm, where the block was"), "{map}");
}

/// `count` rows `Glyph(i)`, then `after` as written.
fn rows_then(count: usize, after: &str) -> String {
    rows(count, "").replace("    Caption(7)\n", &format!("    {after}\n"))
}

#[test]
fn a_component_with_another_fixed_value_is_not_the_original() {
    let pair = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(9)\n  }\n";
    let step = paired_step("other-fixed", pair);
    assert!(step.contains("Glyph + Caption: 4 places"), "{step}");
    assert!(!step.contains("call `Pair`"), "{step}");
}

#[test]
fn an_argument_that_only_one_side_writes_is_not_covered() {
    for (name, caption, after) in
        [("component-only", "Caption(7, 1)", "Caption(7)"), ("place-only", "Caption(7)", "Caption(7, 1)")]
    {
        let pair = format!("  component Pair(n: number = 0) {{\n    Glyph(n)\n    {caption}\n  }}\n");
        let map = paired(name, &pair, &rows_then(3, after)).map();
        let step = from(&map, "step 3: ");
        assert!(step.contains("Glyph + Caption: 4 places"), "{name}: {map}");
        assert!(!step.contains("call `Pair`"), "{name}: {map}");
    }
}

#[test]
fn a_component_that_covers_every_argument_is_the_original() {
    for (name, pair) in [
        ("covered", "  component Pair(n: number = 0, m: number = 7) {\n    Glyph(n)\n    Caption(m)\n  }\n"),
        ("alike", "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n"),
    ] {
        let step = paired_step(name, pair);
        assert!(step.contains("call `Pair`"), "{name}: {step}");
        assert!(step.contains("Glyph + Caption: 3 places"), "{name}: {step}");
        assert!(!step.contains("writes only this sequence"), "{name}: {step}");
    }
}

#[test]
fn a_near_component_is_a_place_and_the_doubt_is_said() {
    let pair = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(9)\n  }\n";
    let project = paired("near", pair, &rows(3, ""));
    let map = project.map();
    let step = from(&map, "step 3: ");
    let note = "note: `Pair` writes only this sequence, with its own values for: Caption argument 1; if it plays the same role, give it these parameters (present value as default) and call it instead of writing another";
    assert!(step.contains(note), "{map}");
    assert!(step.contains("write the component in the destination"), "{map}");
    let json = text(&project.run(&["--structure", "--format", "json"]).stdout);
    assert!(json.contains("`Pair` writes only this sequence"), "{json}");

    // Six arguments of its own: five are cited.
    let many = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(9, 1, 2, 3, 4, 5)\n  }\n";
    let step = paired_step("near-many", many);
    assert!(step.contains("Caption argument 5; and 1 more; if it plays"), "{step}");
    let note = step.lines().find(|line| line.contains("writes only this sequence"));
    assert!(note.is_some_and(|note| !note.contains("argument 6")), "{step}");

    // Nothing that varies depends on a parameter: no doubt to say.
    let step = paired_step("near-hard", "  component Pair() {\n    Glyph(0)\n    Caption(9)\n  }\n");
    assert!(!step.contains("writes only this sequence"), "{step}");
}

#[test]
fn the_body_of_the_component_does_not_tell_a_shorter_sequence() {
    let dot = "  component Dot() { box { size: 1, 1 } }\n";
    let scene = rows_then(3, "Caption(7)\n    Dot()");
    for (name, caption) in [("trio-original", "Caption(7)"), ("trio-near", "Caption(9)")] {
        let pair = format!("{dot}  component Pair(n: number = 0) {{\n    Glyph(n)\n    {caption}\n    Dot()\n  }}\n");
        let map = paired(name, &pair, &scene).map();
        let step = from(&map, "step 3: ");
        assert!(step.contains("Glyph + Caption + Dot: "), "{name}: {map}");
        assert!(!step.contains("Glyph + Caption: "), "{name}: {map}");
    }
}

#[test]
fn a_component_that_writes_the_same_hard_values_everywhere_is_the_original() {
    let pair = "  component Pair() {\n    Glyph(1)\n    Caption(7)\n  }\n";
    let scene = rows(3, "").replace("Glyph(0)", "Glyph(1)").replace("Glyph(2)", "Glyph(1)");
    let map = paired("hard-alike", pair, &scene).map();
    assert!(from(&map, "step 3: ").contains("call `Pair`"), "{map}");
}

/// A component that writes three calls, shared, in a scene with two places of them, then `after`.
fn trio(name: &str, after: &str) -> Project {
    let pair = "  component Dot() { box { size: 1, 1 } }\n  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n    Dot()\n  }\n";
    let scene = rows_then(2, "Caption(7)\n    Dot()").replace("  }\n}\n", &format!("  }}\n{after}}}\n"));
    paired(name, pair, &scene)
}

#[test]
fn an_original_left_for_lack_of_places_still_holds_its_parts() {
    let map = trio("few-places", "").map();
    assert!(!map.contains("Glyph + Caption"), "{map}");
    assert!(!map.contains("Caption + Dot"), "{map}");

    // Three places outside the original: the part comes out.
    let map = trio("few-places-part", "  group {\n    Glyph(5)\n    Caption(7)\n  }\n").map();
    assert!(map.contains("Glyph + Caption: 4 places"), "{map}");
    assert!(!map.contains("Caption + Dot"), "{map}");
}

#[test]
fn the_json_carries_the_near_component_of_a_sequence() {
    let pair = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(9)\n  }\n";
    // A colour written several times: the values come first and step 3 is not given.
    let scene = rows(3, "").replacen(
        "  group {",
        "  box { fill: #123456 }\n  box { fill: #123456 }\n  box { fill: #123456 }\n  group {",
        1,
    );
    let output = paired("json-near", pair, &scene).run(&["--structure", "--format", "json"]);
    let json = text(&output.stdout);
    assert!(json.contains("\"step\":null"), "{json}");
    assert!(json.contains("\"near\":{\"name\":\"Pair\",\"own_values\":[\"Caption argument 1\"]}"), "{json}");

    let exact = "  component Pair(n: number = 0) {\n    Glyph(n)\n    Caption(7)\n  }\n";
    let output = paired("json-exact", exact, &rows(3, "")).run(&["--structure", "--format", "json"]);
    let json = text(&output.stdout);
    assert!(json.contains("\"original\":\"Pair\",\"near\":null"), "{json}");
}

#[test]
fn a_parameter_read_in_a_text_counts_as_read() {
    let mut scene = rows(3, "");
    for number in 0..3 {
        scene = scene.replacen(
            &format!("Glyph({number})\n    Caption(7)"),
            &format!("Glyph({number})\n    Caption(\"row {number}\")"),
            1,
        );
    }
    for (name, body, is_called) in [
        ("text-argument", "Glyph(n)\n    Caption(\"{title}\")", true),
        ("text-let", "let label = \"{title}\"\n    Glyph(n)\n    Caption(label)", true),
        ("text-other", "Glyph(n)\n    Caption(\"{other}\")", false),
        ("text-let-other", "let label = \"{other}\"\n    Glyph(n)\n    Caption(label)", false),
    ] {
        let pair = format!("  component Pair(n: number = 0, title: text = \"a\") {{\n    {body}\n  }}\n");
        let map = paired(name, &pair, &scene).map();
        assert_eq!(map.contains("call `Pair`"), is_called, "{name}: {map}");
    }
}
