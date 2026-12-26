//! Output of a run: one line when all is green, one line per finding otherwise; JSON or GitHub
//! annotations when asked.

pub mod advice;
pub mod choice;
pub mod common;
pub mod components;
pub mod drawings;
mod folders;
mod foundation;
pub mod github;
mod groups;
pub mod help;
pub mod json;
pub mod later;
mod order;
pub mod output;
pub mod report;
pub mod structure;
pub mod structure_json;
pub mod text;
