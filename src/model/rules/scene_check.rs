//! `scene-check`: what `pleamar --check` says of each scene. An error is a fault, in the file and on the line
//! that it names; what the engine only notes, and a warning about the logic, is a question.
//!
//! The files are the `.plm` files of the project, with the Luau files of their logic. The engine is given the scenes
//! alone: a `part`, a `library` or a `shared` file is read through the scenes that bring it. What it says of a file that the rule does
//! not read is told on the first line of the scene. Nothing is kept between two runs: the engine reads libraries
//! outside the project, and it has its own cache. What it says of the translations is not repeated.

use crate::core::path::extension;
use crate::model::configuration::NoOptions;
use crate::model::facts::file::ReadFile;
use crate::model::facts::typed_fields::elements;
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::compiled;
use crate::model::source::Source;
use crate::model::tool::{ReadProject, ToolOutput, ToolRule, plain};
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "scene-check";

/// What a file that is no scene of its own starts with.
const BROUGHT: [&str; 3] = ["part", "library", "shared"];

/// A mistake of writing in a Luau file has no column.
static PLACED: LazyLock<Regex> = LazyLock::new(|| compiled(r"^(\S.*?):(\d+):(?:\d+:)? (warning: )?(.+)$"));
static NOTE: LazyLock<Regex> = LazyLock::new(|| compiled(r"^note\s+· (?:([^:`']+\.\w+):(\d+): )?(.+)$"));
static MOUNTED: LazyLock<Regex> = LazyLock::new(|| compiled(r"^\s+= mounted at (.+):(\d+):\d+$"));
/// How many errors there are, and the line of the scene, which starts with its number from the line 1000 on.
static SHOWN: LazyLock<Regex> = LazyLock::new(|| compiled(r"^(?:one error|\d+ errors|\d+ \| .*)$"));
/// Where the engine looked for a file: an absolute path, not the same on every machine.
static LOOKED: LazyLock<Regex> = LazyLock::new(|| compiled(r" \(looking in .*$"));

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct SceneCheck;

impl Configurable for SceneCheck {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for SceneCheck {
    fn level(&self) -> Level {
        Level::High
    }

    fn several_files(&self) -> bool {
        true
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn tool(&self) -> Option<&dyn ToolRule> {
        Some(self)
    }
}

impl ToolRule for SceneCheck {
    fn program(&self) -> &'static str {
        "pleamar"
    }

    fn settings(&self) -> String {
        String::new()
    }

    fn runs_on(&self, path: &str, text: &str) -> bool {
        let is_brought = || {
            let read = ReadFile::new(path, text);
            elements(read.scene()).any(|one| {
                one.around().next().is_none() && one.words().next().is_some_and(|first| BROUGHT.contains(&first))
            })
        };
        extension(path) == Some("plm") && !is_brought()
    }

    fn keeps_outputs(&self) -> bool {
        false
    }

    fn arguments(&self, path: &str, _: &str, _: Option<&str>) -> Vec<String> {
        vec!["--check".to_owned(), format!("./{path}")]
    }

    fn dependencies(&self, _: &str, _: &str, _: ReadProject<'_>) -> Vec<String> {
        Vec::new()
    }

    fn interpret(&self, path: &str, output: &ToolOutput) -> Result<Vec<LineFinding>, String> {
        let found = self.interpret_among(Path::new(""), 0, &[Source { path, text: "" }], output)?;
        Ok(found.into_iter().map(|(_, finding)| finding).collect())
    }

