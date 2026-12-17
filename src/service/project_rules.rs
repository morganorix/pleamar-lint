//! Rules of a project: the crate `rules/` next to its configuration, built when it changes
//! (`docs/project-rules.md`).

use crate::core::fingerprint::fingerprint;
use crate::model::error::Error;
use crate::service::files::{project_files, running_program};
use crate::service::git::common_folder;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Folder of the crate, next to the configuration file.
const CRATE_FOLDER: &str = "rules";

/// Name of the binary the crate must build.
pub const BINARY: &str = "pleamar-lint-rules";

/// Length of the fingerprint of the crate path that names its build folder.
const FOLDER_NAME_LENGTH: usize = 16;

/// The binary of the project rules, built first when the crate, or this program, changed since its
/// last build; `None` when the project has no crate of rules (no `rules/Cargo.toml` next to
/// `configuration`). The build goes to [`target_folder`], never tracked.
///
/// # Errors
///
/// [`Error::Read`] when the crate cannot be read; [`Error::ProjectRules`] when it does not build.
pub fn binary(configuration: &Path, root: &Path) -> Result<Option<PathBuf>, Error> {
    let folder = configuration.parent().unwrap_or_else(|| Path::new(".")).join(CRATE_FOLDER);
    let manifest = folder.join("Cargo.toml");
    if !manifest.is_file() {
        return Ok(None);
    }
    let target = target_folder(&folder, root);
    let binary = target.join("release").join(BINARY);
    let stamp = target.join(format!("{BINARY}.fingerprint"));
    // This program is part of the crate: its library is a dependency of the rules.
    let program = running_program().map_or_else(String::new, |content| fingerprint(&content));
    let current = crate_fingerprint(&folder, &program)?;
    if binary.is_file() && fs::read_to_string(&stamp).is_ok_and(|recorded| recorded == current) {
        return Ok(Some(binary));
    }
    build(&manifest, &target)?;
    // The build may write `Cargo.lock`: the fingerprint is taken again after it.
    let built = crate_fingerprint(&folder, &program)?;
    fs::write(&stamp, built)
        .map_err(|error| Error::Read { path: stamp.display().to_string(), message: error.to_string() })?;
    Ok(Some(binary))
}

/// Build folder of the crate in `folder`: `<git common folder>/pleamar-lint/<crate>` (inside `.git`,
/// never tracked), or `<temporary folder>/pleamar-lint/<crate>` without git, so that the project files
/// never hold the build. `<crate>` is a fingerprint of the crate path: two worktrees, or two projects,
/// never share a build, and each one keeps its own between runs.
#[must_use]
pub fn target_folder(folder: &Path, root: &Path) -> PathBuf {
    let path = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    let full = fingerprint(path.display().to_string().as_bytes());
    let name = full.get(..FOLDER_NAME_LENGTH).unwrap_or(&full);
    common_folder(root).unwrap_or_else(|_| std::env::temp_dir()).join("pleamar-lint").join(name)
}

/// Fingerprint of every file of the crate in `folder` (its own build folder excluded) and of `program`.
fn crate_fingerprint(folder: &Path, program: &str) -> Result<String, Error> {
    let mut parts = vec![program.to_owned()];
    for path in project_files(folder)?.into_iter().filter(|path| !path.starts_with("target/")) {
        let content = fs::read(folder.join(&path))
            .map_err(|error| Error::Read { path: path.clone(), message: error.to_string() })?;
        parts.extend([path, fingerprint(&content)]);
    }
    Ok(fingerprint(parts.join("\n").as_bytes()))
}

/// `nice -n 19 cargo build --release -j 2` of the crate `manifest`, into `target`.
fn build(manifest: &Path, target: &Path) -> Result<(), Error> {
    let output = Command::new("nice")
        .args(["-n", "19", "cargo", "build", "--release", "--quiet", "-j", "2", "--bin", BINARY, "--manifest-path"])
        .arg(manifest)
        .arg("--target-dir")
        .arg(target)
        .output()
        .map_err(|error| Error::ProjectRules(format!("cannot run cargo: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    let first = errors
        .lines()
        .find(|line| line.starts_with("error"))
        .or_else(|| errors.lines().rfind(|line| !line.trim().is_empty()))
        .unwrap_or("no message");
    Err(Error::ProjectRules(format!("build failed: {first}")))
}
