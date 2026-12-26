//! A sequence of calls written several times, as the step that finds it gives it to the one that
//! sorts it and to the output.

use crate::model::drawings::Spot;

/// A component that may play the role of a sequence without being its original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Near {
    pub name: String,
    /// The arguments that it does not take from a parameter nor write as every place does.
    pub own_values: Vec<String>,
}

/// A sequence written three times or more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// The components called, in order.
    pub calls: Vec<String>,
    /// The line of the first call of each place.
    pub places: Vec<Spot>,
    /// What is written differently from one place to another.
    pub varies: Vec<String>,
    /// What is written alike at every place.
    pub fixed: Vec<String>,
    /// The component whose own body is the original, when one is.
    pub original: Option<String>,
    /// The file of that original.
    pub original_in: Option<String>,
    /// The component whose body writes this sequence alone but with values of its own, when one
    /// does and no original.
    pub near: Option<Near>,
    /// The files of the components called, for those that are of the project, each with the
    /// surname that the calls give it (`menu.Row`).
    pub from: Vec<(String, Option<String>)>,
    /// The calls of the other cuts of the same lines, told here only.
    pub folded: Vec<Vec<String>>,
}
