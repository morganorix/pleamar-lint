//! One run: configuration, files, rules; each file is read once and every rule that reads it runs on it.

use crate::controller::arguments::{Request, Selection};
use crate::model::configuration::Configuration;
use crate::model::error::Error;
use crate::model::finding::Report;
use crate::model::rules::{active_rules, check_file};
use crate::service::files::{is_folder, project_files, read_text};

/// Runs `request`.
///
/// # Errors
///
/// [`Error::Read`] when the root, the configuration or a file cannot be read;
/// [`Error::Configuration`] when the configuration is refused.
pub fn run(request: &Request) -> Result<Report, Error> {
    if !is_folder(&request.root) {
        return Err(Error::Read { path: request.root.display().to_string(), message: "not a folder".to_owned() });
    }
    let configuration_path = request.configuration.display().to_string();
    let text = read_text(&request.configuration).map_err(|error| Error::Configuration {
        path: configuration_path.clone(),
        line: None,
        message: no_path(&error),
    })?;
    let configuration = Configuration::parse(&text).map_err(|error| Error::Configuration {
        path: configuration_path,
        line: error.line,
        message: error.message,
    })?;
    let rules = active_rules(&configuration);
    let candidates = match &request.selection {
        Selection::All => project_files(&request.root)?,
        Selection::Files(files) => files.clone(),
    };
    let mut report = Report { rule_count: rules.len(), ..Report::default() };
    for relative_path in candidates.iter().filter(|path| rules.iter().any(|rule| rule.reads(path))) {
        let text = read_text(&request.root.join(relative_path))?;
        report.file_count += 1;
        report.findings.extend(check_file(relative_path, &text, &rules));
    }
    report.findings.sort();
    Ok(report)
}

/// The message of a read error, without its path (already given by the caller).
fn no_path(error: &Error) -> String {
    match error {
        Error::Read { message, .. } => message.clone(),
        other => other.to_string(),
    }
}
