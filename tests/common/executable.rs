//! A script of a test, made to be run directly.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Writes `content` to `path` and makes it executable, creating the folders above it. Another
/// process writes the file: open for writing here, it would be held by any child that another
/// thread is starting, and running it would then fail with "Text file busy".
pub fn write_executable(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let status = Command::new("sh")
        .args(["-c", "printf %s \"$2\" > \"$1\" && chmod 755 -- \"$1\"", "sh"])
        .arg(path)
        .arg(content)
        .status()
        .unwrap();
    assert!(status.success(), "write {}", path.display());
}
