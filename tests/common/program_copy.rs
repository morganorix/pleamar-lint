//! A copy of the program, made to be run.

use std::path::Path;
use std::process::Command;

/// Copies the program to `copy`, then adds `appended` at its end. Both are done by another process:
/// a file open for writing here would be held by any child that another thread is starting, and
/// running it would then fail with "Text file busy".
pub fn copy_program(copy: &Path, appended: &str) {
    let status = Command::new("sh")
        .args(["-c", "cp -- \"$1\" \"$2\" && printf %s \"$3\" >> \"$2\"", "sh"])
        .arg(env!("CARGO_BIN_EXE_pleamar-lint"))
        .arg(copy)
        .arg(appended)
        .status()
        .unwrap();
    assert!(status.success(), "copy to {}", copy.display());
}
