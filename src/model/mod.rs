//! Shared types and pure logic: findings, rules, configuration, exceptions.
//! No outside access here (files, environment, processes): `tests/layers.rs` checks it.

pub mod answer;
pub mod arrangement;
pub mod assemblies;
pub mod baseline;
pub mod blocks;
pub mod configuration;
pub mod drawings;
pub mod error;
pub mod exception;
mod facts;
mod files;
pub mod finding;
pub mod fix;
pub mod folders;
pub mod format;
pub mod imports;
pub mod installed;
pub mod instruction;
pub mod layers;
pub mod level;
pub mod logic;
pub mod maps;
pub mod orders;
pub mod pages;
pub mod phrases;
pub mod plan;
pub mod practices;
pub mod proof;
pub mod rename;
pub mod review;
pub mod rule;
pub mod rules;
pub mod scope;
pub mod sequence;
pub mod source;
pub mod stages;
pub mod structure;
pub mod syntax;
pub mod tool;
pub mod triage;
pub mod values;

pub use facts::file::{ReadFile, hidden_in};
