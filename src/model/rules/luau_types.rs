//! `luau-types`: luau-lsp type-checks each Luau file against the definitions of a scene (written
//! by `pleamar --luau-types`), so an unknown event or a value of the wrong type is a finding. A
//! finding says the name of the diagnostic and its text on one line (luau-lsp exits with 1 on a type
//! error, and writes it on its error output). A name of a fact that the
//! scene does not declare is not seen: the definitions let any name through.
//!
//! Options: `scene` (required, e.g. `menu.plm`), `ignore` (names of diagnostics left out, e.g.
//! `SameLineStatement`), `ask_strict` (default `true`) and `globals` (globals that one file of the scene
//! sets and others use: each file is checked alone, so they would be unknown or unused). The result of a
//! file depends on the modules it `require`s, found when their path is written as text.
//!
//! luau-lsp checks little outside strict mode: unless `ask_strict` is `false`, one doubt per rule says
//! how many files are not strict (by their header, else by the nearest settings file) or have a mode
//! that a settings file makes unknown here.

use crate::core::luau_mode::{Mode, config_luau_mode, header_mode, luaurc_mode};
use crate::model::finding::LineFinding;
use crate::model::fix::Fixer;
use crate::model::level::Level;
use crate::model::rule::{Configurable, Rule};
use crate::model::rules::common::compiled;
use crate::model::source::Source;
use crate::model::tool::{ReadProject, ReadSettings, SettingsFile, ToolOutput, ToolRule, plain, resolve, short};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

/// Name of the kind of rule, and of the rule when `kind` is not given.
pub const NAME: &str = "luau-types";

/// Longest message, in characters.
const MESSAGE_LIMIT: usize = 160;

/// Configuration files luau-lsp looks for in the folder of each file and in every folder above (seen with `strace`).
const CONFIGURATION_NAMES: [&str; 3] = [".luaurc", ".config.luau", ".robloxrc"];

/// Ends of a module path, in the order luau-lsp tries them.
const MODULE_ENDINGS: [&str; 5] = ["", ".luau", ".lua", "/init.luau", "/init.lua"];

