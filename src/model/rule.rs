//! What every rule provides.

use crate::model::finding::LineFinding;
use serde::de::DeserializeOwned;

/// A check applied to the text of one file.
pub trait Rule {
    /// Name of the rule, as written in the configuration and in exceptions (`whitespace`).
    fn name(&self) -> &'static str;

    /// Whether the rule compares several files: it then reads all of them as soon as one is in
    /// the scope, and its results are never cached.
    fn several_files(&self) -> bool {
        false
    }

    /// Findings of `text`, the whole content of one file.
    fn check(&self, text: &str) -> Vec<LineFinding>;
}

/// A rule the configuration can build.
pub trait Configurable: Rule + Sized + 'static {
    /// Content of its `[rules.<name>.options]` table.
    type Options: Default + DeserializeOwned;

    /// The rule with these options.
    fn configured(options: Self::Options) -> Self;
}

/// Lines of `text`, numbered from 1. A final line break does not add an empty line;
/// a carriage return stays part of its line.
pub fn numbered_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.strip_suffix('\n').unwrap_or(text).split('\n').enumerate().map(|(index, line)| (index + 1, line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_numbered_from_one() {
        let lines: Vec<(usize, &str)> = numbered_lines("a\nb\n").collect();
        assert_eq!(lines, [(1, "a"), (2, "b")]);
    }
}
