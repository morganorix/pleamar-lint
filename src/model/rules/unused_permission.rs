//! `unused-permission`: a `permissions` block allows a program, a service or a variable that neither
//! the logic nor the scene names: whoever takes over that logic may still use it (CWE-250). The
//! engine says the opposite, a permission that is missing.
//!
//! Only questions, one by block. A name counts as used as soon as a text or a name of the logic holds
//! it, whatever function receives it: the functions of the project need not be declared here. The
//! `hosts` are not checked. A program that a script of `sh -c` starts needs no permission: only `sh` does.

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::links::{Links, engine_library};
use crate::model::facts::luau_code::{LuauCode, content, is_name};
use crate::model::facts::requires::Requires;
use crate::model::facts::said::{Allowed, Said};
use crate::model::finding::LineFinding;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "unused-permission";

/// The functions of the engine that start a program.
const RUNNERS: [&str; 2] = ["run", "spawn"];

/// The services that a scene uses by a name of the engine, without a `service`.
const SHOWN: [(&str, &str); 2] = [("camera.on", "camera"), ("screen.on", "screen")];

/// The tables of the engine that use a service of another name.
const TABLES: [(&str, &str); 1] = [("canvas", "files")];

/// `audio` for `audio.volume`, `say` for `say:bar`.
fn service_of(name: &str) -> &str {
    name.split(['.', ':']).next().unwrap_or(name)
}

/// What the logic at `index` of `code` names: a text, without its quotes, or a name that is no field.
fn named<'text>(code: &LuauCode<'text>, index: usize) -> Option<&'text str> {
    let word = code.text(index);
    content(word)
        .or_else(|| word.strip_prefix('`').map(|rest| rest.trim_end_matches('`')))
        .or_else(|| (is_name(word) && !code.is_field(index)).then_some(word))
}

/// Whether `word`, that the logic names, uses `allowed`.
fn is_use(word: &str, allowed: &Allowed) -> bool {
    match allowed.kind.as_str() {
        "run" => {
            // `run: "node tools/usage.js"` allows one script of `node`.
            let program = allowed.name.split_whitespace().next().unwrap_or_default();
            word.strip_prefix(program).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
                || word.strip_suffix(program).is_some_and(|folder| folder.ends_with('/'))
        }
        "services" => {
            let service = service_of(&allowed.name);
            service_of(word) == service || TABLES.contains(&(word, service))
        }
        "env" => word == allowed.name,
        _ => true,
    }
}

/// Whether the call of `code` at `index` gives the engine a name that is not written there, for a
/// permission of the kind `kind`.
fn is_computed(code: &LuauCode<'_>, index: usize, kind: &str) -> bool {
    let word = code.text(index);
    let called = match kind {
        "run" if RUNNERS.contains(&word) && !code.is_field(index) && code.before(index) != "function" => index,
        "services" if word == "sys" && code.text(index + 1) == "." => index + 2,
        _ => return false,
    };
    code.text(called + 1) == "(" && code.text(called + 2) != ")" && content(code.text(called + 2)).is_none()
}

/// The path of the file `file` of `reads`.
fn path_of<'files>(reads: &[Arc<ReadFile<'files>>], file: usize) -> &'files str {
    reads.get(file).map_or("", |read| read.source().path)
}

/// The files of the rule, read, and how they are joined.
struct Project<'run, 'files> {
    links: &'run Links<'files>,
    reads: &'run [Arc<ReadFile<'files>>],
    requires: BTreeMap<usize, Vec<usize>>,
    /// The logics that ask for a module not found, or whose name is not written.
    lost: BTreeSet<usize>,
    maps: &'run Maps<'files>,
}

/// Where a permission may be used.
#[derive(Default)]
struct Reached<'files> {
    scenes: BTreeSet<usize>,
    logics: BTreeSet<usize>,
    /// The first file that could not be read.
    unread: Option<&'files str>,
}