    fn interpret_among(
        &self,
        root: &Path,
        index: usize,
        files: &[Source<'_>],
        output: &ToolOutput,
    ) -> Result<Vec<(usize, LineFinding)>, String> {
        let scene = files.get(index).map_or("", |source| source.path);
        let is_refused = match output.code {
            Some(0) => false,
            Some(1) => true,
            Some(code) => {
                return Err(format!("pleamar failed on `{scene}` (exit {code}): {}", first_line(&output.stderr)));
            }
            None => {
                return Err(format!("pleamar was stopped by a signal on `{scene}`: {}", first_line(&output.stderr)));
            }
        };
        // The logic of a library is named by its absolute path.
        let said = output.stderr.replace(&format!("{}/", root.display()), "");
        let told = told(&said, is_refused);
        if is_refused && told.iter().all(|one| one.kind != Kind::Error) {
            return Err(format!("pleamar refused `{scene}` (exit 1) without saying why"));
        }
        // A part brought many times by one scene has the same note as many times.
        let mut found = Vec::new();
        for one in told {
            let placed = one.placed(index, files);
            if !found.contains(&placed) {
                found.push(placed);
            }
        }
        Ok(found)
    }
}

/// The first line of `text` that says something.
fn first_line(text: &str) -> &str {
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or("no message")
}

/// One thing that the engine says.
#[derive(Debug, PartialEq, Eq)]
struct Told<'text> {
    /// The file and the line that it names.
    place: Option<(&'text str, usize)>,
    text: String,
    kind: Kind,
}

/// How the engine says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Error,
    Warning,
    /// It gives the name of the file without its folder.
    Note,
}

/// What the engine says on its error output. What it says of no known shape is an error of the scene when it refuses it.
fn told(output: &str, is_refused: bool) -> Vec<Told<'_>> {
    let mut found: Vec<Told<'_>> = Vec::new();
    for line in output.lines().filter(|line| !line.trim().is_empty()) {
        if let Some(captures) = MOUNTED.captures(line) {
            if let Some(last) = found.last_mut().filter(|last| last.place.is_none()) {
                last.place = place(&captures);
            }
        } else if line.starts_with(char::is_whitespace) || SHOWN.is_match(line) || line.starts_with("translations ") {
            // The line of the scene, the arrow under it, how many errors there are.
        } else if let Some(captures) = NOTE.captures(line) {
            found.push(Told { place: place(&captures), text: part(&captures, 3).to_owned(), kind: Kind::Note });
        } else if let Some(captures) = PLACED.captures(line) {
            let text = LOOKED.replace(part(&captures, 4), "").into_owned();
            let kind = if captures.get(3).is_some() { Kind::Warning } else { Kind::Error };
            found.push(Told { place: place(&captures), text, kind });
        } else if is_refused {
            found.push(Told { place: None, text: line.to_owned(), kind: Kind::Error });
        }
    }
    found
}

fn part<'text>(captures: &regex::Captures<'text>, group: usize) -> &'text str {
    captures.get(group).map_or("", |matched| matched.as_str())
}

/// The file and the line that the first two groups of `captures` give.
fn place<'text>(captures: &regex::Captures<'text>) -> Option<(&'text str, usize)> {
    let line = part(captures, 2).parse().ok()?;
    Some((plain(part(captures, 1)), line))
}

