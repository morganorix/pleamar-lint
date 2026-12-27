//! The program from its arguments to its exit code: outside the layers, like `main.rs`, since it
//! joins the runner (`controller`) and the output (`view`). Shared by `pleamar-lint` and by the
//! binary of the rules of a project (`docs/project-rules.md`).

use crate::controller::arguments::{self, Action, Information, Request};
use crate::controller::runner::{self, Outcome};
use crate::controller::{fix, proofs, rename, starter, structure, trust};
use crate::model::arrangement::Detail;
use crate::model::error::Error;
use crate::model::format::Format;
use crate::model::rules::Kind;
use crate::service::files::folder_to;
use crate::service::git::protects;
use crate::service::project_rules::{self, Built};
use crate::view::choice::output_of;
use crate::view::help::{help_lines, version_line};
use crate::view::output::{Check, Printed};
use crate::view::report::{
    diff_lines, error_line, fixed_line, left_lines, plan_lines, proof_lines, rename_lines, started_line, trust_lines,
    written_line,
};
use std::borrow::Cow;
use std::io::{ErrorKind, IsTerminal, Write};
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
    match project_rules::binary(&request.configuration, &request.root, request.is_trusted) {
        Ok(Some(built)) => delegate(&built),
        Ok(None) => check(&request, &[]),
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
            None => check(&request, project),
        },
        Err(error) => fail(&error_line(&error)),
    }
}

/// Checks, after correcting when `--fix` asks for it.
fn check(request: &Request, project: &[Kind]) -> ExitCode {
    let Some(asked) = &request.fix else {
        return finish(request, runner::run_with(request, project), None);
    };
    let correction = match fix::run(request, asked, project) {
        Ok(correction) => correction,
        Err(error) => return fail(&error_line(&error)),
    };
    let fixed = (correction.faults, correction.changes.len());
    let mut said = left_lines(&correction.left);
    if asked.dry_run {
        let mut lines = diff_lines(&correction.changes);
        lines.append(&mut said);
        lines.push(fixed_line(fixed.0, fixed.1, true));
        if let Outcome::Incomplete { errors, .. } = &correction.outcome {
            let failed: Vec<String> = errors.iter().map(|error| error_line(error)).collect();
            tell(&failed);
            return print(&lines, ExitCode::from(2));
        }
        return print(&lines, ExitCode::from(u8::from(!correction.changes.is_empty())));
    }
    // The JSON object is alone on the standard output.
    if request.format == Format::Json {
        tell(&said);
    } else {
        said.push(fixed_line(fixed.0, fixed.1, false));
        let shown = print(&said, ExitCode::SUCCESS);
        if shown != ExitCode::SUCCESS {
            return shown;
        }
    }
    finish(request, Ok(correction.outcome), Some(fixed))
}

/// Writes `lines` on the error output.
fn tell(lines: &[String]) {
    let mut output = std::io::stderr().lock();
    // Nowhere left to report a failure to write the error output.
    let _ = lines.iter().try_for_each(|line| writeln!(output, "{}", visible(line)));
}

/// The help or the version, printed when asked for.
fn informed() -> Option<ExitCode> {
    let lines = match arguments::information(std::env::args_os().skip(1))? {
        Information::Help => help_lines(),
        Information::Version => vec![version_line()],
    };
    Some(print(&lines, ExitCode::SUCCESS))
}

/// Starts a configuration, asks for an agreement, shows the structure, renames or proves: exit code 0 when done or proven, 1 when refused or not proven, 2 on error.
fn perform(Request { root, configuration, format, cache, .. }: &Request, action: &Action) -> ExitCode {
    let done = match action {
        Action::Start => {
            starter::run(configuration).map(|()| (Printed::lines(vec![started_line(configuration)]), true))
        }
        Action::Trust => ask_trust(configuration, root).map(|(line, is_given)| (Printed::lines(vec![line]), is_given)),
        Action::Structure => {
            // Only the standard output is kept: `--structure` writes nothing on the error output.
            let render = |structure::Report { map, advice, review }: &structure::Report| {
                output_of(*format, String::new()).structure(map, advice, review).output
            };
            structure::run(root, configuration, *format, *cache, render).map(|lines| (Printed::lines(lines), true))
        }
        Action::Rename { map, dry_run } => rename::run(root, configuration, map, *dry_run)
            .map(|renaming| (Printed::lines(rename_lines(&renaming, *dry_run)), renaming.refusals.is_empty())),
        Action::Prove { proof, base, after } => proofs::run(root, configuration, *proof, base, after.as_deref())
            .map(|proven| (Printed::lines(proof_lines(*proof, &proven.deviations, proven.files)), proven.holds())),
    };
    match done {
        Ok((printed, true)) => emit(&printed, ExitCode::SUCCESS),
        Ok((printed, false)) => emit(&printed, ExitCode::from(1)),
        Err(error) => fail(&error_line(&error)),
    }
}

