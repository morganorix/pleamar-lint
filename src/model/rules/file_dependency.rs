//! `file-dependency`: how files join each other. A `require` that finds no file, Luau files that
//! require each other in a circle and an import that serves no scene are faults; folders that depend
//! on each other, when no circle of files says it already, are a doubt; so are a Luau file that
//! nothing loads, and the file of an image that is not there: the engine says nothing of either.
//!
//! What the engine refuses (an `import` or an `include` that finds no file or goes in a circle) and
//! what `luau-types` says (a `require` never used) are left to them.

use crate::core::path::extension;
use crate::core::plm::{Token, is_mark, name_of, written};
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::links::Links;
use crate::model::facts::requires::{Missing, Requires, is_module_name, module_file};
use crate::model::finding::LineFinding;
use crate::model::imports::unused_imports;
use crate::model::layers::{Below, FileLink, Folder, folders, layers, shortest};
use crate::model::maps::Maps;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::rules::common::{file_link, links_of, require_links, scene_files};
use crate::model::source::Source;
use crate::model::structure::Construction;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "file-dependency";

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct FileDependency;

impl Configurable for FileDependency {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// Files that lead back to the first one.
struct Circle<'files> {
    /// The link that closes it.
    link: FileLink<'files>,
    /// The files, from the one that writes the link.
    files: Vec<&'files str>,
}

/// The circles of `links`, each on its first link in the order of the paths, which is then left out:
/// what remains has no circle.
fn circles<'files>(links: &[FileLink<'files>]) -> Vec<Circle<'files>> {
    let mut left: Vec<FileLink<'files>> = links.to_vec();
    // A file that nothing calls, or that calls nothing, is on no circle.
    loop {
        let before = left.len();
        let callers: BTreeSet<&str> = left.iter().map(|link| link.from).collect();
        let called: BTreeSet<&str> = left.iter().map(|link| link.to).collect();
        left.retain(|link| called.contains(link.from) && callers.contains(link.to));
        if left.len() == before {
            break;
        }
    }
    left.sort_by_key(|link| (link.from, link.line, link.to));
    let mut below = Below::new();
    for link in &left {
        below.entry(link.from).or_default().insert(link.to);
    }
    let mut found = Vec::new();
    for link in left {
        // The same file asked for twice is one step.
        if !below.get(link.from).is_some_and(|called| called.contains(link.to)) {
            continue;
        }
        let Some(mut files) = shortest(&below, link.to, link.from, &BTreeSet::new()) else { continue };
        files.rotate_right(1);
        found.push(Circle { link, files });
        if let Some(called) = below.get_mut(link.from) {
            called.remove(link.to);
        }
    }
    found
}

/// Whether a circle of files goes through all of `stages`: it says more than their folders do.
fn is_said(stages: &[&str], circles: &[Circle<'_>]) -> bool {
    let is_under = |file: &str, stage: &str| file.strip_prefix(stage).is_some_and(|rest| rest.starts_with('/'));
    circles.iter().any(|circle| stages.iter().all(|stage| circle.files.iter().any(|file| is_under(file, stage))))
}

/// The folders of `folders` that depend on each other: the names of the stages, sorted, the place of
/// the question and the question. `verb` says how a file joins another.
fn folder_circles<'map>(folders: &'map [Folder], verb: &str) -> Vec<(Vec<&'map str>, &'map str, LineFinding)> {
    let mut found = Vec::new();
    for pair in folders.iter().flat_map(|folder| &folder.pairs) {
        let Some(site) = pair.backward_sites.first() else { continue };
        let (upper, lower) = (pair.upper.as_str(), pair.lower.as_str());
        let message = format!(
            "`{lower}` and `{upper}` {verb} each other: {} from `{lower}` to `{upper}`, {} back: which one is below?",
            links_of(pair.backward),
            links_of(pair.forward)
        );
        found.push((vec![upper, lower], site.path.as_str(), LineFinding::doubt(site.line, message)));
    }
    for one in folders.iter().flat_map(|folder| &folder.loops) {
        let message = format!(
            "folders that {verb} each other in a circle: {}; this is its weakest step ({}): which one is wrong?",
            one.round(|stage| format!("`{stage}`")),
            links_of(one.links)
        );
        let stages = one.stages.iter().map(String::as_str).collect();
        found.push((stages, one.site.path.as_str(), LineFinding::doubt(one.site.line, message)));
    }
    for (stages, ..) in &mut found {
        stages.sort_unstable();
    }
    found
}

/// The message of a `require` that finds no file.
fn not_found(one: &Missing<'_>) -> String {
    let Missing { module, folders, .. } = one;
    if !is_module_name(module) {
        return format!(
            "`require(\"{module}\")` is refused by the engine: name the file from the folder of the scene's logic, without `.`, `..` nor extension"
        );
    }
    let folder = folders.first().copied().unwrap_or_default();
    let place = if folder.is_empty() { String::new() } else { format!(", `{folder}`") };
    format!(
        "`require(\"{module}\")` finds no file: the engine looks for `{module}.luau` from the folder of the scene's logic{place}"
    )
}

