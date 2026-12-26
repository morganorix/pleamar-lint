//! One file of a project as text, and its numbered lines: what the rules and the facts read.

/// One file given to a rule: its path, relative to the project root, and its whole content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source<'text> {
    /// Path relative to the project root, with `/` separators.
    pub path: &'text str,
    /// Whole content of the file.
    pub text: &'text str,
}

/// Lines of `text`, numbered from 1. A final line break does not add an empty line;
/// a carriage return stays part of its line.
pub fn numbered_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.strip_suffix('\n').unwrap_or(text).split('\n').enumerate().map(|(index, line)| (index + 1, line))
}

/// The line of `text`, from 1, that holds the byte `offset`.
pub(in crate::model) fn line_of(text: &str, offset: usize) -> usize {
    text.bytes().take(offset).filter(|&byte| byte == b'\n').count() + 1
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
