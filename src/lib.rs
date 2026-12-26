//! `pleamar-lint`: a fast, low-token linter for pleamar projects.
//!
//! Layers (checked by `tests/layers.rs`): [`core`] (paths, fingerprints, file patterns) ←
//! [`model`] (findings, rules, configuration; no outside access) ← [`service`] (files) ←
//! [`controller`] (the runner). [`view`] (output) never uses [`controller`].

pub mod controller;
pub mod core;
pub mod model;
pub mod service;
pub mod view;

/// What the rules of a project use, and nothing else (`docs/project-rules.md`): the crate
/// `<project>/.pleamar-lint/rules/` builds a binary whose `main` calls [`project::main`] with its kinds.
pub mod project {
    pub use crate::model::configuration::NoOptions;
    pub use crate::model::finding::LineFinding;
    pub use crate::model::level::Level;
    pub use crate::model::rule::{Configurable, Rule};
    pub use crate::model::rules::{Kind, kind};
    pub use crate::model::source::{Source, numbered_lines};
    pub use crate::program::main;
}

pub mod program;