static REQUIRE: LazyLock<Regex> = LazyLock::new(|| compiled(r#"\brequire\s*\(?\s*(?:"([^"]+)"|'([^']+)')"#));
static DIAGNOSTIC: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"^(.+)\((\d+),(\d+)(?:-\d+)?\): ([A-Za-z][A-Za-z0-9]*): (.*)$"));
/// What luau-lsp says of a global that another file sets or uses (`UnknownGlobal`, `GlobalUsedAsLocal`, `FunctionUnused`).
static FILE_ALONE: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"^(?:Unknown global|Global|Function) '([^']+)'(?:;| is (?:only|never) used|$)"));
/// The values a type error expected: for the name of an event, all those of the scene.
static EXPECTED_VALUES: LazyLock<Regex> = LazyLock::new(|| compiled(r#"to be '"[^']*',? but got"#));
static NAME_OF_DIAGNOSTIC: LazyLock<Regex> = LazyLock::new(|| compiled(r"^[A-Za-z][A-Za-z0-9]*$"));

/// Options of `luau-types`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LuauTypesOptions {
    /// The scene whose definitions the files are checked against.
    pub scene: Option<String>,
    /// Diagnostics left out.
    #[serde(default)]
    pub ignore: Vec<String>,
    /// Globals set in one file and used in others.
    #[serde(default)]
    pub globals: Vec<String>,
    /// Whether to ask about the files that are not in strict mode; `true` when not given.
    pub ask_strict: Option<bool>,
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct LuauTypes {
    scene: String,
    ignore: Vec<String>,
    globals: Vec<String>,
    ask_strict: bool,
}

impl Configurable for LuauTypes {
    type Options = LuauTypesOptions;

    fn configured(options: LuauTypesOptions) -> Result<Self, String> {
        let written = options.scene.filter(|scene| !scene.is_empty()).ok_or("option `scene` is missing")?;
        // As the project names it: without `./`.
        let scene = resolve("", &written)
            .filter(|scene| !written.starts_with('-') && !scene.is_empty())
            .ok_or("option `scene` is not a path inside the project")?;
        if let Some(name) = options.ignore.iter().find(|name| !NAME_OF_DIAGNOSTIC.is_match(name)) {
            return Err(format!("option `ignore`: `{name}` is not the name of a diagnostic"));
        }
        let ask_strict = options.ask_strict.unwrap_or(true);
        Ok(Self { scene, ignore: options.ignore, globals: options.globals, ask_strict })
    }
}

impl LuauTypes {
    /// Whether `message` says of a configured global what is only true of one file: unknown, or unused.
    fn is_about_shared_global(&self, message: &str) -> bool {
        FILE_ALONE
            .captures(message)
            .and_then(|captures| captures.get(1))
            .is_some_and(|found| self.globals.iter().any(|global| global == found.as_str()))
    }

    /// What luau-lsp says of the file `path` in `output`, without what the options leave out.
    fn diagnosed(&self, path: &str, output: &ToolOutput) -> Result<Vec<Diagnostic>, String> {
        // Lint warnings come on the standard output, type errors on the error output, with lines of information.
        let mut diagnostics = Vec::new();
        for stream in [&output.stdout, &output.stderr] {
            diagnostics.extend(diagnostics_of(stream)?);
        }
        // 0: nothing worse than a warning; 1: a type error (or a failure, told apart by the lack of diagnostic).
        if !(output.code == Some(0) || (output.code == Some(1) && !diagnostics.is_empty())) {
            let reason = output.stderr.lines().find(|line| !line.starts_with('[')).unwrap_or("no message");
            return Err(format!("luau-lsp failed (exit {:?}): {reason}", output.code));
        }
        diagnostics.retain(|one| {
            one.file == path && !self.ignore.contains(&one.name) && !self.is_about_shared_global(&one.message)
        });
        Ok(diagnostics)
    }
}

/// What luau-lsp says at one place of a file.
struct Diagnostic {
    file: String,
    line: usize,
    column: String,
    name: String,
    message: String,
}

impl Diagnostic {
    fn finding(&self) -> LineFinding {
        LineFinding::new(self.line, short(&format!("{}: {}", self.name, self.message), MESSAGE_LIMIT))
    }
}

impl Rule for LuauTypes {
    fn level(&self) -> Level {
        Level::High
    }

    fn several_files(&self) -> bool {
        true
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn fixer(&self) -> Option<Fixer> {
        Some(Fixer::SameLine)
    }

    fn tool(&self) -> Option<&dyn ToolRule> {
        Some(self)
    }
}

impl ToolRule for LuauTypes {
    fn program(&self) -> &'static str {
        "luau-lsp"
    }

    fn settings(&self) -> String {
        format!("{} {} {} {}", self.scene, self.ignore.join(","), self.globals.join(","), self.ask_strict)
    }

    fn scene(&self) -> Option<&str> {
        Some(&self.scene)
    }

    fn arguments(&self, path: &str, _: &str, definitions: Option<&str>) -> Vec<String> {
        let mut arguments = vec!["analyze".to_owned()];
        arguments.extend(definitions.map(|file| format!("--definitions={file}")));
        arguments.push(format!("./{path}"));
        arguments
    }

    fn configuration_names(&self) -> &'static [&'static str] {
        &CONFIGURATION_NAMES
    }

    fn dependencies(&self, path: &str, text: &str, read: ReadProject<'_>) -> Vec<String> {
        let mut found = BTreeSet::new();
        let mut pending = vec![(path.to_owned(), text.to_owned())];
        while let Some((from, content)) = pending.pop() {
            // The settings of a module are those of its folder and of the folders above.
            for (end, _) in from.match_indices('/').chain([(0, "")]) {
                let folder = from.get(..end).filter(|folder| !folder.is_empty());
                for name in CONFIGURATION_NAMES {
                    let settings = folder.map_or_else(|| name.to_owned(), |folder| format!("{folder}/{name}"));
                    if read(&settings).is_some() {
                        found.insert(settings);
                    }
                }
            }
            for reference in required(&content) {
                let bases = [resolve(&from, &reference), resolve("", &reference)];
                for base in bases.into_iter().flatten() {
                    for ending in MODULE_ENDINGS {
                        let candidate = format!("{base}{ending}");
                        if candidate != path
                            && !found.contains(&candidate)
                            && let Some(module) = read(&candidate)
                        {
                            found.insert(candidate.clone());
                            pending.push((candidate, module));
                        }
                    }
                }
            }
        }
        found.into_iter().collect()
    }

    fn interpret(&self, path: &str, output: &ToolOutput) -> Result<Vec<LineFinding>, String> {
        Ok(self.diagnosed(path, output)?.iter().map(Diagnostic::finding).collect())
    }

    /// The events of a scene are listed in the message, and are not the same at each of its places: a fault is known by
    /// its column and by the rest of its text.
    fn interpret_among(
        &self,
        _: &Path,
        index: usize,
        files: &[Source<'_>],
        output: &ToolOutput,
    ) -> Result<Vec<(usize, LineFinding)>, String> {
        let path = files.get(index).map_or("", |source| source.path);
        let known = |one: Diagnostic| {
            let text = format!("{}: {}: {}", one.column, one.name, EXPECTED_VALUES.replace(&one.message, ""));
            (index, one.finding().known_by(text))
        };
        Ok(self.diagnosed(path, output)?.into_iter().map(known).collect())
    }

    fn doubts_of_files(&self, root: &Path, files: &[Source<'_>], read: ReadSettings<'_>) -> Vec<(usize, LineFinding)> {
        if !self.ask_strict {
            return Vec::new();
        }
        // A `.config.luau` among the files is a setting, not code to check in one mode or another.
        let modes: Vec<(usize, Mode)> = files
            .iter()
            .enumerate()
            .filter(|(_, source)| Path::new(source.path).file_name().is_none_or(|name| name != CONFIGURATION_NAMES[1]))
            .map(|(index, source)| (index, mode_of(root, source, read)))
            .collect();
        let Some(&(first, _)) = modes.iter().find(|(_, mode)| *mode != Mode::Strict) else { return Vec::new() };
        let total = modes.len();
        let counted = |wanted: Mode, said: &str| {
            let count = modes.iter().filter(|(_, mode)| *mode == wanted).count();
            (count > 0).then(|| format!("{count} of {total} files {said}"))
        };
        let parts = [counted(Mode::Relaxed, "not in strict mode"), counted(Mode::Unknown, "of unknown mode")];
        let message = format!(
            "{}: luau-lsp checks little outside strict mode; add `--!strict` or a `languageMode` in `.luaurc`, \
             or is it meant (`ask_strict = false`)?",
            parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
        );
        vec![(first, LineFinding::doubt(1, message))]
    }
}

/// The mode of a file: its header, else the settings files from `/` down to its folder, the last
/// one that speaks winning. In one folder, `.luaurc` (which hides `.robloxrc`) wins over `.config.luau`.
fn mode_of(root: &Path, source: &Source<'_>, read: ReadSettings<'_>) -> Mode {
    if let Some(mode) = header_mode(source.text) {
        return mode;
    }
    let file = root.join(source.path);
    let mut folders: Vec<&Path> = file.ancestors().skip(1).collect();
    folders.reverse();
    let mut mode = Mode::Relaxed;
    for folder in folders {
        let [luaurc, config, robloxrc] = CONFIGURATION_NAMES.map(|name| folder.join(name));
        mode = said(read(&config), config_luau_mode).unwrap_or(mode);
        let json = match read(&luaurc) {
            SettingsFile::Absent => said(read(&robloxrc), |text| luaurc_mode(text, true)),
            found => said(found, |text| luaurc_mode(text, false)),
        };
        mode = json.unwrap_or(mode);
    }
    mode
}

/// What a settings file says of the mode, read by `parse`.
fn said(file: SettingsFile, parse: impl Fn(&str) -> Option<Mode>) -> Option<Mode> {
    match file {
        SettingsFile::Absent => None,
        SettingsFile::Unreadable => Some(Mode::Unknown),
        SettingsFile::Text(text) => parse(&text),
    }
}

/// Each diagnostic of `stream`; the lines after one continue its message.
fn diagnostics_of(stream: &str) -> Result<Vec<Diagnostic>, String> {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    for line in stream.lines().filter(|line| !line.trim().is_empty()) {
        if line.starts_with("[ERROR]") {
            return Err(format!("luau-lsp: {line}"));
        }
        if line.starts_with("[INFO]") || line.starts_with("[WARN]") {
            continue;
        }
        if let Some(captures) = DIAGNOSTIC.captures(line) {
            let found = |index: usize| captures.get(index).map_or("", |matched| matched.as_str()).to_owned();
            let number = found(2).parse().map_err(|_| format!("unreadable luau-lsp output: `{line}`"))?;
            let file = plain(&found(1)).to_owned();
            diagnostics.push(Diagnostic { file, line: number, column: found(3), name: found(4), message: found(5) });
        } else if let Some(Diagnostic { message, .. }) = diagnostics.last_mut() {
            message.push(' ');
            message.push_str(line.trim());
        } else {
            return Err(format!("unreadable luau-lsp output: `{line}`"));
        }
    }
    Ok(diagnostics)
}

/// The modules a file requires, as written.
fn required(text: &str) -> Vec<String> {
    REQUIRE
        .captures_iter(text)
        .filter_map(|captures| captures.get(1).or_else(|| captures.get(2)))
        .map(|matched| matched.as_str().to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(options: &str) -> LuauTypes {
        LuauTypes::configured(toml::from_str(options).unwrap()).unwrap()
    }

    fn output(stdout: &str) -> ToolOutput {
        ToolOutput { code: Some(0), stdout: stdout.to_owned(), stderr: "[INFO] Loading\n".to_owned() }
    }

    #[test]
    fn a_diagnostic_is_one_short_line_with_its_name() {
        let text = "a.luau(2,6): TypeError: Expected this to be\n\t'\"x\" | \"y\"'\nbut got\n\t'\"z\"'\n";
        let found = rule("scene = \"m.plm\"").interpret("a.luau", &output(text)).unwrap();
        assert_eq!(found, [LineFinding::new(2, "TypeError: Expected this to be '\"x\" | \"y\"' but got '\"z\"'")]);
        let long = format!("a.luau(1,1): TypeError: {}\n", "word ".repeat(100));
        let found = rule("scene = \"m.plm\"").interpret("a.luau", &output(&long)).unwrap();
        assert_eq!(found.first().map(|one| one.message.chars().count()), Some(MESSAGE_LIMIT));
    }

    /// The events of the scene are in the message, which may be cut before what is wrong.
    #[test]
    fn a_fault_is_the_same_whatever_events_the_scene_has() {
        let configured = rule("scene = \"m.plm\"");
        let found = |column: usize, events: &str, given: &str| {
            let text = format!("a.luau(2,{column}): TypeError: Expected this to be '{events}', but got '{given}'\n");
            let files = [Source { path: "a.luau", text: "" }];
            let mut found = configured.interpret_among(Path::new("/"), 0, &files, &output(&text)).unwrap();
            found.remove(0).1
        };
        let many = "\"name\" | ".repeat(60) + "\"last\"";
        let short_list = found(6, "\"a\" | \"b\"", "\"none\"");
        assert!(short_list.is_again(&found(6, &many, "\"none\"")));
        assert!(!short_list.is_again(&found(30, &many, "\"none\"")));
        assert!(!found(6, &many, "\"none\"").is_again(&found(6, &many, "\"other\"")));
        assert!(!found(6, "number", "string").is_again(&found(6, "boolean", "string")));
    }

    #[test]
    fn the_scene_is_named_as_the_project_names_it() {
        assert_eq!(rule("scene = \"./w/./m.plm\"").scene(), Some("w/m.plm"));
    }

    #[test]
    fn ignored_names_and_other_files_are_left_out() {
        let text = "./a.luau(1,7): SameLineStatement: x\n./a.luau(2,1): LocalUnused: y\nb.luau(1,1): TypeError: z\n";
        let found =
            rule("scene = \"m.plm\"\nignore = [\"SameLineStatement\"]").interpret("a.luau", &output(text)).unwrap();
        assert_eq!(found, [LineFinding::new(2, "LocalUnused: y")]);
    }

    #[test]
    fn configured_globals_are_known_in_every_file() {
        let text = "a.luau(1,7): TypeError: Unknown global 'shared'; consider assigning to it first\n\
                    a.luau(2,7): TypeError: Unknown global 'sharedOther'; consider assigning to it first\n\
                    a.luau(3,1): FunctionUnused: Function 'shared' is never used; prefix with '_' to silence\n\
                    a.luau(4,1): TypeError: Type 'shared' could not be converted into 'number'\n";
        let configured = rule("scene = \"m.plm\"\nglobals = [\"shared\"]");
        let found = configured.interpret("a.luau", &output(text)).unwrap();
        assert_eq!(found.iter().map(|finding| finding.line).collect::<Vec<_>>(), [2, 4]);
        assert_ne!(configured.settings(), rule("scene = \"m.plm\"").settings());
    }

    #[test]
    fn a_failure_or_an_unreadable_output_is_an_error() {
        let configured = rule("scene = \"m.plm\"");
        assert!(configured.interpret("a.luau", &output("garbage\n")).is_err());
        let failed = ToolOutput { code: Some(1), stdout: String::new(), stderr: "boom\n".to_owned() };
        assert!(configured.interpret("a.luau", &failed).is_err());
        let faulty = ToolOutput {
            code: Some(1),
            stdout: String::new(),
            stderr: "[INFO] x\na.luau(1,1): TypeError: x\n".to_owned(),
        };
        assert_eq!(configured.interpret("a.luau", &faulty).unwrap().len(), 1);
        let lost = ToolOutput { code: Some(0), stdout: String::new(), stderr: "[ERROR] no file\n".to_owned() };
        assert!(configured.interpret("a.luau", &lost).is_err());
        assert_eq!(configured.interpret("a.luau", &output("")).unwrap(), vec![]);
    }

    #[test]
    fn options_are_refused_when_wrong() {
        for options in
            ["", "scene = \"\"", "scene = \"-x\"", "scene = \"../x.plm\"", "scene = \"a.plm\"\nignore = [\"a b\"]"]
        {
            assert!(LuauTypes::configured(toml::from_str(options).unwrap()).is_err(), "{options}");
        }
    }

    #[test]
    fn required_modules_are_followed_transitively() {
        let mut read = |path: &str| match path {
            "src/Core/Host.luau" => Some("local x = require(\"src/Core/Deep\")".to_owned()),
            "src/Core/Deep/init.luau" => Some(String::new()),
            ".luaurc" | "src/.luaurc" => Some("{}".to_owned()),
            _ => None,
        };
        let found =
            rule("scene = \"m.plm\"").dependencies("src/a.luau", "local h = require(\"src/Core/Host\")", &mut read);
        assert_eq!(found, [".luaurc", "src/.luaurc", "src/Core/Deep/init.luau", "src/Core/Host.luau"]);
    }
}
