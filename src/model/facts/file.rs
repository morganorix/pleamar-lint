//! One file as a run read it: its path, its text, and its trees, each cut when first asked for
//! and kept, so that the rules that judge the same file share them.

use crate::core::{luau, plm};
use crate::model::source::Source;
use std::sync::OnceLock;

/// A file read, with the trees built from it so far.
#[derive(Debug)]
pub struct ReadFile<'text> {
    source: Source<'text>,
    scene: OnceLock<plm::tree::Tree<'text>>,
    script: OnceLock<luau::tree::Tree>,
}

impl<'text> ReadFile<'text> {
    /// The file `path`, whose whole content is `text`; nothing is cut yet.
    #[must_use]
    pub fn new(path: &'text str, text: &'text str) -> Self {
        Self { source: Source { path, text }, scene: OnceLock::new(), script: OnceLock::new() }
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

    /// The text read as Luau.
    pub fn script(&self) -> &luau::tree::Tree {
        self.script.get_or_init(|| luau::tree::Tree::read(self.source.text))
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
