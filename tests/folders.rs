//! `--structure`: what it says of the folders and their names.

mod common;

use common::text;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// What `--structure` says of the folders of a project made of `files`, as text then as JSON.
fn folders(name: &str, files: &[(&str, &str)]) -> (Vec<String>, String) {
    let root = Project::new(name, files);
    let said = root.structure(&[]);
    let from = said.lines().position(|line| line.starts_with("folders: ")).unwrap_or_else(|| panic!("{said}"));
    let block = said.lines().skip(from);
    let block = block.enumerate().take_while(|(at, line)| *at == 0 || line.starts_with("  "));
    let json = root.structure(&["--format", "json"]);
    let (_, json) = json.rsplit_once("\"folders\":").unwrap_or_else(|| panic!("{json}"));
    (block.map(|(_, line)| line.to_owned()).collect(), json.trim_end().trim_end_matches('}').to_owned())
}

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-folders-{name}-{}", std::process::id()));
        for (path, content) in files {
            let file = root.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        Self(root)
    }

    fn structure(&self, options: &[&str]) -> String {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"));
        let output = command.arg("--structure").args(options).arg(&self.0).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        text(&output.stdout)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NOTHING: &str = "folders: nothing to say of their names and of what they hold";

/// One line for each of `words`, between `before` and `after`.
fn lines(words: &[&str], before: &str, after: &str) -> String {
    let each: Vec<String> = words.iter().map(|word| format!("{before}{word}{after}\n")).collect();
    each.concat()
}

/// A scene that imports each of `files` and calls each of `names`.
fn scene(files: &[&str], names: &[&str]) -> String {
    let imports = lines(files, "import \"", "\"");
    let calls = lines(names, "  ", "()");
    format!("{imports}scene S {{\n{calls}}}\n")
}

/// A component that calls each of `names`, written in files it imports.
fn component(name: &str, files: &[&str], names: &[&str]) -> String {
    let imports = lines(files, "import \"", "\"");
    let calls = lines(names, "  ", "()");
    format!("{imports}component {name}() {{\n{calls}  box {{ width: 1 }}\n}}\n")
}

#[test]
fn regular_projects_are_not_blamed() {
    let button = component("Button", &[], &[]);
    let pascal = scene(&["src/Page/Home.plm", "src/Page/Sound.plm"], &["Home", "Sound"]);
    let home = component("Home", &["../Component/Button.plm"], &["Button"]);
    let sound = component("Sound", &["../Component/Button.plm"], &["Button"]);
    let (said, json) = folders(
        "pascal",
        &[
            ("menu.plm", &pascal),
            ("src/Page/Home.plm", &home),
            ("src/Page/Sound.plm", &sound),
            ("src/Component/Button.plm", &button),
            ("src/Core/WriteQueue.luau", "return {}\n"),
            ("README.md", ""),
        ],
    );
    assert_eq!(said, [NOTHING]);
    assert_eq!(json, "{\"faults\":[],\"notes\":[]");

    let lower = scene(&["pages/home.plm", "pages/sound_card.plm"], &["Home", "Sound"]);
    let home = component("Home", &["../components/button.plm"], &["Button"]);
    let sound = component("Sound", &["../components/button.plm"], &["Button"]);
    let (said, _) = folders(
        "lower",
        &[
            ("menu.plm", &lower),
            ("pages/home.plm", &home),
            ("pages/sound_card.plm", &sound),
            ("components/button.plm", &button),
            ("lang/fr.luau", "return {}\n"),
            ("lang/pt_br.luau", "return {}\n"),
        ],
    );
    assert_eq!(said, [NOTHING]);
}

#[test]
fn neighbours_written_in_several_ways_are_a_fault() {
    let one = "component A() { box { width: 1 } }\n";
    let (said, json) = folders(
        "mixed",
        &[
            ("addons/news-weather/a.plm", one),
            ("addons/prism-light/a.plm", one),
            ("addons/clock/a.plm", one),
            ("addons/_template_drawer/a.plm", one),
            ("addons/no-scene_here/a.txt", ""),
            ("addons/SomeText/a.txt", ""),
            ("logic/Sound.luau", "return {}\n"),
            ("logic/wifi.luau", "return {}\n"),
            ("tests/Unit/A.luau", "return {}\n"),
            ("tests/lib/a.luau", "return {}\n"),
        ],
    );
    assert_eq!(said[0], "folders: 2 faults, 0 notes");
    assert_eq!(
        said[1],
        "  fault: `addons/`: its folders are written in 2 ways: 2 with hyphens (news-weather, prism-light), 1 with \
         underscores (_template_drawer). Fix: choose one way for all of them"
    );
    assert_eq!(
        said[2],
        "  fault: `logic/`: its `.luau` files are written in 2 ways: 1 in lowercase (wifi.luau), 1 in PascalCase \
         (Sound.luau). Fix: choose one way for all of them"
    );
    assert!(said[3].starts_with("  reference: same-case-names ("), "{said:?}");
    assert_eq!(said.len(), 4);
    assert!(json.contains("{\"kind\":\"mixed-writing\",\"folder\":\"logic\",\"siblings\":\"`.luau` files\""), "{json}");
    assert!(json.contains("{\"way\":\"with underscores\",\"names\":[\"_template_drawer\"]}"), "{json}");
}

#[test]
fn names_that_differ_only_by_their_case_are_a_fault() {
    let (said, json) = folders(
        "case",
        &[
            ("assets/Sound/a.png", ""),
            ("assets/sound/a.png", ""),
            ("tests/readme", ""),
            ("tests/README", ""),
            ("Notes/a.md", ""),
            ("other/notes/a.md", ""),
        ],
    );
    assert_eq!(said[0], "folders: 2 faults, 0 notes");
    let ending = "differ only by their case: some file systems keep only one of them. Fix: rename or merge them";
    assert_eq!(said[1], format!("  fault: `assets/`: Sound, sound {ending}"));
    assert_eq!(said[2], format!("  fault: `tests/`: README, readme {ending}"));
    assert!(
        json.contains("{\"kind\":\"same-but-case\",\"folder\":\"assets\",\"names\":[\"Sound\",\"sound\"]}"),
        "{json}"
    );
}

#[test]
fn a_scene_beside_shared_components_is_only_a_note() {
    let shell = scene(&["sound/panel.plm", "card.plm"], &["Panel", "Card"]);
    let (said, json) = folders(
        "roles",
        &[
            ("shell.plm", &shell),
            ("card.plm", &component("Card", &[], &[])),
            ("sound/panel.plm", &component("Panel", &["../card.plm"], &["Card"])),
        ],
    );
    assert_eq!(said[0], "folders: 0 faults, 1 note");
    assert_eq!(
        said[1],
        "  note: `./`: holds 1 scene (S) and 1 component that other folders use (Card): two roles for one name"
    );
    assert!(said[2].starts_with("  reference: one-role-per-folder ("), "{said:?}");
    assert!(
        json.contains("\"kind\":\"several-roles\",\"folder\":\"\",\"scenes\":[\"S\"],\"used_elsewhere\":[\"Card\"]"),
        "{json}"
    );
}

/// Two folders of pieces, each with one component that two other folders use.
#[test]
fn shared_components_kept_among_own_pieces_are_a_note() {
    let own = |shared: &str, first: &str, second: &str| {
        let calls = format!("component {first}() {{ {shared}() }}\ncomponent {second}() {{ {shared}() }}\n");
        format!("component {shared}() {{ box {{ width: 1 }} }}\n{calls}")
    };
    let caller = |name: &str| component(name, &["../bar/bar.plm", "../card/card.plm"], &["Icon", "Badge"]);
    let shell = scene(&["one/one.plm", "two/two.plm", "bar/bar.plm", "card/card.plm"], &["One", "Two"]);
    let (said, json) = folders(
        "scattered",
        &[
            ("shell.plm", &shell),
            ("bar/bar.plm", &own("Icon", "Clock", "Date")),
            ("card/card.plm", &own("Badge", "Title", "Body")),
            ("one/one.plm", &caller("One")),
            ("two/two.plm", &caller("Two")),
        ],
    );
    assert_eq!(said[0], "folders: 0 faults, 1 note");
    assert_eq!(
        said[1],
        "  note: components that several folders use are spread among pieces that serve one place: `bar/` (Icon), \
         `card/` (Badge). One folder for them would say where to look"
    );
    assert!(json.contains("\"kind\":\"scattered\",\"places\":[{\"folder\":\"bar\",\"names\":[\"Icon\"]}"), "{json}");
}

#[test]
fn a_name_that_says_something_else_is_a_note() {
    let shell = scene(&["pages/card.plm", "one/one.plm", "two/two.plm", "widgets/dial.plm"], &["Card", "One", "Two"]);
    let dial = "component Dial() { box { width: 1 } }\ncomponent Pair() { Dial() }\n";
    let (said, json) = folders(
        "misnamed",
        &[
            ("shell.plm", &shell),
            ("pages/card.plm", &component("Card", &[], &[])),
            ("one/one.plm", &component("One", &["../pages/card.plm"], &["Card"])),
            ("two/two.plm", &component("Two", &["../pages/card.plm"], &["Card"])),
            ("widgets/dial.plm", dial),
        ],
    );
    assert_eq!(said[0], "folders: 0 faults, 2 notes");
    assert_eq!(
        said[1],
        "  note: `pages/`: named for pages, but 1 of its 1 pieces are components that several folders use (Card)"
    );
    assert_eq!(said[2], "  note: `widgets/`: named for shared pieces, but no other folder uses its components (Dial)");
    assert!(
        json.contains("\"kind\":\"lending-pages\",\"folder\":\"pages\",\"used_elsewhere\":[\"Card\"],\"pieces\":1"),
        "{json}"
    );
    assert!(json.contains("\"kind\":\"kept-to-itself\",\"folder\":\"widgets\",\"names\":[\"Dial\"]"), "{json}");
}
