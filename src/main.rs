//! `pleamar-lint [--config FILE] [--all] [ROOT]`: exit code 0 when green, 1 with findings,
//! 2 on a usage or configuration error.

use pleamar_lint::controller::{arguments, runner};
use pleamar_lint::model::error::Error;
use pleamar_lint::view::report::{error_line, report_lines};
use std::io::{ErrorKind, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let request = utf8_arguments().and_then(arguments::parse);
    match request.and_then(|request| runner::run(&request)) {
        Ok(report) => {
            // `println!` panics on a closed pipe (`| head`): the reader left, nothing to report.
            match writeln!(std::io::stdout(), "{}", report_lines(&report).join("\n")) {
                Err(error) if error.kind() != ErrorKind::BrokenPipe => fail(&format!("pleamar-lint: error: {error}")),
                _ if report.is_clean() => ExitCode::SUCCESS,
                _ => ExitCode::from(1),
            }
        }
        Err(error) => fail(&error_line(&error)),
    }
}

/// The arguments without the program name; `std::env::args` would panic on one that is not UTF-8.
fn utf8_arguments() -> Result<Vec<String>, Error> {
    std::env::args_os()
        .skip(1)
        .map(|argument| {
            argument.into_string().map_err(|refused| {
                Error::Usage(format!("argument is not valid UTF-8: `{}`", refused.to_string_lossy()))
            })
        })
        .collect()
}

/// Prints `line` on the error output and returns exit code 2.
fn fail(line: &str) -> ExitCode {
    // Nowhere left to report a failure to write the error itself.
    let _ = writeln!(std::io::stderr(), "{line}");
    ExitCode::from(2)
}
