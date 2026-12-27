//! What the files of a project declare, cite and link: the facts that the construction and the
//! rules are built on. Nothing here uses `rules` (`tests/construction.rs`).

pub(in crate::model) mod commands;
pub(in crate::model) mod engine;
pub(in crate::model) mod engine_calls;
pub(in crate::model) mod engine_names;
pub(in crate::model) mod file;
pub(in crate::model) mod generated;
pub(in crate::model) mod guarded;
pub(in crate::model) mod language;
pub(in crate::model) mod links;
pub(in crate::model) mod luau_blocks;
pub(in crate::model) mod luau_code;
pub(in crate::model) mod luau_origins;
pub(in crate::model) mod luau_project;
pub(in crate::model) mod luau_reach;
pub(in crate::model) mod luau_text;
pub(in crate::model) mod names;
pub(in crate::model) mod outline;
pub(in crate::model) mod permissions;
pub(in crate::model) mod refused;
pub(in crate::model) mod requires;
pub(in crate::model) mod said;
pub(in crate::model) mod scenes;
pub(in crate::model) mod scope;
pub(in crate::model) mod secrets;
pub(in crate::model) mod typed_fields;
