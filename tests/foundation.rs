//! `--structure`: its verdict on the foundation of a project, and what it says to aim at.

mod common;

use common::text;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A throwaway project folder, removed when dropped.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-foundation-{name}-{}", std::process::id()));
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

    /// The lines about the foundation, without those that explain the words and give the sources.
    fn foundation(&self) -> Vec<String> {
        let said = self.structure(&[]);
        let from = said.lines().position(|line| line.starts_with("foundation: ")).unwrap_or_else(|| panic!("{said}"));
        let block = said.lines().skip(from).enumerate();
        let block = block.take_while(|(at, line)| *at == 0 || line.starts_with("  ")).map(|(_, line)| line);
        block.filter(|line| !line.starts_with("  (") && !line.starts_with("  reference: ")).map(str::to_owned).collect()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The lines about the foundation of a project made of `files`.
fn foundation(name: &str, files: &[(&str, &str)]) -> Vec<String> {
    Project::new(name, files).foundation()
}

/// One line for each of `words`, between `before` and `after`.
fn lines(words: &[&str], before: &str, after: &str) -> String {
    let each: Vec<String> = words.iter().map(|word| format!("{before}{word}{after}\n")).collect();
    each.concat()
}

/// A scene named `name` that imports each of `files` and calls each of `names`.
fn scene(name: &str, files: &[&str], names: &[&str]) -> String {
    let imports = lines(files, "import \"", "\"");
    let calls = lines(names, "  ", "()");
    format!("{imports}scene {name} {{\n{calls}}}\n")
}

/// A component that calls each of `names`, written in files it imports.
fn component(name: &str, files: &[&str], names: &[&str]) -> String {
    let imports = lines(files, "import \"", "\"");
    let calls = lines(names, "  ", "()");
    format!("{imports}component {name}() {{\n{calls}  box {{ at: 0, 0; size: 1, 1 }}\n}}\n")
}

const UNNAMED: &str = "scene Bar {\n  box { at: 0, 0; size: 2, 2; color: #ff0000 }\n  \
                       box { at: 9, 0; size: 3, 2; color: #ff0000 }\n  \
                       box { at: 0, 9; size: 4, 2; color: #ff0000 }\n}\n";

#[test]
fn a_project_without_names_is_to_rebuild_and_told_its_first_step_only() {
    let said = foundation("unnamed", &[("bar.plm", UNNAMED)]);
    assert_eq!(
        said,
        [
            "foundation: to rebuild (1 main scene: 1 to rebuild, 0 to improve, 0 sound, 0 to check)",
            "  to rebuild: 1 repeated colour on 3 lines, and no colour has a name; 1 scene (Bar); practice named-values",
            "  what to aim at, from the bottom up: a proposal, in the order of generic-to-specific; no folder calls another, so the calls give no order",
            "    values: `bar.plm`",
            "    scenes and their own pieces, where they are: `./`",
            "  first: step 1 below, and nothing else; then run again",
        ]
    );
}

#[test]
fn a_project_that_goes_round_its_names_is_to_improve() {
    let bar = UNNAMED.replace("scene Bar {\n", "scene Bar {\n  let ACCENT = #ff0000\n");
    let said = foundation("passed-over", &[("bar.plm", &bar)]);
    assert_eq!(
        said,
        [
            "foundation: to improve (1 main scene: 0 to rebuild, 1 to improve, 0 sound, 0 to check)",
            "  to improve: 1 repeated colour on 3 lines, beside the names that exist; 1 scene (Bar); practice named-values",
        ]
    );
}

#[test]
fn a_project_with_nothing_to_blame_is_sound() {
    let files = [
        ("menu.plm", scene("Menu", &["Page/Home.plm"], &["Home"])),
        ("Page/Home.plm", component("Home", &["../Component/Button.plm"], &["Button"])),
        ("Component/Button.plm", component("Button", &[], &[])),
    ];
    let said = foundation("sound", &files.each_ref().map(|(path, content)| (*path, content.as_str())));
    assert_eq!(said, ["foundation: sound (1 main scene: 0 to rebuild, 0 to improve, 1 sound, 0 to check)"]);
}

#[test]
fn a_missing_file_leaves_the_verdict_open_and_is_named() {
    let said =
        foundation("missing", &[("bar.plm", "import \"gone.plm\"\nscene Bar {\n  box { at: 0, 0; size: 1, 1 }\n}\n")]);
    assert_eq!(
        said,
        [
            "foundation: to check (1 main scene: 0 to rebuild, 0 to improve, 0 sound, 1 to check)",
            "  to check: missing, generated or ignored: bar.plm:1: gone.plm",
        ]
    );
    let nothing = foundation("no-scene", &[("a.luau", "return {}\n")]);
    assert_eq!(nothing, ["foundation: to check (0 main scenes: 0 to rebuild, 0 to improve, 0 sound, 0 to check)"]);
}

#[test]
fn a_fault_in_the_names_of_the_folders_is_to_improve() {
    let files = [
        ("menu.plm", scene("Menu", &["one-page/a.plm", "two_pages/b.plm"], &["A", "B"])),
        ("one-page/a.plm", component("A", &[], &[])),
        ("two_pages/b.plm", component("B", &[], &[])),
    ];
    let said = foundation("folders", &files.each_ref().map(|(path, content)| (*path, content.as_str())));
    assert_eq!(
        said,
        [
            "foundation: to improve (1 main scene: 0 to rebuild, 0 to improve, 1 sound, 0 to check)",
            "  to improve: names of folders or files (see `folders`); practice same-case-names",
        ]
    );
}

/// A project whose folders `names` (pages, widgets, components) call each other in a circle.
fn circle(names: [&str; 3]) -> Vec<(String, String)> {
    let [pages, widgets, components] = names;
    let path = |folder: &str, file: &str| format!("src/{folder}/{file}.plm");
    let from = |folder: &str, file: &str| format!("../{folder}/{file}.plm");
    let main = scene(
        "Menu",
        &[&path(pages, "Home"), &path(pages, "Sound"), &path(components, "Loop")],
        &["Home", "Sound", "Loop"],
    );
    let uses_card = |name: &str| component(name, &[&from(widgets, "Card")], &["Card"]);
    vec![
        ("menu.plm".to_owned(), main),
        (path(pages, "Home"), uses_card("Home")),
        (path(pages, "Sound"), uses_card("Sound")),
        (path(pages, "Title"), component("Title", &[], &[])),
        (path(widgets, "Card"), component("Card", &[&from(components, "Button")], &["Button"])),
        (path(components, "Button"), component("Button", &[], &[])),
        (path(components, "Loop"), component("Loop", &[&from(pages, "Title")], &["Title"])),
    ]
}

/// What is said of a project that owns its files.
fn foundation_of(name: &str, files: &[(String, String)]) -> Vec<String> {
    let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (path.as_str(), content.as_str())).collect();
    foundation(name, &files)
}

