//! Running the external programs of the rules that have one (`shell-check`, `luau-types`,
//! `scene-check`): finding the program, making the Luau definitions, running it on many files at once, and
//! keeping what it said, faults included, so that a file that did not change does not run it again. A rule may
//! say that nothing is kept.

use crate::core::fingerprint::{Fingerprints, fingerprint, joined};
use crate::core::parallel::map_longest_first;
use crate::model::error::Error;
use crate::model::finding::LineFinding;
use crate::model::imports::joined_files;
use crate::model::source::Source;
use crate::model::tool::{SettingsFile, ToolOutput, ToolRule, resolve};
use crate::service::cache::Cache;
use crate::service::files::private_folder;
use crate::service::installed_copy::{InstalledCopy, InstalledProject};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// Folder of the tools, when the variable names one (tests give theirs); else `vendor/<platform>/` of the skill.
const VENDOR_VARIABLE: &str = "PLEAMAR_LINT_VENDOR";
/// The program of pleamar that writes the Luau definitions, when the variable names one; else searched in `PATH`.
const PLEAMAR_VARIABLE: &str = "PLEAMAR";
const FIX: &str = "run vendor/install.sh";
/// The program of pleamar, which no tools folder holds.
const ENGINE: &str = "pleamar";
const ENGINE_FIX: &str = "set PLEAMAR to a `pleamar` that works, or add it to PATH";

/// What a run of a tool needs besides its rule.
#[derive(Debug, Clone, Copy)]
pub struct Environment<'run> {
    /// Project root: the working folder of the tool.
    pub root: &'run Path,
    /// Every file of the project, sorted.
    pub project: &'run [String],
    /// Where outputs and definitions are kept.
    pub storage: &'run Cache,
    /// Whether outputs kept before may be used (`LINT_CACHE=0` turns it off).
    pub use_outputs: bool,
    /// Whether definitions made before may be used: outside a repository too, where no output is kept.
    pub use_definitions: bool,
    /// The fingerprints of the texts this run read.
    pub fingerprints: &'run Fingerprints<'run>,
    /// The folders that take another place once installed: the programs are then run on a copy where they have it.
    pub installed: &'run InstalledProject,
}

impl<'run> Environment<'run> {
    /// The copy of the project as it is once installed, if some folders take another place, and what a run in it needs.
    fn installed_copy(&self) -> Result<Option<(&'run InstalledCopy, Self)>, String> {
        let copy = self.installed.copy(self.root, self.project)?;
        Ok(copy.map(|copy| (copy, Self { root: &copy.root, project: &copy.project, ..*self })))
    }
}

/// The Luau definitions of a scene: their file and the fingerprint of its content, or why there are none.
pub type Definitions = Result<(PathBuf, String), String>;

/// The most files whose failure is told in full.
const TOLD: usize = 3;

/// What a run of a tool on many files says.
#[derive(Debug, Default)]
pub struct Judged {
    /// The findings, each with the index of its file.
    pub findings: Vec<(usize, LineFinding)>,
    /// Why some files are not judged; the others are.
    pub errors: Vec<Error>,
}

/// Makes the definitions of `scene`, or finds those kept. Takes seconds on a big scene: the caller
/// does it beside the other rules.
///
/// # Errors
///
/// When the program that writes them is missing or fails, or when they cannot be kept.
pub fn prepare(scene: &str, environment: &Environment<'_>) -> Definitions {
    let read_in = |environment, scene| definitions(scene, &mut Reader { environment, texts: BTreeMap::new() });
    match environment.installed_copy()? {
        None => read_in(*environment, scene),
        Some((copy, inside)) => {
            // The events and the facts of a scene are the same wherever it is.
            let place = copy.places(scene).next().unwrap_or(scene);
            read_in(inside, place).map_err(|message| copy.told(&message))
        }
    }
}