/// The pictures that the glass of `words` bends (`lens = image "wallpaper.png"`), each with its line.
fn lenses(words: &[Token]) -> impl Iterator<Item = (&str, usize)> {
    words.windows(4).filter_map(|found| {
        let is_lens = name_of(found.first()) == Some("lens")
            && is_mark(found.get(1), "=")
            && name_of(found.get(2)) == Some("image");
        let path = found.get(3).filter(|_| is_lens)?;
        Some((written(Some(path))?, path.line))
    })
}

/// The documents of the images of `words` (`image page = html from body`) whose text is born as the
/// path of a file (`text body = "page.html"`), each with the line of the text.
fn documents(words: &[Token]) -> Vec<(&str, usize)> {
    let is_word = |position: usize, word: &str| name_of(words.get(position)) == Some(word);
    let shown: BTreeSet<&str> = (0..words.len())
        .filter(|&at| is_word(at, "image") && is_mark(words.get(at + 2), "=") && is_word(at + 3, "html"))
        .filter(|&at| is_word(at + 4, "from"))
        .filter_map(|at| name_of(words.get(at + 5)))
        .collect();
    let texts = (0..words.len()).filter(|&at| is_word(at, "text") && is_mark(words.get(at + 2), "="));
    texts
        .filter(|&at| name_of(words.get(at + 1)).is_some_and(|name| shown.contains(name)))
        .filter_map(|at| words.get(at + 3).and_then(|token| Some((written(Some(token))?, token.line))))
        .filter(|(text, _)| !text.starts_with('<') && matches!(extension(text), Some("html" | "htm")))
        .collect()
}

/// Whether `path` is looked for from the file that writes it, and says all of its name.
fn is_beside(path: &str) -> bool {
    !path.is_empty() && !path.starts_with(['/', '~']) && !path.contains(['$', '{', ':'])
}

/// The files of a rule, read, and what is asked of them.
struct Dependencies<'run, 'files> {
    links: &'run Links<'files>,
    reads: &'run [Arc<ReadFile<'files>>],
    map: &'run Construction,
    maps: &'run Maps<'files>,
}

