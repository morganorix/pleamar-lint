//! `missing-keyboard`: a scene that waits for keys while none of its surfaces asks for the keyboard. The
//! compositor then gives them to another window, and the engine says nothing of it. Another program may
//! hand the keys over: it is asked about.

use crate::core::path::extension;
use crate::model::ReadFile;
use crate::model::configuration::NoOptions;
use crate::model::facts::engine_calls::{engine_calls, only_text};
use crate::model::facts::links::Links;
use crate::model::facts::luau_project::Project;
use crate::model::facts::scope::Scope;
use crate::model::facts::typed_fields::{Marked, elements};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::maps::{Maps, logic};
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::Source;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Name of the kind of rule.
pub const NAME: &str = "missing-keyboard";

/// The gestures of a scene that are keys, and the signals of its logic that are.
const GESTURES: [&str; 2] = ["key", "keyup"];
const SIGNALS: [&str; 3] = ["key", "key_down", "key_up"];

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct MissingKeyboard;

impl Configurable for MissingKeyboard {
    type Options = NoOptions;

    fn configured(_: NoOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

/// How `one` waits for keys, as it is written.
fn waiting(one: &Marked<'_, '_>) -> Option<String> {
    let mut words = one.words();
    match (words.next()?, words.next()?) {
        ("on", gesture) if GESTURES.contains(&gesture) => Some(format!("on {gesture}")),
        ("hints", name) => Some(format!("hints {name}")),
        _ => None,
    }
}

/// Whether `one` brings the keyboard: a surface that asks for it, a window or a lock, to which the
/// compositor gives it, a popup that takes it, or the windows of the programs that the scene shows.
fn brings_keyboard(one: &Marked<'_, '_>) -> bool {
    match one.words().next() {
        Some("surface") => {
            matches!(one.word("kind"), Some("window" | "lock"))
                || (one.property("keyboard").is_some() && one.word("keyboard") != Some("none"))
        }
        Some("popup") => one.word("keyboard") == Some("true"),
        Some("windows") => true,
        _ => false,
    }
}

/// A place that waits for keys: its file, its line, and how it is written.
type Wait = (usize, usize, String);

/// The files of the rule, and what waits for keys in their logic.
struct Waits<'run, 'files> {
    reads: &'run [Arc<ReadFile<'files>>],
    links: &'run Links<'files>,
    scope: Scope<'run, 'files>,
    signals: Vec<Wait>,
}

impl Waits<'_, '_> {
    /// Whether another file shows the scene `file` in one of its own surfaces, whose keyboard it takes.
    fn is_shown_elsewhere(&self, file: usize) -> bool {
        (0..self.reads.len()).filter(|&other| other != file).any(|other| {
            let said = self.scope.said(other).into_iter();
            let mut paths = said.flat_map(|said| {
                said.joins.iter().map(|join| &join.path).chain(said.mounts.iter().map(|(path, _)| path))
            });
            paths.any(|path| self.links.found(other, path).contains(&file))
        })
    }

    /// The first place of the scene `owner` that waits for keys, when nothing in it asks for the keyboard.
    fn unheard(&self, owner: usize) -> Option<Wait> {
        if !self.scope.said(owner)?.is_scene || self.is_shown_elsewhere(owner) {
            return None;
        }
        let texts = self.scope.texts(owner);
        if self.scope.missing(&texts).is_some() {
            return None;
        }
        // The file of the scene is read first.
        let order = std::iter::once(owner).chain(texts.into_iter().filter(|&file| file != owner));
        let mut has_surface = false;
        let mut first = None;
        for (file, read) in order.filter_map(|file| Some((file, self.reads.get(file)?))) {
            for one in elements(read.scene()) {
                if brings_keyboard(&one) {
                    return None;
                }
                has_surface |= one.words().next() == Some("surface");
                if first.is_none() {
                    first = waiting(&one).map(|how| (file, one.line(), how));
                }
            }
        }
        let logics = self.scope.logics(owner);
        let first = first.or_else(|| self.signals.iter().find(|(file, ..)| logics.contains(file)).cloned());
        first.filter(|_| has_surface)
    }
}

impl Rule for MissingKeyboard {
    fn level(&self) -> Level {
        Level::Medium
    }

    fn several_files(&self) -> bool {
        true
    }

    fn check(&self, _: &str) -> Vec<LineFinding> {
        Vec::new()
    }

    fn check_files(&self, files: &[Source<'_>]) -> Vec<(usize, LineFinding)> {
        self.check_read_files(files, &Maps::default())
    }
}

impl ReadingRule for MissingKeyboard {
    fn check_read_files<'files>(&self, files: &[Source<'files>], maps: &Maps<'files>) -> Vec<(usize, LineFinding)> {
        let reads = maps.cut(files);
        let links = Links::new(files, maps.installed());
        let logic = logic(&reads);
        let project = Project::new(logic.iter().map(|(_, file)| (file.code(), file.script())).collect());
        let signals = engine_calls(&project).into_iter().filter(|call| call.function == "on").filter_map(|call| {
            let signal = only_text(&project, *call.items.first()?)?;
            let (file, _) = logic.get(call.file)?;
            SIGNALS.contains(&signal.as_str()).then(|| (*file, call.line, format!("on(\"{signal}\", …)")))
        });
        let waits =
            Waits { reads: &reads, links: &links, scope: Scope::new(&links, &reads, maps), signals: signals.collect() };
        let scenes = (0..reads.len())
            .filter(|&file| reads.get(file).is_some_and(|read| extension(read.source().path) == Some("plm")));
        // Two scenes that share a file wait at the same place.
        let unheard: BTreeSet<Wait> = scenes.filter_map(|scene| waits.unheard(scene)).collect();
        let told = unheard.into_iter().map(|(file, line, how)| {
            let message = format!(
                "`{how}` waits for keys, and no surface of the scene asks for the keyboard: they go to another window. Should one have `keyboard: on_demand`?"
            );
            (file, LineFinding::doubt(line, message))
        });
        told.collect()
    }
}