/// The findings of `tool` on `files`, each with the index of its file in `files`. `prepared`:
/// the definitions of the scene of the tool, when it has one ([`prepare`]).
///
/// # Errors
///
/// [`Error::Tool`] when the program is missing or cannot be run, or when the Luau definitions cannot be made. A file on
/// which it fails, or gives an output that cannot be read, is told in [`Judged::errors`].
pub fn run(
    rule: &str,
    tool: &dyn ToolRule,
    environment: &Environment<'_>,
    files: &[Source<'_>],
    prepared: Option<&Definitions>,
) -> Result<Judged, Error> {
    if files.is_empty() {
        return Ok(Judged::default());
    }
    let error = |message: String| Error::Tool { rule: rule.to_owned(), message };
    let name = tool.program();
    let (program, fix) = if name == ENGINE { (find_pleamar(), ENGINE_FIX) } else { (find_tool(name), FIX) };
    let broken = |message: String| error(format!("{message}; {fix}"));
    let program = program.ok_or_else(|| broken(format!("`{name}` not found")))?;
    let program_fingerprint = environment
        .storage
        .fingerprint_of_program(&program)
        .map_err(|read| broken(format!("`{}`: {read}", program.display())))?;
    let mut above = outside_configuration(environment.root, tool.configuration_names());
    let copy = environment.installed_copy().map_err(&error)?;
    let inside = copy.map_or(*environment, |(_, inside)| inside);
    if let Some((copy, _)) = copy {
        above.extend(outside_configuration(copy.folder(), tool.configuration_names()));
    }
    let runs = runs_of(files, copy.map(|(copy, _)| copy));
    let mut reader = Reader { environment: inside, texts: BTreeMap::new() };
    // The configuration the program finds above the project, kept in the key of every file.
    let outside = states_of(above);
    let definitions = prepared.cloned().transpose().map_err(&error)?;
    let definitions_path = definitions.as_ref().map(|(path, _)| path.display().to_string());
    let definitions_fingerprint = definitions.as_ref().map_or("", |(_, found)| found.as_str());

    let mut answers: Vec<(usize, ToolOutput)> = Vec::new();
    let mut pending: Vec<Pending> = Vec::new();
    // As a program gives it: without a symbolic link.
    let root = environment.root.canonicalize().unwrap_or_else(|_| environment.root.to_path_buf());
    let use_outputs = environment.use_outputs && tool.keeps_outputs();
    // What a program said in the copy, as the project names its files.
    let interpreted = |run: usize, output: &ToolOutput| {
        let index = runs.get(run).map_or(0, |run| run.file);
        let Some((copy, _)) = copy else { return tool.interpret_among(&root, index, files, output) };
        let named =
            ToolOutput { code: output.code, stdout: copy.told(&output.stdout), stderr: copy.told(&output.stderr) };
        tool.interpret_among(&root, index, files, &named)
    };
    for (index, source) in runs.iter().map(|run| &run.source).enumerate() {
        if !tool.runs_on(source.path, source.text) {
            continue;
        }
        let arguments = tool.arguments(source.path, source.text, definitions_path.as_deref());
        let mut parts = vec![
            "tool-output".to_owned(),
            program_fingerprint.clone(),
            tool.settings(),
            definitions_fingerprint.to_owned(),
            source.path.to_owned(),
            environment.fingerprints.of(source.path, source.text),
            tool.arguments(source.path, source.text, None).join("\u{1}"),
        ];
        parts.extend(outside.iter().cloned());
        for dependency in dependencies_of(tool, source, &mut reader) {
            let content = reader.read(&dependency).unwrap_or_default();
            let content = environment.fingerprints.of(&dependency, &content);
            parts.extend([dependency, content]);
        }
        let key = fingerprint(joined(&parts).as_bytes());
        let kept = use_outputs.then(|| environment.storage.output(&key)).flatten();
        match kept.filter(|output| interpreted(index, output).is_ok()) {
            Some(output) => answers.push((index, output)),
            None => pending.push((index, key, arguments)),
        }
    }

    // The time of a program follows the length of what it reads.
    let length = |(index, ..): &Pending| runs.get(*index).map_or(0, |run| run.source.text.len());
    let outputs = map_longest_first(&pending, length, |(_, _, arguments)| run_one(&program, inside.root, arguments));
    let mut new_keys = BTreeMap::new();
    for ((index, key, _), output) in pending.iter().zip(outputs) {
        let mut output = output.map_err(|message| broken(format!("`{name}`: {message}")))?;
        if let Some((copy, _)) = copy {
            // The copy has another name at each run: what is kept names the project.
            output.stdout = copy.at_the_root(&output.stdout);
            output.stderr = copy.at_the_root(&output.stderr);
        }
        new_keys.insert(*index, key);
        answers.push((*index, output));
    }
    // The first place of a file speaks before the others.
    answers.sort_by_key(|(index, _)| (runs.get(*index).is_some_and(|run| run.is_repeated), *index));
    let mut found: Vec<Found<'_>> = Vec::new();
    let mut failures = Vec::new();
    for (index, output) in answers {
        let place = runs.get(index).filter(|run| run.is_repeated).map(|run| run.source.path);
        match interpreted(index, &output) {
            Ok(findings) => {
                if let Some(key) = new_keys.get(&index).filter(|_| use_outputs) {
                    environment.storage.remember_output(key, &output);
                }
                add_new(&mut found, findings, place);
            }
            // The engine was found and answered: another one would not judge this scene better.
            Err(message) => {
                let message = message + &place.map_or(String::new(), at_place);
                failures.push(if name == ENGINE { error(message) } else { broken(message) });
            }
        }
    }
    let mut found: Vec<(usize, LineFinding)> = found.into_iter().map(Found::told).collect();
    // Asked of each file once: the first run of a file has its rank among the first runs.
    let first_runs: Vec<Source<'_>> = runs.iter().filter(|run| !run.is_repeated).map(|run| run.source).collect();
    found.extend(doubts_of_files(tool, inside.root, &first_runs));
    if failures.len() > TOLD {
        let others = failures.split_off(TOLD).len();
        failures.push(error(format!("files that could not be judged either: {others}")));
    }
    Ok(Judged { findings: found, errors: failures })
}

/// Each of the configuration files `paths`, then what it holds, for a key.
fn states_of(paths: Vec<PathBuf>) -> Vec<String> {
    let state_of = |path: PathBuf| {
        let state = std::fs::read(&path).map_or_else(|_| "absent".to_owned(), |bytes| fingerprint(&bytes));
        [path.display().to_string(), state]
    };
    paths.into_iter().flat_map(state_of).collect()
}

/// One file to give to a program, at one place.
struct Run<'run> {
    /// The index of the file among those of the rule.
    file: usize,
    source: Source<'run>,
    /// Whether the file is given at another place too, before this one.
    is_repeated: bool,
}