impl<'files> Dependencies<'_, 'files> {
    fn link(&self, from: usize, line: usize, to: usize) -> FileLink<'files> {
        file_link(self.links, from, line, to)
    }

    /// The doubts on the folders of `links`, joined by `verb`, that neither `circles` nor `told` say.
    fn of_folders(
        &self,
        links: &[FileLink<'files>],
        verb: &str,
        circles: &[Circle<'_>],
        told: &[Folder],
    ) -> Vec<(usize, LineFinding)> {
        let judged = links.iter().copied().filter(|link| self.map.is_judged(link.from) && self.map.is_judged(link.to));
        let folders = folders(judged, &[]);
        let told: BTreeSet<Vec<&str>> = folder_circles(told, verb).into_iter().map(|(stages, ..)| stages).collect();
        let asked = folder_circles(&folders, verb).into_iter();
        let asked = asked.filter(|(stages, ..)| !told.contains(stages) && !is_said(stages, circles));
        asked.filter_map(|(_, path, finding)| Some((self.links.number(path)?, finding))).collect()
    }

    fn of_logic(&self) -> Vec<(usize, LineFinding)> {
        let (requires, links) = require_links(self.links, self.reads, self.map);
        let at_once = requires.links.iter().zip(&links).filter(|(one, _)| !one.is_later).map(|(_, link)| *link);
        let circles = circles(&at_once.collect::<Vec<_>>());
        let mut found = self.of_folders(&links, "require", &circles, &[]);
        let is_unread = |one: &Missing<'_>| {
            let mut files = one.folders.iter().filter_map(|folder| module_file(folder, one.module));
            files.any(|file| self.maps.is_unread_file(&file))
        };
        let missing = requires.missing.iter().filter(|one| !is_unread(one));
        found.extend(missing.map(|one| (one.file, LineFinding::new(one.line, not_found(one)))));
        found.extend(circles.iter().filter_map(|circle| {
            let round: Vec<String> =
                circle.files.iter().chain(circle.files.first()).map(|file| format!("`{file}`")).collect();
            let message = format!("files that require each other in a circle: {}: move what they share to a file that requires none of them", round.join(" → "));
            Some((self.links.number(circle.link.from)?, LineFinding::new(circle.link.line, message)))
        }));
        found.extend(self.never_loaded(&requires));
        found
    }

    /// The Luau files that no scene and no library starts, and that no `require` names. A module
    /// whose name is not written in full may be any of them: nothing is asked then. Nor is it in a folder at the
    /// top of the project that holds no scene file and nothing that is loaded: `tools/` or `scripts/` holds programs
    /// started by hand.
    fn never_loaded(&self, requires: &Requires<'_>) -> Vec<(usize, LineFinding)> {
        let has_scene = scene_files(self.links, self.map).next().is_some();
        if !has_scene || !requires.unread.is_empty() || !self.maps.knows_files() {
            return Vec::new();
        }
        let file_name = |path: &'files str| path.rsplit('/').next().unwrap_or(path);
        let top = |path: &'files str| path.split_once('/').map_or("", |(folder, _)| folder);
        let of_scenes = self.links.files.iter().enumerate().filter(|(file, source)| {
            requires.loaded.contains(file) || extension(source.path) == Some("plm") && self.map.is_judged(source.path)
        });
        // The files that are in no folder are never those of a tool.
        let used: BTreeSet<&str> = of_scenes.map(|(_, source)| top(source.path)).chain([""]).collect();
        let named: BTreeSet<&str> =
            requires.modules.iter().map(|module| module.rsplit('/').next().unwrap_or(module)).collect();
        let logics = self.links.files.iter().enumerate().filter_map(|(file, source)| {
            let stem = source.path.strip_suffix(".luau")?;
            // `types.d.luau` declares types for the tools.
            let is_asked = self.map.is_judged(source.path) && used.contains(top(source.path));
            (is_asked && extension(stem) != Some("d")).then_some((file, stem))
        });
        logics
            .filter(|(_, stem)| !named.contains(file_name(stem)))
            .filter(|(_, stem)| {
                let scene = format!("{stem}.plm");
                self.links.number(&scene).is_none() && !self.maps.is_unread_file(&scene)
            })
            .map(|(file, stem)| {
                let name = file_name(stem);
                let message = format!(
                    "nothing loads this file: the engine starts the logic that bears the name of its scene (`{name}.luau` beside `{name}.plm`) and what it requires: is it to be renamed, required or removed?"
                );
                (file, LineFinding::doubt(1, message))
            })
            .collect()
    }

    /// The files of the images that are not there.
    fn of_pictures(&self) -> Vec<(usize, LineFinding)> {
        if !self.maps.knows_files() {
            return Vec::new();
        }
        let scenes = self.reads.iter().enumerate().filter(|(_, file)| extension(file.source().path) == Some("plm"));
        let mut found = Vec::new();
        for (file, read) in scenes {
            let pictures = read.said().pictures.iter().map(|(path, line)| (path.as_str(), *line));
            let words = &read.scene().words;
            let absent = pictures.chain(lenses(words)).chain(documents(words)).filter_map(|(path, line)| {
                let mut looked = if is_beside(path) { self.links.paths_from(file, path) } else { Vec::new() };
                let is_there = |path: &String| self.links.number(path).is_some() || self.maps.is_unread_file(path);
                if looked.iter().any(is_there) { None } else { Some((looked.pop()?, line)) }
            });
            found.extend(absent.map(|(looked, line)| {
                let message = format!(
                    "no file `{looked}`: the engine shows nothing there and does not say it: is the path right, or is the file made later?"
                );
                (file, LineFinding::doubt(line, message))
            }));
        }
        found
    }

    fn of_scenes(&self) -> Vec<(usize, LineFinding)> {
        let mounted = self.map.mounted.iter().filter_map(|path| self.links.number(path));
        let starts = scene_files(self.links, self.map).chain(mounted).collect();
        let unused = unused_imports(self.links, self.reads, &starts).into_iter();
        let mut found: Vec<_> = unused
            .map(|(file, joined)| {
                let message = format!("no scene uses a name of `{}`: remove this import", joined.path);
                (file, LineFinding::new(joined.line, message))
            })
            .collect();
        let scenes = self.reads.iter().enumerate().filter(|(_, file)| extension(file.source().path) == Some("plm"));
        let imports = scenes.flat_map(|(file, read)| {
            let imports = read.said().joins.iter().filter(|joined| joined.head == "import" && !joined.is_scene);
            imports.flat_map(move |joined| {
                self.links.found(file, &joined.path).into_iter().map(move |to| self.link(file, joined.line, to))
            })
        });
        let links: Vec<_> = imports.collect();
        // `layer-call` already asks about the folders whose components call each other.
        found.extend(self.of_folders(&links, "import", &circles(&links), &layers(self.map, &[])));
        found
    }
}

impl Rule for FileDependency {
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

impl ReadingRule for FileDependency {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let scenes: Vec<Source<'files>> =
            files.iter().copied().filter(|source| extension(source.path) == Some("plm")).collect();
        let reads = maps.cut(files);
        let mapped = maps.of(&scenes, &BTreeSet::new());
        let dependencies =
            Dependencies { links: &Links::new(files, maps.installed()), reads: &reads, map: mapped.map(), maps };
        let mut found = dependencies.of_logic();
        found.extend(dependencies.of_scenes());
        found.extend(dependencies.of_pictures());
        found
    }
}
