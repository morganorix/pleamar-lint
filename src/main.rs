//! `pleamar-lint [--config FILE] [--all] [ROOT]`: exit code 0 when green, 1 with findings,
//! 2 on a usage or configuration error.

use pleamar_lint::controller::{arguments, runner};
use pleamar_lint::view::report::{error_line, report_lines};
use std::process::ExitCode;

fn main() -> ExitCode {
    match arguments::parse(std::env::args().skip(1)).and_then(|request| runner::run(&request)) {
        Ok(report) => {
            println!("{}", report_lines(&report).join("\n"));
            if report.is_clean() { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        Err(error) => {
            eprintln!("{}", error_line(&error));
            ExitCode::from(2)
        }
    }
}