/// Each of `files` at its place, or at each place it takes in the `copy`.
fn runs_of<'run>(files: &[Source<'run>], copy: Option<&'run InstalledCopy>) -> Vec<Run<'run>> {
    let mut runs = Vec::new();
    for (file, &source) in files.iter().enumerate() {
        let Some(copy) = copy else {
            runs.push(Run { file, source, is_repeated: false });
            continue;
        };
        let places = copy.places(source.path).enumerate();
        runs.extend(places.map(|(rank, path)| Run { file, source: Source { path, ..source }, is_repeated: rank > 0 }));
    }
    runs
}

/// Where a fault is, when the first place of its file does not have it.
fn at_place(place: &str) -> String {
    format!(" (once installed as `{place}`)")
}

/// A finding, with the index of its file.
struct Found<'run> {
    file: usize,
    finding: LineFinding,
    /// Where the file was given, when it was given at another place before and the finding was not there.
    place: Option<&'run str>,
}

impl Found<'_> {
    fn told(self) -> (usize, LineFinding) {
        let mut finding = self.finding;
        finding.message.push_str(&self.place.map_or(String::new(), at_place));
        (self.file, finding)
    }
}

/// Adds `findings` to those `found` by the runs on other files, or at other places, without what they already say.
fn add_new<'run>(found: &mut Vec<Found<'run>>, findings: Vec<(usize, LineFinding)>, place: Option<&'run str>) {
    let known = found.len();
    for (file, finding) in findings {
        if !found.iter().take(known).any(|one| one.file == file && one.finding == finding) {
            found.push(Found { file, finding, place });
        }
    }
}

/// What `tool` asks of all its `files`, each settings file read once.
fn doubts_of_files(tool: &dyn ToolRule, root: &Path, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
    let root = absolute(root);
    let mut read_files: BTreeMap<PathBuf, SettingsFile> = BTreeMap::new();
    let mut read = |path: &Path| read_files.entry(path.to_path_buf()).or_insert_with(|| settings_file(path)).clone();
    tool.doubts_of_files(&root, files, &mut read)
}

