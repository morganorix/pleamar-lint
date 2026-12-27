//! `--help` and `--version`.

/// The help: one line per option, per `LINT*` variable and per exit code.
const HELP: &str = "\
usage: pleamar-lint [OPTIONS] [ROOT]

Checks the project in ROOT (default: the current folder), by default what changed since `main`.

Options:
  -h, --help               show this help and stop
  -V, --version            show the version and stop
  --config FILE            configuration file (default: ROOT/.pleamar-lint/config.toml)
  --all                    check every file
  --format text|json|github  form of the output of a check (default: text)
  --each                   one line per finding in the text output, without grouping
  --scope                  only list the files of the scope
  --write-baseline         note the faults already there, from the whole project
  --plan                   write the plan of the rules in report mode
  --init                   write a starting configuration
  --trust                  show the rules written by the project, and ask for your agreement to run them
  --structure              show how the project is built, and the first step for its common values
  --rename MAP             replace whole names as MAP says
  --fix [FILE...]          correct what can be proven (trailing spaces, useless exceptions,
                           statements sharing a line), then check
  --dry-run                with --rename or --fix: write nothing, --fix shows a diff
  --same-names BASE[..AFTER]  prove that only names changed
  --same-logic BASE[..AFTER]  prove that the Luau compiles to the same instructions
  --same-code BASE[..AFTER]   prove that only comments changed

Variables:
  LINT=all                 check everything, like --all
  LINT_BASE=REFERENCE      count the changes from this git reference instead of `main`
  LINT_ADD=\"FILE FILE\"     add files to the scope
  LINT_CACHE=0             do not use the remembered results
  LINT_FAILURES=1          run only the rules that failed last time
  LINT_TRUST=1             run the rules written by the project without your agreement (for a CI)

Exit codes:
  0  green, or done
  1  findings, a refused renaming or a proof that does not hold
  2  usage or configuration error, or a rule that could not run";

/// The lines of `--help`.
#[must_use]
pub fn help_lines() -> Vec<String> {
    HELP.lines().map(str::to_owned).collect()
}

/// The line of `--version`.
#[must_use]
pub fn version_line() -> String {
    format!("pleamar-lint {}", env!("CARGO_PKG_VERSION"))
}
