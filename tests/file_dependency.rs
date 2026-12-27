//! `file-dependency`: what the engine leaves out without a word, a Luau file that nothing loads and
//! an image whose file is not there; each a question, with a right case beside it. The circles and the
//! modules that are missing are in `calls.rs`.
//!
//! The lines cited are those of the engine `v0.9.0-exp.17`.

mod common;

#[path = "common/repository.rs"]
mod repository;

use repository::Project;

const TABLE: (&str, &str) =
    (".pleamar-lint/config.toml", "[rules.file-dependency]\nfiles = [\"**/*.plm\", \"**/*.luau\"]\n");
const SCENE: (&str, &str) = ("s.plm", "scene S {\n}\n");

/// The engine whose code was read for these cases.
const ENGINE: &str = "v0.9.0-exp.17";

/// What a project made of `files` is told, and its code.
fn told(name: &str, files: &[(&str, &str)]) -> (i32, String) {
    let every: Vec<(&str, &str)> = [TABLE].into_iter().chain(files.iter().copied()).collect();
    Project::new(name, &every).run(&["--all"])
}

fn assert_silent(name: &str, files: &[(&str, &str)]) {
    let (code, shown) = told(name, files);
    assert!(code == 0 && !shown.contains("file-dependency"), "{name}: {shown}");
}

/// Asserts that the only question of `files` is at `place`, says `text` and blocks nothing.
fn assert_asked(name: &str, files: &[(&str, &str)], place: &str, text: &str) {
    let (code, shown) = told(name, files);
    assert_eq!((code, shown.matches("file-dependency").count()), (0, 1), "{name}: {shown}");
    assert!(shown.contains(place) && shown.contains(text), "{name}: {shown}");
}

#[test]
fn engine_of_the_checks_is_the_one_that_was_read() {
    let check = include_str!("../.github/workflows/check.yml");
    assert!(check.contains(&format!("PLEAMAR_TAG: {ENGINE}")), "read the cited lines again with the new engine");
}

/// `logic_luau.rs:2903`: the logic of a scene is `Path::with_extension("luau")` of its path.
#[test]
fn logic_with_another_name_than_its_scene_is_asked_about() {
    let files = [SCENE, ("logic.luau", "fact.a = 1\n")];
    assert_asked("dependency-name", &files, "logic.luau:1", "nothing loads this file");
}

#[test]
fn logic_that_a_scene_a_library_or_a_require_loads_is_not_asked_about() {
    let files = [
        ("s.plm", "import \"kit/k\"\nscene S {\n  K.Box()\n}\n"),
        ("s.luau", "require(\"part/a\")\n"),
        ("part/a.luau", "return require(\"part/b\")\n"),
        ("part/b.luau", "return 1\n"),
        ("kit/k.plm", "library K {\n  component Box() {\n  }\n}\n"),
        ("kit/k.luau", "return 1\n"),
        ("kit/types.d.luau", "declare a: number\n"),
        ("tests/a_test.luau", "return 1\n"),
    ];
    assert_silent("dependency-loaded", &files);
}

/// A program started by hand (`pleamar run tools/y.luau`, `luau`) is not looked for beside the scenes.
#[test]
fn file_of_a_folder_that_no_scene_uses_is_not_asked_about() {
    let files = [SCENE, ("s.luau", "return 1\n"), ("tools/y.luau", "print(1)\n")];
    assert_silent("dependency-tool", &files);
    let files =
        [SCENE, ("s.luau", "require(\"part/a\")\n"), ("part/a.luau", "return 1\n"), ("part/b.luau", "return 1\n")];
    assert_asked("dependency-forgotten", &files, "part/b.luau:1", "nothing loads this file");
    let files = [("app/s.plm", SCENE.1), ("app/s.luau", "return 1\n"), ("old.luau", "return 1\n")];
    assert_asked("dependency-top", &files, "old.luau:1", "nothing loads this file");
}

#[test]
fn nothing_is_asked_when_a_module_is_named_while_running_or_no_scene_is_there() {
    let named = [SCENE, ("s.luau", "local name = \"a\"\nrequire(\"part/\" .. name)\n"), ("part/a.luau", "return 1\n")];
    assert_silent("dependency-running", &named);
    assert_silent("dependency-no-scene", &[("a.luau", "return 1\n")]);
}

/// `language/compiler.rs:4423`: the path starts at the folder of the file that writes it, and
/// `--check` says `ok` when nothing is there.
#[test]
fn image_whose_file_is_absent_is_asked_about() {
    let image = "scene S {\n  image pic = file \"art/none.png\", 24, 24\n}\n";
    assert_asked("dependency-image", &[("in/s.plm", image)], "in/s.plm:2", "no file `in/art/none.png`");
}

/// `language/compiler.rs:4731`: the picture of a lens is kept as a path, never opened there.
#[test]
fn picture_of_a_lens_that_is_absent_is_asked_about() {
    let lens = "scene S {\n  lens = image \"none.png\"\n}\n";
    assert_asked("dependency-lens", &[("s.plm", lens)], "s.plm:2", "no file `none.png`");
}

/// `docs/11-language-reference.md:1059`: a text that does not start with `<` is the path of a file.
#[test]
fn document_that_is_absent_is_asked_about() {
    let page = "scene S {\n  text body = \"none.html\"\n  image page = html from body\n}\n";
    assert_asked("dependency-document", &[("s.plm", page)], "s.plm:2", "no file `none.html`");
}

#[test]
fn file_that_is_there_or_that_cannot_be_looked_for_is_not_asked_about() {
    let scene = "scene S {\n  image one = file \"../art/a.png\", 24, 24\n  image two = file \"/usr/none.png\", 24, 24\n  \
                 image far = file \"../../out.png\", 24, 24\n  lens = image \"~/.cache/none.png\"\n  \
                 text body = \"<p>a.html\"\n  text title = \"none.html\"\n  image page = html from body\n}\n";
    assert_silent("dependency-there", &[("in/s.plm", scene), ("art/a.png", "")]);
}
