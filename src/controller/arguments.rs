//! Command line: `pleamar-lint [--config FILE] [--all] [ROOT]`.

use crate::model::error::Error;
use std::path::PathBuf;

/// Which files a run reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// Every file of every active rule.
    All,
    /// Only these files, relative to the root (`/` separators): the entry for a list computed
    /// outside the runner (targeted scope, next lot).
    Files(Vec<String>),
}

/// What a run must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Project root.
    pub root: PathBuf,
    /// Configuration file; default `<root>/.pleamar-lint/config.toml`.
    pub configuration: PathBuf,
    /// Files to read.
    pub selection: Selection,
}

/// Configuration file of a project, relative to its root.
pub const DEFAULT_CONFIGURATION: &str = ".pleamar-lint/config.toml";

/// Reads the arguments (program name excluded). `--all` and the default both read every file
/// in this version.
///
/// # Errors
///
/// [`Error::Usage`] for an unknown option, a missing `--config` value or a second root.
pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Request, Error> {
    let mut root: Option<PathBuf> = None;
    let mut configuration: Option<PathBuf> = None;
    let mut arguments = arguments.into_iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--all" => {}
            "--config" => {
                let value = arguments.next().ok_or_else(|| Error::Usage("`--config` needs a file".to_owned()))?;
                configuration = Some(PathBuf::from(value));
            }
            option if option.starts_with('-') => return Err(Error::Usage(format!("unknown option `{option}`"))),
            _ if root.is_some() => return Err(Error::Usage(format!("unexpected argument `{argument}`"))),
            _ => root = Some(PathBuf::from(argument)),
        }
    }
    let root = root.unwrap_or_else(|| PathBuf::from("."));
    let configuration = configuration.unwrap_or_else(|| root.join(DEFAULT_CONFIGURATION));
    Ok(Request { root, configuration, selection: Selection::All })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(arguments: &[&str]) -> Result<Request, Error> {
        parse(arguments.iter().map(|&argument| argument.to_owned()))
    }

    #[test]
    fn defaults_to_the_current_folder_and_its_configuration() {
        let request = parsed(&[]).unwrap();
        assert_eq!(request.root, PathBuf::from("."));
        assert_eq!(request.configuration, PathBuf::from("./.pleamar-lint/config.toml"));
        assert_eq!(request.selection, Selection::All);
    }

    #[test]
    fn config_all_and_root_are_read() {
        let request = parsed(&["--config", "c.toml", "--all", "/project"]).unwrap();
        assert_eq!(request.root, PathBuf::from("/project"));
        assert_eq!(request.configuration, PathBuf::from("c.toml"));
    }

    #[test]
    fn wrong_usage_is_an_error() {
        assert!(matches!(parsed(&["--fast"]), Err(Error::Usage(_))));
        assert!(matches!(parsed(&["--config"]), Err(Error::Usage(_))));
        assert!(matches!(parsed(&["a", "b"]), Err(Error::Usage(_))));
    }
}