impl Told<'_> {
    /// Its finding, with the index of its file in `files`: the one that it names, else the scene, at `index`.
    fn placed(self, index: usize, files: &[Source<'_>]) -> (usize, LineFinding) {
        let finding = |line: usize, text: String| {
            if self.kind == Kind::Error { LineFinding::new(line, text) } else { LineFinding::doubt(line, text) }
        };
        let Some((path, line)) = self.place else { return (index, finding(1, self.text)) };
        // A name without a folder may have been taken for a file of the root: only the name is sure.
        let path = if self.kind == Kind::Note { path.rsplit('/').next().unwrap_or(path) } else { path };
        match self.file_named(path, line, files) {
            Some(file) => (file, finding(line.max(1), self.text)),
            None => (index, finding(1, format!("in `{path}:{line}`: {}", self.text))),
        }
    }

    /// The file of `files` that the engine calls `path`. For a note, the only one that bears that name and has that
    /// `line`.
    fn file_named(&self, path: &str, line: usize, files: &[Source<'_>]) -> Option<usize> {
        if self.kind != Kind::Note {
            return files.iter().position(|source| source.path == path);
        }
        let is_named =
            |source: &Source<'_>| source.path.rsplit('/').next() == Some(path) && source.text.lines().count() >= line;
        let mut named = files.iter().enumerate().filter(|(_, source)| is_named(source));
        named.next().filter(|_| named.next().is_none()).map(|(file, _)| file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINES: &str = "a\nb\nc\nd\ne\n";
    const SCENE: Source<'static> = Source { path: "bar/bar.plm", text: LINES };
    const PART: Source<'static> = Source { path: "lib/p.plm", text: LINES };

    fn among(files: &[Source<'_>], code: i32, stderr: &str) -> Result<Vec<(usize, LineFinding)>, String> {
        let output = ToolOutput { code: Some(code), stdout: String::new(), stderr: stderr.to_owned() };
        SceneCheck.interpret_among(Path::new("/home/a"), 0, files, &output)
    }

    #[test]
    fn a_note_is_known_by_the_name_of_its_file_alone() {
        let said = "note · other/p.plm:4: heavy\n";
        let found = among(&[SCENE, PART], 0, said).unwrap();
        assert_eq!(found, [(1, LineFinding::doubt(4, "heavy"))]);
    }

    #[test]
    fn error_is_told_in_the_file_that_the_engine_names() {
        let said =
            "./bar/bar.plm:3:5: unknown word\n   3 | wat\n       ^\n\nlib/p.plm:2:27: no `lt`\n   2 | x\n\n2 errors\n";
        let expected = vec![(0, LineFinding::new(3, "unknown word")), (1, LineFinding::new(2, "no `lt`"))];
        assert_eq!(among(&[SCENE, PART], 1, said).unwrap(), expected);
        let expected =
            vec![(0, LineFinding::new(3, "unknown word")), (0, LineFinding::new(1, "in `lib/p.plm:2`: no `lt`"))];
        assert_eq!(among(&[SCENE], 1, said).unwrap(), expected, "the rule does not read the part");
    }

    #[test]
    fn where_the_engine_looked_on_this_machine_is_left_out() {
        let said = "bar/bar.plm:2:8: cannot find '../p.plm' (looking in /home/a/bar/../p.plm): No such file (os error 2)\none error\n";
        assert_eq!(among(&[SCENE], 1, said).unwrap(), vec![(0, LineFinding::new(2, "cannot find '../p.plm'"))]);
    }

    #[test]
    fn mounted_file_that_cannot_be_read_is_told_where_it_is_mounted() {
        let said = "/a/gone.plm: cannot read it: No such file\n     = mounted at bar/bar.plm:3:1\none error\n";
        let expected = vec![(0, LineFinding::new(3, "/a/gone.plm: cannot read it: No such file"))];
        assert_eq!(among(&[SCENE], 1, said).unwrap(), expected);
    }

    #[test]
    fn notes_and_warnings_are_questions_and_translations_are_left_out() {
        let said = "note   · p.plm:4: this `clip` is loose\nnote   · live values are off\ntranslations · es: 1 text\n\
                    bar/bar.luau:9:2: warning: there is no event 'x' in this scene\n";
        let expected = vec![
            (1, LineFinding::doubt(4, "this `clip` is loose")),
            (0, LineFinding::doubt(1, "live values are off")),
            (0, LineFinding::doubt(1, "in `bar/bar.luau:9`: there is no event 'x' in this scene")),
        ];
        assert_eq!(among(&[SCENE, PART], 0, said).unwrap(), expected);
        let other = Source { path: "other/p.plm", text: LINES };
        let ambiguous = among(&[SCENE, PART, other], 0, "note   · p.plm:4: loose\n").unwrap();
        assert_eq!(ambiguous, vec![(0, LineFinding::doubt(1, "in `p.plm:4`: loose"))], "two files bear that name");
    }

    #[test]
    fn mistake_in_a_logic_file_is_told_there() {
        let logic = Source { path: "bar/bar.luau", text: LINES };
        let library = Source { path: "lib/k.luau", text: LINES };
        let said = "./bar/bar.luau:3: Expected identifier\n/home/a/lib/k.luau:2:1: warning: there is no event 'x'\n\
                    /usr/lib/k.luau:4:1: warning: there is no event 'y'\none error\n";
        let expected = vec![
            (1, LineFinding::new(3, "Expected identifier")),
            (2, LineFinding::doubt(2, "there is no event 'x'")),
            (0, LineFinding::doubt(1, "in `/usr/lib/k.luau:4`: there is no event 'y'")),
        ];
        assert_eq!(among(&[SCENE, logic, library], 1, said).unwrap(), expected);
    }

    #[test]
    fn note_is_not_placed_in_the_file_of_the_root_when_another_bears_its_name() {
        let files = [SCENE, Source { path: "p.plm", text: LINES }, PART, Source { path: "my p.plm", text: LINES }];
        let said = "note   · p.plm:4: loose\nnote   · my p.plm:5: loose\n";
        let expected = vec![(0, LineFinding::doubt(1, "in `p.plm:4`: loose")), (3, LineFinding::doubt(5, "loose"))];
        assert_eq!(among(&files, 0, said).unwrap(), expected);
        let short = [SCENE, Source { path: "p.plm", text: "a\n" }, PART];
        let expected = vec![(2, LineFinding::doubt(4, "loose"))];
        assert_eq!(among(&short, 0, "note   · p.plm:4: loose\n").unwrap(), expected, "the other has no line 4");
        let warned = among(&files, 0, "p.plm:4:1: warning: no event\n").unwrap();
        assert_eq!(warned, vec![(1, LineFinding::doubt(4, "no event"))], "a warning gives the whole path");
    }

    #[test]
    fn line_of_the_scene_is_not_an_error_past_the_line_999() {
        let said = "bar/bar.plm:1202:5: unknown word\n1202 |     wat\n           ^\none error\n";
        assert_eq!(among(&[SCENE], 1, said).unwrap(), vec![(0, LineFinding::new(1202, "unknown word"))]);
    }

    #[test]
    fn note_that_the_engine_repeats_is_told_once() {
        let said = "note   · p.plm:4: loose\n".repeat(3) + "note   · p.plm:5: loose\n";
        let expected = vec![(1, LineFinding::doubt(4, "loose")), (1, LineFinding::doubt(5, "loose"))];
        assert_eq!(among(&[SCENE, PART], 0, &said).unwrap(), expected);
    }

    #[test]
    fn refusal_is_never_silent() {
        assert_eq!(among(&[SCENE], 1, "something new\n").unwrap(), vec![(0, LineFinding::new(1, "something new"))]);
        assert!(among(&[SCENE], 1, "note   · live values are off\none error\n").is_err());
        assert!(among(&[SCENE], 2, "usage\n").is_err());
        assert_eq!(among(&[SCENE], 0, "something new\n").unwrap(), []);
    }

    #[test]
    fn scenes_alone_are_given_to_the_engine() {
        assert!(SceneCheck.runs_on("a.plm", "import \"kit.plm\"\nscene A {\n}\n"));
        assert!(SceneCheck.runs_on("a.plm", "scen A {\n}\n"), "the engine says what is wrong");
        assert!(!SceneCheck.runs_on("a.plm", "// a part\npart {\n}\n"));
        assert!(!SceneCheck.runs_on("a.plm", "import \"kit.plm\"\nlibrary Kit {\n}\n"));
        assert!(!SceneCheck.runs_on("a.plm", "shared {\n    number width\n}\n"));
        assert!(!SceneCheck.runs_on("a.luau", "local scene = 1\n"));
    }
}
