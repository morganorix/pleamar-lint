//! `[[project.installed]]`: a folder whose files are copied elsewhere writes its paths for that place.

mod common;

#[path = "common/repository.rs"]
mod repository;

use repository::Project;

const CONFIG: &str = ".pleamar-lint/config.toml";
const RULES: &str =
    "[rules.unknown-name]\nfiles = [\"**/*.plm\"]\n\n[rules.file-dependency]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n";
const KIT: (&str, &str) = ("shell/lib/kit.plm", "library Kit {\n  component Box() {\n  }\n}\n");
const WIDGET: (&str, &str) = ("widgets/w.plm", "import \"lib/kit.plm\"\nscene W {\n  Box()\n}\n");

fn installed(from: &str, to: &str) -> String {
    format!("[[project.installed]]\nfrom = \"{from}\"\nto = \"{to}\"\n\n")
}

/// A project of `files` where `widgets` takes the place of `shell`.
fn project(name: &str, files: &[(&str, &str)]) -> Project {
    let settings = installed("widgets", "shell") + RULES;
    let every: Vec<(&str, &str)> = [(CONFIG, settings.as_str())].into_iter().chain(files.iter().copied()).collect();
    Project::new(name, &every)
}

/// Asserts that `files` are told nothing, and that they are without the table.
fn assert_needed(name: &str, files: &[(&str, &str)]) {
    let project = project(name, files);
    let (code, shown) = project.run(&["--all"]);
    assert!(code == 0 && !shown.contains("file-dependency") && !shown.contains("unknown-name"), "{name}: {shown}");
    project.write(CONFIG, RULES);
    let (_, shown) = project.run(&["--all"]);
    assert!(shown.contains("file-dependency") || shown.contains("unknown-name"), "{name}: {shown}");
}

#[test]
fn an_import_from_the_installed_place_is_followed() {
    let project = project("installed-import", &[KIT, WIDGET]);
    let (_, shown) = project.run(&["--structure"]);
    assert!(!shown.contains("not found"), "{shown}");
    project.write(CONFIG, RULES);
    let (_, shown) = project.run(&["--structure"]);
    assert!(shown.contains("not found: widgets/w.plm:1"), "{shown}");
}

const UNUSED: &str = "no scene uses a name of `lib/kit.plm`";

/// An import whose names nobody uses is told: the kit is read, not only taken for present.
#[test]
fn what_the_import_brings_is_judged() {
    let used = project("installed-used", &[KIT, WIDGET]).run(&["--all"]);
    assert!(used.0 == 0 && !used.1.contains(UNUSED), "{used:?}");
    let project = project("installed-judged", &[KIT, ("widgets/w.plm", &WIDGET.1.replace("Box()", "Bix()"))]);
    let (code, shown) = project.run(&["--all"]);
    assert!(code == 1 && shown.contains(UNUSED), "{shown}");
}

#[test]
fn a_module_and_an_image_are_found_from_there() {
    let logic = ("widgets/w.luau", "require(\"lib/a\")\n");
    assert_needed(
        "installed-module",
        &[("widgets/w.plm", "scene W {\n}\n"), logic, ("shell/lib/a.luau", "return 1\n")],
    );
    let scene = "scene W {\n  image i = file \"img/a.png\"\n}\n";
    assert_needed("installed-image", &[("widgets/w.plm", scene), ("shell/img/a.png", "")]);
}

/// `..` goes up from the installed place, deeper than the folder is.
#[test]
fn a_path_that_goes_up_starts_from_the_installed_place() {
    let settings = installed("widgets", "app/shell") + RULES;
    let widget = WIDGET.1.replace("lib/kit", "../../common/kit");
    let project =
        Project::new("installed-above", &[(CONFIG, &settings), ("common/kit.plm", KIT.1), ("widgets/w.plm", &widget)]);
    assert!(!project.run(&["--structure"]).1.contains("not found"));
}

#[test]
fn a_scene_joins_a_file_of_the_installed_folder() {
    let scene = ("shell/main.plm", "import \"box.plm\"\nscene S {\n  Box()\n}\n");
    let project = project("installed-reverse", &[scene, ("widgets/box.plm", KIT.1)]);
    let (_, shown) = project.run(&["--structure"]);
    assert!(!shown.contains("not found"), "{shown}");
}

/// The file kept beside the widget wins: installing nothing over it is the way the project runs from its sources.
#[test]
fn a_file_beside_the_widget_is_the_one_meant() {
    let other = "library Kit {\n  component Other() {\n  }\n}\n";
    let project = project("installed-beside", &[KIT, WIDGET, ("widgets/lib/kit.plm", other)]);
    let (code, shown) = project.run(&["--all"]);
    assert!(code == 1 && shown.contains(UNUSED), "{shown}");
}

#[test]
fn a_wrong_table_stops_the_run() {
    let run = |name: &str, table: &str| {
        let project = Project::new(name, &[(CONFIG, &format!("{table}{RULES}")), KIT, WIDGET]);
        project.run(&["--all"])
    };
    for (name, table, told) in [
        ("installed-absent", installed("widget", "shell"), "no file in `widget`"),
        ("installed-up", installed("widgets", "../shell"), "`../shell`"),
        ("installed-same", installed("widgets", "widgets/"), "is installed where it is"),
        ("installed-key", "[[project.installed]]\nfrom = \"widgets\"\n".to_owned(), "to"),
    ] {
        let (code, shown) = run(name, &table);
        assert!(code == 2 && shown.contains(told), "{name}: {code} {shown}");
    }
}

/// The file that is exactly at the installed place wins over one that only takes that place.
#[test]
fn an_exact_file_wins_over_an_installed_one() {
    let settings = installed("widgets", "a/b") + &installed("made", "x") + RULES;
    let other = "library Kit {\n  component Other() {\n  }\n}\n";
    let widget = WIDGET.1.replace("lib/kit", "../x/kit");
    let files =
        [(CONFIG, settings.as_str()), ("widgets/w.plm", &widget), ("a/x/kit.plm", KIT.1), ("made/kit.plm", other)];
    let (_, shown) = Project::new("installed-exact", &files).run(&["--all"]);
    assert!(!shown.contains("no scene uses a name of `../x/kit.plm`"), "{shown}");
}