impl<'run, 'files> Project<'run, 'files> {
    fn new(links: &'run Links<'files>, reads: &'run [Arc<ReadFile<'files>>], maps: &'run Maps<'files>) -> Self {
        let scenes = (0..reads.len()).filter(|&file| extension(path_of(reads, file)) == Some("plm"));
        let starts: Vec<usize> = scenes.filter_map(|scene| links.number(&logic_path(path_of(reads, scene))?)).collect();
        let found = Requires::new(links, reads, &starts);
        let mut requires: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for link in &found.links {
            requires.entry(link.from).or_default().push(link.to);
        }
        let lost = found.missing.iter().map(|one| one.file).chain(found.unread).collect();
        Self { links, reads, requires, lost, maps }
    }

    fn path(&self, file: usize) -> &'files str {
        path_of(self.reads, file)
    }

    fn said(&self, file: usize) -> Option<&'run Said> {
        let read = self.reads.get(file)?;
        (extension(read.source().path) == Some("plm")).then(|| read.said())
    }

    /// The paths of what `scene` joins and mounts, and whether each brings its text here.
    fn paths(&self, scene: usize) -> impl Iterator<Item = (&'run str, bool)> {
        let said = self.said(scene);
        let joins = said.into_iter().flat_map(|said| &said.joins);
        let joins = joins.map(|one| (one.path.as_str(), one.head != "uses" && !one.is_scene));
        joins.chain(said.into_iter().flat_map(|said| &said.mounts).map(|(path, _)| (path.as_str(), false)))
    }

    /// `scene`, and the scenes that bring its text into theirs: they share its permissions. Those of
    /// a library are its own.
    fn hosts(&self, scene: usize) -> Vec<usize> {
        if self.said(scene).is_some_and(|said| said.library.is_some()) {
            return vec![scene];
        }
        self.links.follow(scene, |brought| {
            (0..self.reads.len()).filter(move |&file| {
                let mut paths = self.paths(file).filter(|(_, is_brought)| *is_brought);
                paths.any(|(path, _)| self.links.found(file, path).contains(&brought))
            })
        })
    }

    /// The files that may use the permissions of `scene`.
    fn reached(&self, scene: usize) -> Reached<'run>
    where
        'files: 'run,
    {
        let mut reached = Reached::default();
        for host in self.hosts(scene) {
            reached.scenes.extend(self.links.closure(host, |file| self.paths(file).map(|(path, _)| path)));
            let Some(path) = logic_path(self.path(host)) else { continue };
            if let Some(start) = self.links.number(&path) {
                let next = |file: usize| self.requires.get(&file).into_iter().flatten().copied();
                reached.logics.extend(self.links.follow(start, next));
            } else if self.maps.is_unread_file(NAME, &path) {
                reached.unread = Some(self.path(host));
            }
        }
        // A module that cannot be followed may be any of them.
        if !reached.logics.is_disjoint(&self.lost) {
            reached.logics = logic(self.reads).into_iter().map(|(file, _)| file).collect();
        }
        let is_lost =
            |file: usize, path: &str| engine_library(path).is_none() && self.links.found(file, path).is_empty();
        let lost = reached.scenes.iter().flat_map(|&file| self.paths(file).map(move |(path, _)| (file, path)));
        reached.unread =
            reached.unread.or(lost.filter(|&(file, path)| is_lost(file, path)).map(|(_, path)| path).next());
        reached
    }

    fn is_used(&self, allowed: &Allowed, reached: &Reached<'_>) -> bool {
        let is_shown = |said: &Said| {
            let service = service_of(&allowed.name);
            said.services.iter().any(|one| service_of(one) == service)
                || said.cited.iter().any(|(word, _)| SHOWN.contains(&(word.as_str(), service)))
        };
        let in_scene = |&file: &usize| self.said(file).is_some_and(is_shown);
        let in_logic = |&file: &usize| {
            let Some(code) = self.reads.get(file).map(|read| read.code()) else { return false };
            (0..code.count()).filter_map(|index| named(code, index)).any(|word| is_use(word, allowed))
        };
        (allowed.kind == "services" && reached.scenes.iter().any(in_scene)) || reached.logics.iter().any(in_logic)
    }

    /// The first line that gives the engine a name computed by the logic, for one of `kinds`.
    fn computed(&self, kinds: &BTreeSet<&str>, reached: &Reached<'_>) -> Option<String> {
        reached.logics.iter().find_map(|&file| {
            let code = self.reads.get(file)?.code();
            let index = (0..code.count()).find(|&index| kinds.iter().any(|kind| is_computed(code, index, kind)))?;
            Some(format!("{}:{}", self.path(file), code.line(index)))
        })
    }

    /// The question about the permissions of `block`, in the file `scene`, that nothing names.
    fn question(&self, scene: usize, block: &[Allowed]) -> Option<LineFinding> {
        let reached = self.reached(scene);
        let unused: Vec<&Allowed> = block.iter().filter(|allowed| !self.is_used(allowed, &reached)).collect();
        let first = unused.first()?;
        let names: Vec<String> = unused.iter().map(|one| format!("`{}: \"{}\"`", one.kind, one.name)).collect();
        let kinds = unused.iter().map(|one| one.kind.as_str()).collect();
        let names = names.join(", ");
        let head = format!("nothing seems to use what is allowed here: {names}");
        let message = if let Some(place) = self.computed(&kinds, &reached) {
            format!("{head}; `{place}` computes a name, which cannot be read: is it one of these?")
        } else if let Some(path) = reached.unread {
            format!("{head}; `{path}` could not be read whole: does it use them?")
        } else {
            format!("{head}: what is it for? Allow only what is used")
        };
        Some(LineFinding::doubt(first.line, message))
    }
}

/// The logic beside the scene `path`.
fn logic_path(path: &str) -> Option<String> {
    Some(format!("{}luau", path.strip_suffix("plm")?))
}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct UnusedPermission;

impl Configurable for UnusedPermission {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for UnusedPermission {
    fn several_files(&self) -> bool {
        true
    }

    fn cache_inputs(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for UnusedPermission {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let links = Links::new(files);
        let project = Project::new(&links, &reads, maps);
        let scenes = (0..reads.len()).filter_map(|file| Some((file, project.said(file)?)));
        let blocks = scenes.flat_map(|(file, said)| said.permissions.iter().map(move |block| (file, block)));
        blocks.filter_map(|(file, block)| Some((file, project.question(file, block)?))).collect()
    }
}
