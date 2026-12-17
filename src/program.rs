//! The program from its arguments to its exit code: outside the layers, like `main.rs`, since it
//! joins the runner (`controller`) and the output (`view`). Shared by `pleamar-lint` and by the
//! binary of the rules of a project (`docs/project-rules.md`).

use crate::controller::arguments::{self, Request};
use crate::controller::runner::{self, Outcome};
use crate::model::error::Error;
use crate::model::rules::Kind;
use crate::service::project_rules;
use crate::view::report::{error_line, scoped_lines};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::{Command, ExitCode};

/// `pleamar-lint`: runs the binary of the project rules when the project has a crate of rules
/// (built first if it changed), the rules of the program alone otherwise.
pub fn skill_main() -> ExitCode {
    let request = match request() {
        Ok(request) => request,
        Err(error) => return fail(&error_line(&error)),
    };
    match project_rules::binary(&request.configuration, &request.root) {
        Ok(Some(binary)) => delegate(&binary),
        Ok(None) => finish(runner::run(&request)),
        Err(error) => fail(&error_line(&error)),
    }
}

/// The binary of a project: the rules of the program and the kinds of the `project`, with the
/// command line, output and exit codes of `pleamar-lint`.
pub fn main(project: &[Kind]) -> ExitCode {
    match request() {
        Ok(request) => finish(runner::run_with(&request, project)),
        Err(error) => fail(&error_line(&error)),
    }
}

/// The request of the command line and of the `LINT*` variables.
fn request() -> Result<Request, Error> {
    utf8_arguments().and_then(arguments::parse).map(|mut request| {
        request.read_environment(|name| std::env::var(name).ok());
        request
    })
}

/// Runs `binary` with the same arguments and variables; its output is ours, and its exit code when
/// it is one of `pleamar-lint` (0, 1, 2). Any other end (a panic, a signal) is one error line, code 2.
fn delegate(binary: &Path) -> ExitCode {
    let output = match Command::new(binary).args(std::env::args_os().skip(1)).output() {
        Ok(output) => output,
        Err(error) => {
            return fail(&error_line(&Error::ProjectRules(format!("cannot run `{}`: {error}", binary.display()))));
        }
    };
    let code = output.status.code().and_then(|code| u8::try_from(code).ok()).filter(|code| *code <= 2);
    if let Some(code) = code {
        // Nowhere left to report a failure to write: the reader may have left (`| head`).
        let _ = std::io::stdout().write_all(&output.stdout);
        let _ = std::io::stderr().write_all(&output.stderr);
        return ExitCode::from(code);
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    let first = errors.lines().find(|line| !line.trim().is_empty()).unwrap_or("no message");
    let end = output.status.code().map_or_else(|| "a signal".to_owned(), |code| format!("exit code {code}"));
    fail(&error_line(&Error::ProjectRules(format!("`{}` ended with {end}: {first}", binary.display()))))
}

/// Prints the outcome of a run and returns its exit code.
fn finish(outcome: Result<Outcome, Error>) -> ExitCode {
    match outcome {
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
