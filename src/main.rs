//! `pleamar-lint [--config FILE] [--all] [--scope] [ROOT]`: exit code 0 when green, 1 with findings,
//! 2 on a usage or configuration error. A project with its own rules runs them through its binary.

use std::process::ExitCode;

fn main() -> ExitCode {
    pleamar_lint::program::skill_main()
}