/// Shows what the rules of the project would run and asks for the agreement to it: the line that says how it ended,
/// and whether nothing prevents them from running.
fn ask_trust(configuration: &Path, root: &Path) -> Result<(String, bool), Error> {
    let said = |line: &str| format!("pleamar-lint: {line}");
    let Some(offer) = trust::offer(configuration)? else {
        return Ok((said("this project has no rules of its own: nothing to agree to"), true));
    };
    if offer.is_given {
        return Ok((said("you already agreed to run the rules of this project"), true));
    }
    // A program that runs the lint on its own has no terminal: it cannot agree instead of the user.
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(Error::ProjectRules("`--trust` asks a question: type it in a terminal".to_owned()));
    }
    let failed = |error: std::io::Error| Error::ProjectRules(format!("no answer: {error}"));
    let mut output = std::io::stdout();
    // Nothing is asked about what could not be shown.
    trust_lines(&offer.folder, &offer.files, &offer.followed)
        .iter()
        .try_for_each(|line| writeln!(output, "{}", visible(line)))
        .and_then(|()| write!(output, "Run it from now on? [y/N] "))
        .and_then(|()| output.flush())
        .map_err(failed)?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).map_err(failed)?;
    if !["y", "yes"].contains(&answer.trim().to_lowercase().as_str()) {
        return Ok((said("not agreed: nothing changed"), false));
    }
    trust::accept(&offer, root)?;
    Ok((said("agreed: the rules of this project now run"), true))
}

/// The request of the command line and of the `LINT*` variables.
fn request() -> Result<Request, Error> {
    // Before git is asked anything about the project.
    let given = utf8_arguments().and_then(|given| protects().map(|()| given).map_err(Error::Command));
    given.and_then(arguments::parse).map(|mut request| {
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
    if code == 2
        && let Some(option) = refused_option(&output.stderr)
    {
        return fail(&error_line(&Error::ProjectRules(format!(
            "built against an older pleamar-lint that does not know `{option}`: update the `pleamar-lint` \
             dependency of `.pleamar-lint/rules/Cargo.toml`"
        ))));
    }
    // Nowhere left to report a failure to write the error output.
    let _ = std::io::stderr().write_all(&output.stderr);
    written(std::io::stdout().write_all(&output.stdout), ExitCode::from(code))
}

/// The recent option that the binary of a project says, in its error output, not to know.
fn refused_option(errors: &[u8]) -> Option<&'static str> {
    let errors = String::from_utf8_lossy(errors);
    ["--format", "--fix", "--each"].into_iter().find(|option| errors.contains(&format!("unknown option `{option}`")))
}

/// Prints a check in the form asked for.
fn show(request: &Request, check: &Check<'_>, code: ExitCode) -> ExitCode {
    let folder = match request.format {
        Format::Github => folder_to(&request.root),
        Format::Text | Format::Json => String::new(),
    };
    emit(&output_of(request.format, folder).printed(check), code)
}

/// Writes `printed` on both outputs and returns `code`, unless the standard output could not be
/// written.
fn emit(printed: &Printed, code: ExitCode) -> ExitCode {
    let shown = print(&printed.output, code);
    tell(&printed.errors);
    shown
}

/// Prints the outcome of a run and returns its exit code.
fn finish(request: &Request, outcome: Result<Outcome, Error>, fixed: Option<(usize, usize)>) -> ExitCode {
    let detail = if request.each { Detail::Each } else { Detail::Grouped };
    match outcome {
        Ok(Outcome::Listed { files, reason }) => {
            if let Some(reason) = reason {
                // The list stays alone on the standard output; the reason is only information.
                tell(&[format!("scope: all ({reason})")]);
            }
            // The exact names: scripts read them.
            print_exactly(files.iter().map(|file| Cow::Borrowed(file.as_str())), ExitCode::SUCCESS)
        }
        Ok(Outcome::Written { added, removed, total }) => {
            print(&[written_line(added, removed, total)], ExitCode::SUCCESS)
        }
        Ok(Outcome::Planned { entries, doubts }) => print(&plan_lines(&entries, &doubts), ExitCode::SUCCESS),
        Ok(Outcome::Checked { report, summary, levels }) => {
            let code = if report.is_clean() { ExitCode::SUCCESS } else { ExitCode::from(1) };
            let check = Check { report: &report, summary: &summary, levels: &levels, detail, errors: &[], fixed };
            show(request, &check, code)
        }
        Ok(Outcome::Incomplete { report, summary, levels, errors }) => {
            let check = Check { report: &report, summary: &summary, levels: &levels, detail, errors: &errors, fixed };
            show(request, &check, ExitCode::from(2))
        }
        Err(error) => fail(&error_line(&error)),
    }
}

/// Writes `lines`, made [`visible`], on the standard output and returns `code`.
fn print(lines: &[String], code: ExitCode) -> ExitCode {
    print_exactly(lines.iter().map(|line| visible(line)), code)
}

/// Writes `lines` on the standard output as they are and returns `code`.
fn print_exactly<'a>(mut lines: impl Iterator<Item = Cow<'a, str>>, code: ExitCode) -> ExitCode {
    let mut output = std::io::stdout().lock();
    written(lines.try_for_each(|line| writeln!(output, "{line}")), code)
}

