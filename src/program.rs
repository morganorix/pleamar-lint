//! The program from its arguments to its exit code: outside the layers, like `main.rs`, since it
//! joins the runner (`controller`) and the output (`view`). Shared by `pleamar-lint` and by the
//! binary of the rules of a project (`docs/project-rules.md`).

use crate::controller::arguments::{self, Action, Information, Request};
use crate::controller::runner::{self, Outcome};
use crate::controller::{proofs, rename, starter};
use crate::model::error::Error;
use crate::model::format::Format;
use crate::model::rules::Kind;
use crate::service::project_rules::{self, Built};
use crate::view::help::{help_lines, version_line};
use crate::view::output::{Check, check_output};
use crate::view::report::{error_line, plan_lines, proof_lines, rename_lines, started_line, written_line};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::ExitCode;

/// `pleamar-lint`: runs the binary of the project rules when the project has a crate of rules
/// (built first if it changed), the rules of the program alone otherwise.
pub fn skill_main() -> ExitCode {
    // Before anything is read or built.
    if let Some(code) = informed() {
        return code;
    }
    let request = match request() {
        Ok(request) => request,
        Err(error) => return fail(&error_line(&error)),
    };
    // Renaming and proofs read no configuration: the rules of the project are not built.
    if let Some(action) = &request.action {
        return perform(&request, action);
    }
    match project_rules::binary(&request.configuration, &request.root) {
        Ok(Some(built)) => delegate(&built),
        Ok(None) => finish(&request, runner::run(&request)),
        Err(error) => fail(&error_line(&error)),
    }
}

/// The binary of a project: the rules of the program and the kinds of the `project`, with the
/// command line, output and exit codes of `pleamar-lint`.
pub fn main(project: &[Kind]) -> ExitCode {
    if let Some(code) = informed() {
        return code;
    }
    match request() {
        Ok(request) => match &request.action {
            Some(action) => perform(&request, action),
            None => finish(&request, runner::run_with(&request, project)),
        },
        Err(error) => fail(&error_line(&error)),
    }
}

/// The help or the version, printed when asked for.
fn informed() -> Option<ExitCode> {
    let lines = match arguments::information(std::env::args_os().skip(1))? {
        Information::Help => help_lines(),
        Information::Version => vec![version_line()],
    };
    Some(print(&lines, ExitCode::SUCCESS))
}

/// Starts a configuration, renames or proves: exit code 0 when done or proven, 1 when refused or not proven, 2 on error.
fn perform(Request { root, configuration, .. }: &Request, action: &Action) -> ExitCode {
    let done = match action {
        Action::Start => starter::run(configuration).map(|()| (vec![started_line(configuration)], true)),
        Action::Rename { map, dry_run } => rename::run(root, configuration, map, *dry_run)
            .map(|renaming| (rename_lines(&renaming, *dry_run), renaming.refusals.is_empty())),
        Action::Prove { proof, base, after } => proofs::run(root, configuration, *proof, base, after.as_deref())
            .map(|proven| (proof_lines(*proof, &proven.deviations, proven.files), proven.holds())),
    };
    match done {
        Ok((lines, true)) => print(&lines, ExitCode::SUCCESS),
        Ok((lines, false)) => print(&lines, ExitCode::from(1)),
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

/// Runs the binary of the project with the same arguments and variables; its output and exit code
/// are ours.
fn delegate(built: &Built) -> ExitCode {
    if built.changed_during_build {
        // Only information: nowhere left to report a failure to write it.
        let _ = writeln!(
            std::io::stderr(),
            "pleamar-lint: warning: project rules: crate changed during its build, built again on the next run"
        );
    }
    let (code, output) = match project_rules::run(&built.path, std::env::args_os().skip(1)) {
        Ok(ran) => ran,
        Err(error) => return fail(&error_line(&error)),
    };
    if code == 2 && refuses_format(&output.stderr) {
        return fail(&error_line(&Error::ProjectRules(
            "built against an older pleamar-lint that does not know `--format`: update the `pleamar-lint` \
             dependency of `.pleamar-lint/rules/Cargo.toml`"
                .to_owned(),
        )));
    }
    // Nowhere left to report a failure to write the error output.
    let _ = std::io::stderr().write_all(&output.stderr);
    written(std::io::stdout().write_all(&output.stdout), ExitCode::from(code))
}

/// Whether the error output of the binary of a project says that it does not know `--format`.
fn refuses_format(errors: &[u8]) -> bool {
    String::from_utf8_lossy(errors).contains("unknown option `--format`")
}

/// From the current folder to `root`, empty or ending with `/`; `root` as given when it is not
/// inside the current folder.
fn folder_to(root: &Path) -> String {
    let inside = std::env::current_dir()
        .and_then(|current| current.canonicalize())
        .ok()
        .zip(root.canonicalize().ok())
        .and_then(|(current, full)| full.strip_prefix(current).ok().map(Path::to_path_buf));
    let folder = inside.as_deref().unwrap_or(root).to_string_lossy();
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() { String::new() } else { format!("{folder}/") }
}

/// Prints a check in the form asked for.
fn show(request: &Request, check: &Check<'_>, code: ExitCode) -> ExitCode {
    let folder = match request.format {
        Format::Github => folder_to(&request.root),
        Format::Text | Format::Json => String::new(),
    };
    let printed = check_output(request.format, folder).printed(check);
    let shown = print(&printed.output, code);
    let mut output = std::io::stderr().lock();
    // Nowhere left to report a failure to write the error output.
    let _ = printed.errors.iter().try_for_each(|line| writeln!(output, "{line}"));
    shown
}

/// Prints the outcome of a run and returns its exit code.
fn finish(request: &Request, outcome: Result<Outcome, Error>) -> ExitCode {
    match outcome {
        Ok(Outcome::Listed { files, reason }) => {
            if let Some(reason) = reason {
                // The list stays alone on the standard output; the reason is only information.
                let _ = writeln!(std::io::stderr(), "scope: all ({reason})");
            }
            print(&files, ExitCode::SUCCESS)
        }
        Ok(Outcome::Written { added, removed, total }) => {
            print(&[written_line(added, removed, total)], ExitCode::SUCCESS)
        }
        Ok(Outcome::Planned { entries, doubts }) => print(&plan_lines(&entries, &doubts), ExitCode::SUCCESS),
        Ok(Outcome::Checked { report, summary, levels }) => {
            let code = if report.is_clean() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            show(request, &Check { report: &report, summary: &summary, levels: &levels, errors: &[] }, code)
        }
        Ok(Outcome::Incomplete { report, summary, levels, errors }) => {
            let check = Check { report: &report, summary: &summary, levels: &levels, errors: &errors };
            show(request, &check, ExitCode::from(2))
        }
        Err(error) => fail(&error_line(&error)),
    }
}

/// Writes `lines` on the standard output and returns `code`.
fn print(lines: &[String], code: ExitCode) -> ExitCode {
    let mut output = std::io::stdout().lock();
    written(lines.iter().try_for_each(|line| writeln!(output, "{line}")), code)
}

/// `code`, unless the standard output could not be written.
fn written(result: std::io::Result<()>, code: ExitCode) -> ExitCode {
    // `println!` panics on a closed pipe (`| head`): the reader left, nothing to report.
    match result {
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
