//! One file as a run read it: its path, its text, and its trees, each cut when first asked for
//! and kept, so that the rules that judge the same file share them.

use crate::core::path::extension;
use crate::core::script::is_shell;
use crate::core::{luau, plm};
use crate::model::facts::luau_code::LuauCode;
use crate::model::facts::outline::{Step, outline};
use crate::model::facts::said::Said;
use crate::model::facts::secrets::{Secrets, without_keys};
use crate::model::source::Source;
use std::sync::{Arc, OnceLock};

/// `quoted`, which may repeat what any of `reads` holds, without their secrets.
#[must_use]
pub fn hidden_in(reads: &[Arc<ReadFile<'_>>], quoted: String) -> String {
    without_keys(reads.iter().fold(quoted, |shown, file| file.secrets().hide(shown)))
}

/// A file read, with the trees built from it so far.
#[derive(Debug)]
pub struct ReadFile<'text> {
    source: Source<'text>,
    scene: OnceLock<plm::tree::Tree<'text>>,
    script: OnceLock<luau::tree::Tree>,
    code: OnceLock<LuauCode<'text>>,
    outline: OnceLock<Vec<Step>>,
    said: OnceLock<Said>,
    secrets: OnceLock<Secrets>,
}

impl<'text> ReadFile<'text> {
    /// The file `path`, whose whole content is `text`; nothing is cut yet.
    #[must_use]
    pub fn new(path: &'text str, text: &'text str) -> Self {
        Self {
            source: Source { path, text },
            scene: OnceLock::new(),
            script: OnceLock::new(),
            code: OnceLock::new(),
            outline: OnceLock::new(),
            said: OnceLock::new(),
            secrets: OnceLock::new(),
        }
    }

    /// Its path and text.
    #[must_use]
    pub fn source(&self) -> Source<'text> {
        self.source
    }

    /// The text read as a scene.
    pub fn scene(&self) -> &plm::tree::Tree<'text> {
        self.scene.get_or_init(|| plm::tree::Tree::read(self.source.text))
    }

    /// What the scene writes, in order, from its tree.
    pub(in crate::model) fn outline(&self) -> &[Step] {
        self.outline.get_or_init(|| outline(self.scene()))
    }

    /// Reads now what every step of `--structure` takes, so that several files are read side by side.
    pub fn prepare(&self) {
        self.outline();
    }

    /// What the scene declares, cites and links.
    pub(in crate::model) fn said(&self) -> &Said {
        self.said.get_or_init(|| Said::read(self.scene()))
    }

    /// The text read as Luau.
    pub fn script(&self) -> &luau::tree::Tree {
        self.script.get_or_init(|| luau::tree::Tree::read(self.source.text))
    }

    /// The words of the Luau, and what binds them.
    pub(in crate::model) fn code(&self) -> &LuauCode<'text> {
        self.code.get_or_init(|| LuauCode::new(self.source.text, self.script()))
    }

    /// The secrets written in it.
    pub(in crate::model) fn secrets(&self) -> &Secrets {
        let Source { path, text } = self.source;
        self.secrets.get_or_init(|| match extension(path) {
            Some("luau") => Secrets::of_logic(text, self.code()),
            Some("plm") => Secrets::of_scene(text, self.scene()),
            other if is_shell(text, other.unwrap_or_default()) => Secrets::of_script(text),
            _ => Secrets::of_text(text),
        })
    }

    /// Whether it is a scene.
    pub(in crate::model) fn is_scene(&self) -> bool {
        extension(self.source.path) == Some("plm")
    }

    /// Whether it is a Luau file.
    pub(in crate::model) fn is_logic(&self) -> bool {
        extension(self.source.path) == Some("luau")
    }

    /// Reads now what the rules on names take from it, so that several files are read side by side.
    pub(in crate::model) fn cut(&self) {
        if self.is_logic() {
            self.code();
        } else if self.is_scene() {
            self.said();
        }
    }

    /// Whether some rule asked for the scene tree.
    #[must_use]
    pub fn is_read_as_scene(&self) -> bool {
        self.scene.get().is_some()
    }

    /// Whether some rule asked for the Luau tree.
    #[must_use]
    pub fn is_read_as_script(&self) -> bool {
        self.script.get().is_some()
    }
}