/// `line` with `\u{fffd}` in place of its control characters, tabulation aside, and of those that end a line, turn the
/// order of a text or show nothing: a name read in a project could otherwise move the cursor of the terminal, write a
/// line that looks like one of the lint, or show itself as another name.
fn visible(line: &str) -> Cow<'_, str> {
    let is_hidden = |character: char| {
        (character.is_control() && character != '\t')
            || matches!(character, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}')
            || matches!(character, '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}')
            || matches!(character, '\u{e0000}'..='\u{e007f}')
    };
    // The end of a Windows line changes nothing there, and `patch` needs it in what `--dry-run` shows.
    let (text, end) = line.strip_suffix('\r').map_or((line, ""), |text| (text, "\r"));
    if text.contains(is_hidden) {
        Cow::Owned(format!("{}{end}", text.replace(is_hidden, "\u{fffd}")))
    } else {
        Cow::Borrowed(line)
    }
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
    let _ = writeln!(std::io::stderr(), "{}", visible(line));
    ExitCode::from(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_control_character_never_reaches_the_terminal() {
        assert_eq!(visible("a\u{1b}[2Jb\nc\rd\u{9b}e\tf é"), "a\u{fffd}[2Jb\u{fffd}c\u{fffd}d\u{fffd}e\tf é");
        assert!(matches!(visible("plain\ttext"), Cow::Borrowed(_)));
        assert_eq!(visible("a\u{202e}b\u{2066}c\u{2028}d"), "a\u{fffd}b\u{fffd}c\u{fffd}d");
        assert_eq!(visible("a\u{200b}b\u{200e}c\u{200f}d\u{61c}e"), ["a", "b", "c", "d", "e"].join("\u{fffd}"));
        assert_eq!(visible("a\u{ad}b\u{180e}c\u{2060}d\u{e0041}e"), ["a", "b", "c", "d", "e"].join("\u{fffd}"));
        // Persian and the joined emoji are written with the first two; the last one starts a file, and `patch` needs it.
        assert!(matches!(visible("\u{200c}\u{200d}\u{feff}"), Cow::Borrowed(_)));
        // The end of a Windows line stays.
        assert!(matches!(visible("+local a = 1\r"), Cow::Borrowed(_)));
        assert_eq!(visible("a\rb\r"), "a\u{fffd}b\r");
    }

    #[test]
    fn an_option_unknown_to_the_project_binary_is_named() {
        for option in ["--format", "--fix", "--each"] {
            let errors = format!("pleamar-lint: error: unknown option `{option}`; usage");
            assert_eq!(refused_option(errors.as_bytes()), Some(option));
        }
    }
}
