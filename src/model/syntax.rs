//! What a file has badly written, told whatever the rules of the configuration: they judge such a file
//! in part, and it must not look sound.
//!
//! One place only is told, as the engine does: what follows it is often its consequence.
//! In a scene it is the first one that no exception allows, and a fault: the engine refuses the scene. In a Luau file
//! it is a doubt: the library that reads it may not know a new way of writing.

use crate::core::fault::Fault;
use crate::model::ReadFile;
use crate::model::finding::LineFinding;

/// Name given to these findings; no rule may have it.
pub const RULE: &str = "syntax";

/// The places of `file` that cannot be read, in the order of the text; of a Luau file the first one only: the
/// library goes on from a guess, and an exception on what it cannot read is about the whole file.
pub(in crate::model) fn check(file: &ReadFile<'_>) -> Vec<LineFinding> {
    if file.is_scene() {
        let refused = |Fault { line, column, what }: &Fault| {
            LineFinding::new(*line, format!("column {column}: {what}; the engine refuses the scene"))
        };
        return file.scene().faults.iter().map(refused).collect();
    }
    if !file.is_logic() {
        return Vec::new();
    }
    let unread = |Fault { line, column, what }: &Fault| {
        let message = format!("column {column}: {what}; the rules did not judge all of the file: is it to correct?");
        LineFinding::doubt(*line, message)
    };
    file.script().faults().first().map(unread).into_iter().collect()
}
