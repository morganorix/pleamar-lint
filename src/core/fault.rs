//! What a file has badly written: what the engine cannot read, and where.

/// A place that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    /// Its line, from 1.
    pub line: usize,
    /// Its column in characters, from 1.
    pub column: usize,
    /// What is wrong there, and what to write instead when it is known.
    pub what: String,
}