fn settings_file(path: &Path) -> SettingsFile {
    if !path.is_file() {
        return SettingsFile::Absent;
    }
    std::fs::read(path)
        .map_or(SettingsFile::Unreadable, |bytes| SettingsFile::Text(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The files of the project, besides the file itself, that the result of `tool` on `source` depends on.
fn dependencies_of(tool: &dyn ToolRule, source: &Source<'_>, reader: &mut Reader<'_>) -> Vec<String> {
    let mut read = |path: &str| reader.read(path);
    tool.dependencies(source.path, source.text, &mut read)
}

/// What the cache declares that `tool` reads on `source`, besides the file itself: the files of the
/// project that its result depends on, as paths relative to the root, and the places where it looks for
/// a configuration file above the project (found or not), as absolute paths.
#[must_use]
pub fn declared_reads(tool: &dyn ToolRule, environment: &Environment<'_>, source: &Source<'_>) -> Vec<PathBuf> {
    let mut reader = Reader { environment: *environment, texts: BTreeMap::new() };
    let inside = dependencies_of(tool, source, &mut reader).into_iter().map(|path| environment.root.join(path));
    inside.chain(outside_configuration(environment.root, tool.configuration_names())).collect()
}

/// `folder` as an absolute path without links; as given when it cannot be found.
fn absolute(folder: &Path) -> PathBuf {
    std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf())
}

/// The places, in the folders above `root` up to `/`, where a program looks for each of `names`.
fn outside_configuration(root: &Path, names: &[&str]) -> Vec<PathBuf> {
    let root = absolute(root);
    root.ancestors().skip(1).flat_map(|folder| names.iter().map(|name| folder.join(name))).collect()
}

/// The files that the definitions of `scene` depend on: its `.plm` files, the scene and its logic.
#[must_use]
pub fn definitions_inputs(scene: &str, project: &[String]) -> Vec<String> {
    let logic = format!("{}.luau", scene.strip_suffix(".plm").unwrap_or(scene));
    project
        .iter()
        .filter(|path| {
            Path::new(path.as_str()).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("plm"))
                || path.as_str() == scene
                || **path == logic
        })
        .cloned()
        .collect()
}

/// Reads the files of the project, each once.
struct Reader<'run> {
    environment: Environment<'run>,
    texts: BTreeMap<String, Option<String>>,
}

impl Reader<'_> {
    /// The text of the file `path` of the project; `None` when it has no such file. One that git ignores counts: the
    /// programs read it all the same.
    fn read(&mut self, path: &str) -> Option<String> {
        if let Some(known) = self.texts.get(path) {
            return known.clone();
        }
        let full = self.environment.root.join(path);
        let text = Some(full)
            .filter(|full| full.is_file())
            .and_then(|full| std::fs::read(full).ok())
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        self.texts.insert(path.to_owned(), text.clone());
        text
    }
}

/// What the logic can do with a live document (`src/logic_luau.rs` of pleamar 0.9.0-exp.17), which
/// `pleamar --luau-types` does not declare. Each function tells how many views heard it.
const HTML_DEFINITIONS: &str = "
declare html: {
\tpost: (name: string, event: string, data: any?) -> number,
\ttheme: (name: string, theme: any) -> number,
\trestart: (name: string) -> number,
}
";

/// How `pleamar --luau-types` ends the declaration of `emit`, and the same with the row that the engine takes
/// after the data, and asks for when each row of a `for` has the event (`src/logic_luau.rs`: `emit`).
const EMIT_END: &str = "payload: any?): ()";
const EMIT_END_WITH_ROW: &str = "payload: any?, row: string?): ()";

/// `(file index, key, arguments)` of a file whose output is not already known.
type Pending = (usize, String, Vec<String>);