#[test]
fn folders_in_a_circle_are_never_sound_nor_their_order_proposed() {
    let said = foundation_of("circle", &circle(["Page", "Widget", "Component"]));
    let all = said.join("\n");
    assert!(all.starts_with("foundation: to rebuild "), "{all}");
    assert!(all.contains("to rebuild: folders call each other in a circle: "), "{all}");
    assert!(all.contains("the calls between folders contradict each other, so they give no order"), "{all}");
    assert!(
        all.contains("  first: undo the calls that go back up (src/Component/Loop.plm:3), and nothing else"),
        "{all}"
    );
}

#[test]
fn a_circle_is_the_only_step_told() {
    let files = circle(["Page", "Widget", "Component"]);
    let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (path.as_str(), content.as_str())).collect();
    let said = Project::new("one-step", &files).structure(&[]);
    assert!(!said.contains("nothing to propose"), "{said}");
    assert!(!said.contains("instruction, step"), "{said}");
}

#[test]
fn other_names_of_folders_give_the_same_verdict() {
    let usual = foundation_of("usual", &circle(["Page", "Widget", "Component"]));
    let renamed = foundation_of("renamed", &circle(["Alpha", "Bravo", "Delta"]));
    assert_eq!(usual.first(), renamed.first());
    assert_eq!(usual.len(), renamed.len(), "{usual:#?}\n{renamed:#?}");
}

