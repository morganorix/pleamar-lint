//! `pleamar-lint [--config FILE] [--all] [--scope] [ROOT]`: exit code 0 when green, 1 with findings,
//! 2 on a usage or configuration error.

use pleamar_lint::controller::runner::Outcome;
use pleamar_lint::controller::{arguments, runner};
use pleamar_lint::model::error::Error;
use pleamar_lint::view::report::{error_line, scoped_lines};
use std::io::{ErrorKind, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let request = utf8_arguments().and_then(arguments::parse).map(|mut request| {
        request.read_environment(|name| std::env::var(name).ok());
        request
    });
    match request.and_then(|request| runner::run(&request)) {
        Ok(Outcome::Listed { files, reason }) => {
            if let Some(reason) = reason {
                // The list stays alone on the standard output; the reason is only information.
                let _ = writeln!(std::io::stderr(), "scope: all ({reason})");
            }
            print(&files, ExitCode::SUCCESS)
        }
        Ok(Outcome::Checked { report, summary }) => {
            let code = if report.is_clean() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            print(&scoped_lines(&report, &summary), code)
        }
        Err(error) => fail(&error_line(&error)),
    }
}

/// Writes `lines` on the standard output and returns `code`.
fn print(lines: &[String], code: ExitCode) -> ExitCode {
    let mut output = std::io::stdout().lock();
    // `println!` panics on a closed pipe (`| head`): the reader left, nothing to report.
    match lines.iter().try_for_each(|line| writeln!(output, "{line}")) {
        Err(error) if error.kind() != ErrorKind::BrokenPipe => fail(&error_line(&error)),
        _ => code,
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
