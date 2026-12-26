//! How the files of `src/` hang together: no file depends on itself through others, and
//! `model/facts/` (what the files of a project declare, cite and link) never uses `model/rules/`.
//!
//! The files are read as text, like in `tests/layers.rs`: the paths starting with `crate::`,
//! `super::`, `self::` or the name of a declared child module, comments included. What a folder
//! declares of its own files (`mod x;`, `pub use x::…`) is not a use, and a name taken through
//! such a facade is a use of the file that defines it.

#[path = "common/paths.rs"]
mod paths;

use paths::{is_ident, rust_files, source, starts_of, use_tree};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

/// A module path: the names from the root of the crate.
type Module = Vec<String>;

/// What each file uses, by file.
type Uses = BTreeMap<String, BTreeSet<String>>;

struct File {
    name: String,
    module: Module,
    text: String,
    children: BTreeSet<String>,
    /// The statements that only hand on what a child declares, as byte ranges.
    facades: Vec<(usize, usize)>,
}

fn module_of(name: &str) -> Module {
    let stem = name.strip_suffix(".rs").unwrap_or(name);
    let mut module: Module = stem.split('/').map(str::to_owned).collect();
    if module.last().is_some_and(|last| last == "mod") || module == ["lib"] {
        module.pop();
    }
    module
}

/// The name of the module that `line` declares, and whether its body follows.
fn declared(line: &str) -> Option<(&str, bool)> {
    let line = line.trim();
    let line = match line.strip_prefix("pub") {
        Some(rest) => {
            rest.trim_start().strip_prefix('(').map_or(rest, |scope| scope.split_once(')').map_or("", |found| found.1))
        }
        None => line,
    };
    let rest = line.trim_start().strip_prefix("mod ")?;
    rest.strip_suffix(';').map(|name| (name, false)).or_else(|| rest.strip_suffix('{').map(|name| (name.trim(), true)))
}

/// Byte offset of each line of `text`, with the line.
fn lines_of(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0, |at, line| {
        let start = *at;
        *at += line.len();
        Some((start, line))
    })
}

/// The modules written inside `text` that hold the byte `place`: `cargo fmt` closes each one with
/// a brace at the indentation that opens it.
fn inline_modules(text: &str, place: usize) -> Module {
    let mut open: Vec<(usize, &str)> = Vec::new();
    for (at, line) in lines_of(text) {
        if at > place {
            break;
        }
        let indentation = line.len() - line.trim_start().len();
        if let Some((name, true)) = declared(line) {
            open.push((indentation, name));
        } else if line.trim_end().trim_start() == "}" && open.last().is_some_and(|last| last.0 == indentation) {
            open.pop();
        }
    }
    open.into_iter().map(|(_, name)| name.to_owned()).collect()
}

fn read(name: String, text: String) -> File {
    let children: BTreeSet<String> =
        text.lines().filter_map(declared).filter(|found| !found.1).map(|found| found.0.to_owned()).collect();
    let facades = lines_of(&text)
        .filter(|(_, line)| {
            let is_public = line.starts_with("pub ") || line.starts_with("pub(");
            let path = line.split_once("use ").map(|found| found.1.trim_start_matches("self::"));
            is_public && path.and_then(|path| path.split_once("::")).is_some_and(|found| children.contains(found.0))
        })
        .map(|(at, _)| (at, text.get(at..).and_then(|rest| rest.find(';')).map_or(text.len(), |end| at + end)))
        .collect();
    File { module: module_of(&name), name, text, children, facades }
}

/// The names each facade hands on, with the module that defines them.
fn facade_names(files: &[File]) -> BTreeMap<(Module, String), Module> {
    let mut names = BTreeMap::new();
    for file in files {
        for &(start, end) in &file.facades {
            let statement = file.text.get(start..end).unwrap_or_default();
            let is_plain = !statement.contains('*') && !statement.contains(" as ");
            assert!(is_plain, "{}: a facade that renames or takes everything is not read here", file.name);
            let path = statement.split_once("use ").map_or("", |found| found.1.trim_start_matches("self::"));
            for mut found in use_tree(path) {
                let Some(name) = found.pop() else { continue };
                let target = [file.module.clone(), found].concat();
                names.insert((file.module.clone(), name), target);
            }
        }
    }
    names
}