/// The definitions of `scene`: the file and the fingerprint of its content. Made again only when a
/// `.plm` file, the logic next to the scene or the program that writes them changed; at each run when the scene joins
/// a file that is not followed ([`add_joined`]).
fn definitions(scene: &str, reader: &mut Reader<'_>) -> Definitions {
    let program = find_pleamar().ok_or_else(|| {
        format!(
            "`pleamar` not found, needed for the definitions of `{scene}`: set {PLEAMAR_VARIABLE} or add it to PATH"
        )
    })?;
    let environment = reader.environment;
    let program_fingerprint = environment
        .storage
        .fingerprint_of_program(&program)
        .map_err(|error| format!("`{}`: {error}", program.display()))?;
    let mut parts = fixed_parts(&program_fingerprint, scene);
    let mut inputs = definitions_inputs(scene, environment.project);
    let is_followed = add_joined(scene, &mut inputs, reader);
    for path in inputs {
        let text = reader.read(&path).unwrap_or_default();
        let text = environment.fingerprints.of(&path, &text);
        parts.extend([path, text]);
    }
    let key = fingerprint(joined(&parts).as_bytes());
    let storage = environment.storage;
    if environment.use_definitions
        && is_followed
        && let Some(path) = storage.definitions(&key)
        && let Ok(text) = std::fs::read(&path)
    {
        return Ok((path, fingerprint(&text)));
    }
    let output = Command::new(&program)
        .arg("--luau-types")
        .arg(format!("./{scene}"))
        .current_dir(environment.root)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run `{}`: {error}", program.display()))?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(format!("`pleamar --luau-types {scene}` {}", ending(&output)));
    }
    let text = completed(&String::from_utf8_lossy(&output.stdout));
    let path = storage
        .remember_definitions(&key, &text)
        .ok_or_else(|| "cannot keep the definitions in the cache folder".to_owned())?;
    Ok((path, fingerprint(text.as_bytes())))
}

/// Adds to `inputs` the files that `scene` joins and that are not listed: git may ignore them. Whether all are known: an
/// installed library or a file outside the project is not looked for.
fn add_joined(scene: &str, inputs: &mut Vec<String>, reader: &mut Reader<'_>) -> bool {
    let mut is_followed = true;
    let mut seen = BTreeSet::from([scene.to_owned()]);
    let mut pending = vec![scene.to_owned()];
    while let Some(from) = pending.pop() {
        let text = reader.read(&from).unwrap_or_default();
        for path in joined_files(&text) {
            match resolve(&from, &path).filter(|_| !path.starts_with("lib:")) {
                Some(path) if seen.insert(path.clone()) => pending.push(path),
                Some(_) => {}
                None => is_followed = false,
            }
        }
    }
    let known: BTreeSet<String> = inputs.iter().cloned().collect();
    inputs.extend(seen.into_iter().filter(|path| !known.contains(path)));
    is_followed
}

/// How a program that failed ended, and the first line it said.
fn ending(output: &Output) -> String {
    let errors = String::from_utf8_lossy(&output.stderr);
    let first = errors.lines().find(|line| !line.trim().is_empty()).unwrap_or("no message");
    match (output.status.signal(), output.status.code()) {
        (Some(signal), _) => format!("was stopped by signal {signal}: {first}"),
        (None, Some(0)) => format!("wrote nothing: {first}"),
        _ => format!("failed: {first}"),
    }
}

/// The parts of the key of the definitions of `scene` besides the files it reads. What [`completed`] adds is one
/// of them: definitions kept by a lint that added something else are not taken.
fn fixed_parts(program_fingerprint: &str, scene: &str) -> Vec<String> {
    ["definitions", HTML_DEFINITIONS, EMIT_END_WITH_ROW, program_fingerprint, scene].map(str::to_owned).to_vec()
}

/// The definitions `text`, with what the engine leaves out: the functions of the live documents and the third
/// argument of `emit`. What it declares itself stays as it is.
fn completed(text: &str) -> String {
    let mut whole = String::with_capacity(text.len() + HTML_DEFINITIONS.len());
    for line in text.split_inclusive('\n') {
        let declared = line.trim_end();
        match declared.strip_suffix(EMIT_END).filter(|_| declared.starts_with("declare function emit(")) {
            Some(start) => whole.extend([start, EMIT_END_WITH_ROW, "\n"]),
            None => whole.push_str(line),
        }
    }
    if !text.lines().any(|line| line.starts_with("declare html:")) {
        whole.push_str(HTML_DEFINITIONS);
    }
    whole
}

