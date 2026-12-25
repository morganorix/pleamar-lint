//! Shared types and pure logic: findings, rules, configuration, exceptions.
//! No outside access here (files, environment, processes): `tests/layers.rs` checks it.

pub mod arrangement;
pub mod assemblies;
pub mod baseline;
pub mod blocks;
pub mod configuration;
pub mod drawings;
pub mod error;
pub mod exception;
pub mod finding;
pub mod fix;
pub mod format;
pub mod instruction;
pub mod layers;
pub mod level;
pub mod logic;
pub mod pages;
pub mod phrases;
pub mod plan;
pub mod proof;
pub mod rename;
pub mod review;
pub mod rule;
pub mod rules;
pub mod scope;
pub mod stages;
pub mod structure;
pub mod tool;
pub mod triage;
pub mod values;