/// The file that the path `segments`, written from `base`, names.
fn resolved<'files>(
    base: &[String],
    segments: &[String],
    modules: &BTreeMap<&Module, &'files str>,
    facades: &BTreeMap<(Module, String), Module>,
) -> Option<&'files str> {
    let mut module = base.to_vec();
    for segment in segments {
        if let Some(target) = facades.get(&(module.clone(), segment.clone())) {
            module.clone_from(target);
            continue;
        }
        module.push(segment.clone());
        if !modules.contains_key(&module) {
            module.pop();
            break;
        }
    }
    // A module written inside a file belongs to that file.
    loop {
        if let Some(&name) = modules.get(&module) {
            return Some(name);
        }
        module.pop()?;
    }
}

/// What each of `sources` (name from `src/`, text) uses of the others.
fn uses(sources: Vec<(String, String)>) -> Uses {
    let files: Vec<File> = sources.into_iter().map(|(name, text)| read(name, text)).collect();
    let modules: BTreeMap<&Module, &str> = files.iter().map(|file| (&file.module, file.name.as_str())).collect();
    let facades = facade_names(&files);
    let mut all = Uses::new();
    for file in &files {
        let used = all.entry(file.name.clone()).or_default();
        let roots = ["crate", "super", "self"].into_iter().chain(file.children.iter().map(String::as_str));
        for root in roots {
            let prefix = format!("{root}::");
            for at in starts_of(&file.text, &prefix) {
                let before = file.text.get(..at).unwrap_or_default();
                let is_inside_a_path = before.ends_with(':');
                let is_a_visibility = before.ends_with("pub(in ");
                let is_a_facade = file.facades.iter().any(|&(start, end)| (start..end).contains(&at));
                if is_inside_a_path || is_a_visibility || is_a_facade {
                    continue;
                }
                let here = [file.module.clone(), inline_modules(&file.text, at)].concat();
                for mut path in use_tree(file.text.get(at + prefix.len()..).unwrap_or_default()) {
                    let base = match root {
                        "crate" => Module::new(),
                        "self" => here.clone(),
                        "super" => {
                            let mut base = here.clone();
                            base.pop();
                            while path.first().is_some_and(|first| first == "super") {
                                path.remove(0);
                                base.pop();
                            }
                            base
                        }
                        child => [here.clone(), vec![child.to_owned()]].concat(),
                    };
                    if let Some(target) = resolved(&base, &path, &modules, &facades)
                        && target != file.name
                    {
                        used.insert(target.to_owned());
                    }
                }
            }
        }
    }
    for file in &files {
        for name in handed_on_and_used(file) {
            let segments = [name];
            if let Some(target) = resolved(&file.module, &segments, &modules, &facades)
                && target != file.name
            {
                all.entry(file.name.clone()).or_default().insert(target.to_owned());
            }
        }
    }
    all
}

/// The names a file hands on from its children and also names in its own code.
fn handed_on_and_used(file: &File) -> BTreeSet<String> {
    let names: BTreeSet<String> = file
        .facades
        .iter()
        .filter_map(|&(start, end)| file.text.get(start..end))
        .flat_map(|statement| use_tree(statement.split_once("use ").map_or("", |found| found.1)))
        .filter_map(|mut path| path.pop())
        .collect();
    let code: Vec<&str> = lines_of(&file.text)
        .filter(|(at, line)| {
            !line.trim_start().starts_with("//") && !file.facades.iter().any(|&(start, end)| (start..end).contains(at))
        })
        .map(|(_, line)| line)
        .collect();
    let written: BTreeSet<&str> = code.iter().flat_map(|line| line.split(|letter| !is_ident(letter))).collect();
    names.into_iter().filter(|name| written.contains(name.as_str())).collect()
}

/// Every file that `start` uses, directly or through others.
fn reached<'uses>(uses: &'uses Uses, start: &str) -> BTreeSet<&'uses str> {
    let mut found = BTreeSet::new();
    let mut left: Vec<&str> = vec![start];
    while let Some(name) = left.pop() {
        for used in uses.get(name).into_iter().flatten() {
            if found.insert(used.as_str()) {
                left.push(used);
            }
        }
    }
    found
}

/// The groups of files that each depend on all the others of their group.
fn loops(uses: &Uses) -> BTreeSet<Vec<&str>> {
    let reach: BTreeMap<&str, BTreeSet<&str>> = uses.keys().map(|name| (name.as_str(), reached(uses, name))).collect();
    reach
        .iter()
        .filter(|(name, found)| found.contains(*name))
        .map(|(name, found)| {
            let back = |other: &&str| reach.get(other).is_some_and(|theirs| theirs.contains(name));
            found.iter().copied().filter(back).collect()
        })
        .collect()
}

