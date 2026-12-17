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
