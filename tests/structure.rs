//! `--structure`: the map of how a project is built.

mod common;

use common::text;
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
    let mut after =
        map.lines().skip_while(|line| *line != "components, assembled pieces and pages will be judged later");
    assert_eq!(after.nth(1), Some("scene App (app.plm:3)"), "{map}");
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