#[test]
fn a_piece_that_two_folders_call_is_to_put_in_a_common_one() {
    let card = "library Cards {\n  component Card() {\n    \
                box { at: 0, 0; size: 1, 1; opacity: level }\n  }\n}\n";
    let uses_card = |name: &str| component(name, &["../one/Card.plm"], &["Card"]);
    let menu = scene("Menu", &["two/A.plm", "three/B.plm"], &["A", "B"]);
    let menu = menu.replace("scene Menu {\n", "scene Menu {\n  fact level = 1\n");
    let menu = menu.replace(
        "  A()",
        &format!("{}  A()", lines(&["1", "2", "3"], "  box { at: 0, 0; size: ", ", 9; color: #ff0000 }")),
    );
    let files = [
        ("menu.plm", menu),
        ("one/Card.plm", card.to_owned()),
        ("one/Own.plm", component("Own", &[], &[])),
        ("two/A.plm", uses_card("A")),
        ("three/B.plm", uses_card("B")),
    ];
    let said = foundation("common", &files.each_ref().map(|(path, content)| (*path, content.as_str())));
    let all = said.join("\n");
    assert!(all.starts_with("foundation: to rebuild "), "{all}");
    assert!(all.contains("    shared pieces that use a state: `widgets/` (new)"), "{all}");
    assert!(all.contains("      to put in `widgets/`: Card (one/Card.plm:2)"), "{all}");
}

#[test]
fn a_piece_that_is_already_at_the_root_is_not_to_move_there() {
    let menu = scene("Menu", &["Tile.plm", "two/A.plm", "three/B.plm"], &["A", "B"]);
    let red = lines(&["1", "2", "3"], "  box { at: 0, 0; size: ", ", 9; color: #ff0000 }");
    let menu = menu.replace("  A()", &format!("{red}  A()"));
    let files = [
        ("menu.plm", menu),
        ("Tile.plm", component("Tile", &[], &[])),
        ("Knob.plm", component("Knob", &[], &[])),
        ("two/A.plm", component("A", &["../Tile.plm", "../Knob.plm"], &["Tile", "Knob"])),
        ("three/B.plm", component("B", &["../Tile.plm", "../Knob.plm"], &["Tile", "Knob"])),
    ];
    let all = foundation("root", &files.each_ref().map(|(path, content)| (*path, content.as_str()))).join("\n");
    assert!(all.contains("generic components: `./`"), "{all}");
    assert!(!all.contains("to put in `./`"), "{all}");
}

#[test]
fn the_json_holds_the_verdict_and_what_to_aim_at() {
    let said = Project::new("json", &[("bar.plm", UNNAMED)]).structure(&["--format", "json"]);
    let (_, said) = said.split_once("\"foundation\":").unwrap_or_else(|| panic!("{said}"));
    let (said, _) = said.split_once(",\"layers\":").unwrap_or_else(|| panic!("{said}"));
    assert_eq!(
        said,
        "{\"verdict\":\"to rebuild\",\
         \"scenes\":[{\"name\":\"Bar\",\"path\":\"bar.plm\",\"verdict\":\"to rebuild\"}],\
         \"reproaches\":[{\"kind\":\"unnamed-values\",\"verdict\":\"to rebuild\",\"sort\":\"colour\",\"repeated\":1,\"lines\":3,\"scenes\":[\"Bar\"],\"practice\":\"named-values\"}],\
         \"folder_faults\":false,\"to_check\":[],\
         \"target\":{\"practice\":\"generic-to-specific\",\"calls\":\"none\",\"stages\":[\
         {\"role\":\"values\",\"places\":[{\"path\":\"bar.plm\",\"new\":false}],\"pieces\":[]},\
         {\"role\":\"scenes and their own pieces\",\"places\":[{\"path\":\"./\",\"new\":false}],\"pieces\":[]}],\
         \"first\":{\"step\":1,\"calls\":[]}}}"
    );
}