fn source_uses() -> Uses {
    let mut files = Vec::new();
    rust_files(&source(), &mut files);
    let sources = files
        .iter()
        // The binary is a crate of its own: nothing uses it.
        .filter(|path| path.file_name().is_none_or(|name| name != "main.rs"))
        .map(|path| {
            let name = path.strip_prefix(source()).unwrap().display().to_string();
            (name, fs::read_to_string(path).unwrap())
        })
        .collect();
    uses(sources)
}

#[test]
fn no_file_depends_on_itself() {
    let uses = source_uses();
    let found = loops(&uses);
    let faults: Vec<String> = found
        .iter()
        .map(|group| {
            let inside = |name: &&str| {
                let within: Vec<&str> =
                    uses[*name].iter().map(String::as_str).filter(|other| group.contains(other)).collect();
                format!("  {name} uses {}", within.join(", "))
            };
            format!("loop:\n{}", group.iter().map(inside).collect::<Vec<_>>().join("\n"))
        })
        .collect();
    assert!(faults.is_empty(), "files depend on themselves:\n{}", faults.join("\n"));
}

/// The judged files are read in one place, on several cores and once. The two others named here read
/// the configuration and the map given to `--rename`.
#[test]
fn one_file_reads_the_judged_files() {
    let mut files = Vec::new();
    rust_files(&source().join("controller"), &mut files);
    let mut naming: Vec<String> = files
        .iter()
        .filter(|path| fs::read_to_string(path).unwrap().contains("read_text("))
        .map(|path| path.strip_prefix(source()).unwrap().display().to_string())
        .collect();
    naming.sort();
    assert_eq!(naming, ["controller/reading.rs", "controller/rename.rs", "controller/runner.rs"]);
    assert_eq!(fs::read_to_string(source().join("controller/runner.rs")).unwrap().matches("read_text(").count(), 1);
}

/// The library that reads Luau stays behind one file, so that replacing it touches no other.
#[test]
fn one_file_names_the_luau_library() {
    let mut files = Vec::new();
    rust_files(&source(), &mut files);
    let naming: Vec<String> = files
        .iter()
        .filter(|path| fs::read_to_string(path).unwrap().contains("full_moon"))
        .map(|path| path.strip_prefix(source()).unwrap().display().to_string())
        .collect();
    assert_eq!(naming, ["core/luau/tree.rs"]);
}

#[test]
fn facts_never_use_rules() {
    let uses = source_uses();
    let facts: Vec<(&String, &BTreeSet<String>)> =
        uses.iter().filter(|(name, _)| name.starts_with("model/facts/")).collect();
    assert!(!facts.is_empty(), "no file in src/model/facts");
    let faults: Vec<String> = facts
        .iter()
        .flat_map(|(name, used)| {
            used.iter().filter(|used| used.starts_with("model/rules/")).map(move |used| format!("{name} uses {used}"))
        })
        .collect();
    assert!(faults.is_empty(), "facts use rules:\n{}", faults.join("\n"));
}

/// The output writes what it is given: it never asks the controller for anything.
#[test]
fn view_never_uses_controller() {
    let uses = source_uses();
    let view: Vec<(&String, &BTreeSet<String>)> = uses.iter().filter(|(name, _)| name.starts_with("view/")).collect();
    assert!(!view.is_empty(), "no file in src/view");
    let faults: Vec<String> = view
        .iter()
        .flat_map(|(name, used)| {
            used.iter().filter(|used| used.starts_with("controller/")).map(move |used| format!("{name} uses {used}"))
        })
        .collect();
    assert!(faults.is_empty(), "view uses controller:\n{}", faults.join("\n"));
}