/// One run: no shell, the arguments are given one by one.
fn run_one(program: &Path, root: &Path, arguments: &[String]) -> Result<ToolOutput, String> {
    let output = Command::new(program)
        .args(arguments)
        .current_dir(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("cannot run it: {error}"))?;
    Ok(ToolOutput {
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// The program that compiles Luau, for `--same-logic`.
#[derive(Debug)]
pub struct Compiler {
    program: PathBuf,
    folder: PathBuf,
}

impl Compiler {
    /// Finds `luau-compile` and makes a private folder for the sources given to it.
    ///
    /// # Errors
    ///
    /// The program or the folder missing.
    pub fn find() -> Result<Self, String> {
        let program = find_tool("luau-compile").ok_or_else(|| format!("`luau-compile` not found; {FIX}"))?;
        let folder = private_folder("compile").map_err(|error| format!("cannot make a temporary folder: {error}"))?;
        Ok(Self { program, folder })
    }

    /// The instructions of `source`, one per line.
    ///
    /// # Errors
    ///
    /// The program not running, refusing the source or saying nothing.
    pub fn instructions(&self, source: &str) -> Result<Vec<String>, String> {
        let file = self.folder.join("source.luau");
        std::fs::write(&file, source).map_err(|error| format!("`{}`: {error}", file.display()))?;
        let arguments = ["--text", "-O1", "-g0"].map(str::to_owned).into_iter();
        let arguments: Vec<String> = arguments.chain([file.display().to_string()]).collect();
        let output = run_one(&self.program, &self.folder, &arguments)?;
        let lines: Vec<String> =
            output.stdout.lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect();
        if output.code != Some(0) || lines.is_empty() {
            let said = format!("{}{}", output.stderr, output.stdout);
            let first = said.lines().find(|line| !line.trim().is_empty()).unwrap_or("no output");
            return Err(format!("`luau-compile` failed: {first}"));
        }
        Ok(lines)
    }
}

impl Drop for Compiler {
    fn drop(&mut self) {
        // A folder left in the temporary folder is harmless: nothing to report.
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The tool `name`: in the tools folder, else in `PATH`.
fn find_tool(name: &str) -> Option<PathBuf> {
    let folders = std::env::var_os(VENDOR_VARIABLE).map_or_else(vendor_folders, |folder| vec![PathBuf::from(folder)]);
    folders.into_iter().map(|folder| folder.join(name)).find(|own| own.is_file()).or_else(|| in_path(name))
}

/// The `vendor/<platform>/` folders of the skill: next to where this program was built, and, for a
/// program downloaded into the skill folder, next to where it runs.
fn vendor_folders() -> Vec<PathBuf> {
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let running = std::env::current_exe().ok().and_then(|program| skill_folder(&program));
    let built = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    running.into_iter().chain([built]).map(|folder| folder.join("vendor").join(&platform)).collect()
}

/// The skill folder of a program that is at `<skill>/target/release/`; none for one placed elsewhere.
fn skill_folder(program: &Path) -> Option<PathBuf> {
    let release = program.parent().filter(|folder| folder.ends_with("target/release"))?;
    release.ancestors().nth(2).map(Path::to_path_buf)
}

fn find_pleamar() -> Option<PathBuf> {
    match std::env::var_os(PLEAMAR_VARIABLE) {
        Some(path) if !path.is_empty() => Some(PathBuf::from(path)).filter(|found| found.is_file()),
        _ => in_path(ENGINE),
    }
}

fn in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths).map(|folder| folder.join(name)).find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_downloaded_program_finds_the_skill_folder_only_from_target_release() {
        let found = skill_folder(Path::new("/skills/lint/target/release/pleamar-lint"));
        assert_eq!(found, Some(PathBuf::from("/skills/lint")));
        assert_eq!(skill_folder(Path::new("/home/someone/.local/bin/pleamar-lint")), None);
    }

    #[test]
    fn parts_of_a_key_cannot_run_into_each_other() {
        let one = joined(&["a\nb".to_owned(), "c".to_owned()]);
        let other = joined(&["a".to_owned(), "b\nc".to_owned()]);
        assert_ne!(one, other);
    }

    #[test]
    fn what_the_engine_leaves_out_is_added_and_is_part_of_the_key() {
        let whole = completed("-- Its events.\ndeclare function emit(name: \"a\" | \"b\", payload: any?): ()\n");
        assert!(
            whole.contains("\ndeclare function emit(name: \"a\" | \"b\", payload: any?, row: string?): ()\n"),
            "{whole}"
        );
        assert!(whole.ends_with(HTML_DEFINITIONS), "{whole}");
        assert_eq!(completed(&whole), whole, "declared by the engine: nothing changes");
        let parts = fixed_parts("program", "menu.plm");
        assert!([HTML_DEFINITIONS, EMIT_END_WITH_ROW].iter().all(|added| parts.iter().any(|part| part == added)));
    }
}
