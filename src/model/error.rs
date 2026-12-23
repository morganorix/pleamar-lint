//! Errors that stop a run (exit code 2). Each one is shown on a single line.

use std::fmt;

/// Why a run could not check the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Wrong command line.
    Usage(String),
    /// Configuration file missing, malformed or with an unknown key.
    Configuration {
        /// Configuration file, as given or found.
        path: String,
        /// Line of the error in the file, when known.
        line: Option<usize>,
        /// What is wrong.
        message: String,
    },
    /// A file or folder could not be read.
    Read {
        /// The file or folder.
        path: String,
        /// The system error.
        message: String,
    },
    /// `--rename` or a proof could not do its work: nothing is proven.
    Command(String),
    /// The crate of the project rules could not be built or run.
    ProjectRules(String),
    /// A tool run by a rule is missing, failed or gave an output that cannot be read.
    Tool {
        /// The rule.
        rule: String,
        /// What is wrong, with how to fix it.
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => {
                write!(
                    formatter,
                    "{}; usage: pleamar-lint [--config FILE] [--all] [--scope] [--write-baseline] [--plan] [--format text|json|github] [--fix [--dry-run] [FILE]...] [--init | --rename MAP [--dry-run] | --same-names|--same-logic|--same-code BASE[..AFTER]] [ROOT]",
                    one_line(message)
                )
            }
            Self::Configuration { path, line: Some(line), message } => {
                write!(formatter, "{path}:{line}: {}", one_line(message))
            }
            Self::Tool { rule, message } => write!(formatter, "rule `{rule}`: {}", one_line(message)),
            Self::Command(message) => write!(formatter, "{}", one_line(message)),
            Self::ProjectRules(message) => write!(formatter, "project rules: {}", one_line(message)),
            Self::Configuration { path, line: None, message } | Self::Read { path, message } => {
                write!(formatter, "{path}: {}", one_line(message))
            }
        }
    }
}

impl std::error::Error for Error {}

/// `message` with its line breaks and repeated spaces folded into single spaces.
fn one_line(message: &str) -> String {
    message.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_error_is_one_line() {
        let error =
            Error::Configuration { path: "c.toml".to_owned(), line: Some(3), message: "unknown field\n`x`".to_owned() };
        assert_eq!(error.to_string(), "c.toml:3: unknown field `x`");
    }
}