#[test]
fn detector_sees_loops_through_every_form_of_path() {
    let sources = |pairs: &[(&str, &str)]| pairs.iter().map(|&(name, text)| (name.into(), text.into())).collect();
    let found = uses(sources(&[
        ("lib.rs", "pub mod a;\npub mod b;\npub mod c;\n"),
        ("a/mod.rs", "mod one;\nmod two;\npub use one::Thing;\npub(in crate::a) use two::{\n    Other,\n};\n"),
        ("a/one.rs", "use crate::{\n    // The first.\n    b::{self, B}, /* and */\n    c,\n};\n"),
        ("a/two.rs", "#[cfg(test)]\nmod tests {\n    use super::*;\n    use super::super::Thing;\n}\n"),
        ("b.rs", "/// See [`super::a::Other`].\nfn f() {}\n"),
        ("c.rs", "use crate::a::Thing as Renamed;\nother_crate::b::x();\n$crate::b::y();\n"),
    ]));
    let shown = |name: &str| found[name].iter().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(shown("lib.rs"), Vec::<&str>::new());
    assert_eq!(shown("a/mod.rs"), Vec::<&str>::new());
    assert_eq!(shown("a/one.rs"), ["b.rs", "c.rs"]);
    assert_eq!(shown("a/two.rs"), ["a/one.rs"]);
    assert_eq!(shown("b.rs"), ["a/two.rs"]);
    assert_eq!(shown("c.rs"), ["a/one.rs"]);
    let group = vec!["a/one.rs", "a/two.rs", "b.rs", "c.rs"];
    assert_eq!(loops(&found), BTreeSet::from([group]));
    // A folder that uses a file of its own, which uses the folder.
    let own = uses(sources(&[
        ("a/mod.rs", "mod one;\nconst N: u8 = 1;\nfn f() { one::g() }\n"),
        ("a/one.rs", "use super::N;\npub fn g() {}\n"),
    ]));
    assert_eq!(loops(&own), BTreeSet::from([vec!["a/mod.rs", "a/one.rs"]]));
    let own_path =
        uses(sources(&[("a/mod.rs", "mod one;\nfn f() { self::one::g() }\n"), ("a/one.rs", "pub fn g() {}\n")]));
    assert_eq!(own_path["a/mod.rs"], BTreeSet::from(["a/one.rs".to_owned()]));
    let handed_on = uses(sources(&[
        ("a/mod.rs", "mod one;\npub use one::Thing;\nstruct Holder(Thing);\n"),
        ("a/one.rs", "use super::Holder;\npub struct Thing;\n"),
    ]));
    assert_eq!(loops(&handed_on), BTreeSet::from([vec!["a/mod.rs", "a/one.rs"]]));
}

/// The facts of a scene are read in one place: the rules that judge names only judge them.
#[test]
fn name_rules_do_not_cut_scenes() {
    let rules = source().join("model/rules");
    assert!(!rules.join("scene_names.rs").exists());
    for name in ["captured_name", "unsent_event", "undeclared_write", "unused_name"] {
        let text = fs::read_to_string(rules.join(format!("{name}.rs"))).unwrap();
        for cut in ["split_tokens", "core::plm", "statements("] {
            assert!(!text.contains(cut), "{name} cuts scenes with {cut}");
        }
    }
}

/// The logic of a project is read in one place: the rules that judge it take its blocks and the
/// bounds of its pieces from the facts, and do not cut Luau themselves.
#[test]
fn logic_rules_do_not_cut_luau() {
    let rules = source().join("model/rules");
    assert!(!rules.join("luau_blocks.rs").exists());
    let mut files = Vec::new();
    rust_files(&rules, &mut files);
    // The list of the rules is no rule.
    files.retain(|path| *path != rules.join("mod.rs"));
    assert!(files.len() > 20, "only {} rules read", files.len());
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for line in text.lines().filter(|line| line.contains("core::luau")) {
            let is_allowed = line.contains("core::luau::tree::") || line.contains("core::luau_mode");
            assert!(is_allowed, "{} cuts Luau: {line}", path.display());
        }
    }
}

/// A scene or a Luau file is cut in `core/` and `model/facts/`, and for `model/fix.rs`,
/// `model/proof.rs` and the list of the rules: what concludes takes what they read.
#[test]
fn only_the_readers_cut_files() {
    const CUTS: [&str; 9] = [
        "split_tokens",
        "split_words",
        "statements(",
        "bracketed",
        "between_commas",
        "plm::tokens",
        "plm::{tokens",
        "luau::pieces",
        "luau::runs",
    ];
    let mut files = Vec::new();
    rust_files(&source(), &mut files);
    let mut faults = Vec::new();
    for path in files {
        let name = path.strip_prefix(source()).unwrap().display().to_string();
        let is_reader = ["core/", "model/facts/"].iter().any(|folder| name.starts_with(folder))
            || ["model/fix.rs", "model/proof.rs", "model/rules/mod.rs"].contains(&name.as_str());
        if is_reader {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        faults.extend(CUTS.iter().filter(|cut| text.contains(**cut)).map(|cut| format!("{name} cuts with {cut}")));
    }
    assert!(faults.is_empty(), "files are cut outside their readers:\n{}", faults.join("\n"));
}
