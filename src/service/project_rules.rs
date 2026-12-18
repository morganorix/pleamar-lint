//! Rules of a project: the crate `rules/` next to its configuration, built when it changes
//! (`docs/project-rules.md`).

use crate::core::fingerprint::fingerprint;
use crate::model::error::Error;
use crate::service::files::{project_files, running_program};
use crate::service::git::common_folder;
use std::env::var_os;
use std::ffi::OsString;
use std::fs::{self, DirBuilder};
use std::io::ErrorKind;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Folder of the crate, next to the configuration file.
const CRATE_FOLDER: &str = "rules";

/// Name of the binary the crate must build.
pub const BINARY: &str = "pleamar-lint-rules";

/// File of the crate that its build may write.
const LOCK_FILE: &str = "Cargo.lock";

/// Length of the fingerprint of the crate path that names its build folder.
const FOLDER_NAME_LENGTH: usize = 16;

/// The binary of the rules of a project, ready to run.
#[derive(Debug)]
pub struct Built {
    /// The binary.
    pub path: PathBuf,
    /// The crate changed while it was built: the build is not recorded, the next run builds again.
    pub changed_during_build: bool,
}

/// The binary of the project rules, built first when the crate, or this program, changed since its
/// last build; `None` when the project has no crate of rules (no `rules/Cargo.toml` next to
/// `configuration`). The build goes to [`target_folder`], never tracked.
///
/// # Errors
///
/// [`Error::Read`] when the crate cannot be read; [`Error::ProjectRules`] when it does not build, or
/// when the cache folder cannot be trusted.
pub fn binary(configuration: &Path, root: &Path) -> Result<Option<Built>, Error> {
    let folder = configuration.parent().unwrap_or_else(|| Path::new(".")).join(CRATE_FOLDER);
    let manifest = folder.join("Cargo.toml");
    if !manifest.is_file() {
        return Ok(None);
    }
    let target = target_folder(&folder, root)?;
    // This program is part of the crate: its library is a dependency of the rules.
    let program = running_program().map_or_else(String::new, |content| fingerprint(&content));
    built(&folder, &target, &program, || build(&manifest, &target)).map(Some)
}

/// Calls `compile` unless the recorded build of the crate is current, then records the build, but
/// only when the sources are the same after it as before.
fn built(
    folder: &Path,
    target: &Path,
    program: &str,
    compile: impl FnOnce() -> Result<(), Error>,
) -> Result<Built, Error> {
    let path = target.join("release").join(BINARY);
    let stamp = target.join(format!("{BINARY}.fingerprint"));
    let current = crate_fingerprint(folder, program, None)?;
    if path.is_file() && fs::read_to_string(&stamp).is_ok_and(|recorded| recorded == current) {
        return Ok(Built { path, changed_during_build: false });
    }
    let unrecorded =
        |error: std::io::Error| Error::Read { path: stamp.display().to_string(), message: error.to_string() };
    // The former record must not survive: it could match again a binary built from other sources.
    match fs::remove_file(&stamp) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(unrecorded(error)),
        _ => {}
    }
    // `Cargo.lock` is left out of the comparison: the build may write it.
    let before = crate_fingerprint(folder, program, Some(LOCK_FILE))?;
    compile()?;
    if crate_fingerprint(folder, program, Some(LOCK_FILE))? != before {
        return Ok(Built { path, changed_during_build: true });
    }
    fs::write(&stamp, crate_fingerprint(folder, program, None)?).map_err(unrecorded)?;
    Ok(Built { path, changed_during_build: false })
}

/// Runs the binary of the rules with `arguments` and the variables of this process.
///
/// # Errors
///
/// [`Error::ProjectRules`] when it cannot be run, or ends otherwise than `pleamar-lint` does (exit
/// code 0, 1 or 2): a panic, a signal. The exit code of the returned output is one of these three.
pub fn run(binary: &Path, arguments: impl IntoIterator<Item = OsString>) -> Result<(u8, Output), Error> {
    let output = Command::new(binary)
        .args(arguments)
        .output()
        .map_err(|error| Error::ProjectRules(format!("cannot run `{}`: {error}", binary.display())))?;
    if let Some(code) = output.status.code().and_then(|code| u8::try_from(code).ok()).filter(|code| *code <= 2) {
        return Ok((code, output));
    }
    let errors = String::from_utf8_lossy(&output.stderr);
    let first = errors.lines().find(|line| !line.trim().is_empty()).unwrap_or("no message");
    let end = output.status.code().map_or_else(|| "a signal".to_owned(), |code| format!("exit code {code}"));
    Err(Error::ProjectRules(format!("`{}` ended with {end}: {first}", binary.display())))
}

/// Build folder of the crate in `folder`: `<git common folder>/pleamar-lint/<crate>` (inside `.git`,
/// never tracked), or `<user cache>/pleamar-lint/<crate>` without git (mode 0700), so that
/// the project files never hold the build. `<crate>` is a fingerprint of the crate path: two
/// worktrees, or two projects, never share a build, and each one keeps its own between runs.
///
/// # Errors
///
/// [`Error::ProjectRules`] without git, when the cache folder cannot be trusted.
pub fn target_folder(folder: &Path, root: &Path) -> Result<PathBuf, Error> {
    let path = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
    let full = fingerprint(path.display().to_string().as_bytes());
    let name = full.get(..FOLDER_NAME_LENGTH).unwrap_or(&full);
    let base = match common_folder(root) {
        Ok(git) => git.join("pleamar-lint"),
        Err(_) => user_cache_folder()?,
    };
    Ok(base.join(name))
}

/// The folder of the user for what is kept without git, closed to the others.
///
/// # Errors
///
/// [`Error::ProjectRules`] when there is none, or when it cannot be trusted.
pub fn user_cache_folder() -> Result<PathBuf, Error> {
    cache_folder(var_os("XDG_CACHE_HOME"), var_os("HOME"))
}

/// `<cache>/pleamar-lint`, where `<cache>` is `cache_home` (`XDG_CACHE_HOME`), else `<home>/.cache`
/// (a relative or empty value counts as absent). Created with mode 0700; an existing one must belong
/// to the user and be closed to the others, since a binary found there is run.
fn cache_folder(cache_home: Option<OsString>, home: Option<OsString>) -> Result<PathBuf, Error> {
    let absolute = |value: Option<OsString>| value.map(PathBuf::from).filter(|path| path.is_absolute());
    let cache = absolute(cache_home)
        .or_else(|| absolute(home).map(|path| path.join(".cache")))
        .ok_or_else(|| Error::ProjectRules("no cache folder: set XDG_CACHE_HOME or HOME".to_owned()))?;
    let folder = cache.join("pleamar-lint");
    let failed = |error: std::io::Error| Error::ProjectRules(format!("cache folder `{}`: {error}", folder.display()));
    DirBuilder::new().recursive(true).mode(0o700).create(&folder).map_err(failed)?;
    let found = fs::metadata(&folder).map_err(failed)?;
    // `/proc/self` belongs to the user of this process.
    let user = fs::metadata("/proc/self").map_err(failed)?.uid();
    if !is_private(found.uid(), found.mode(), user) {
        return Err(Error::ProjectRules(format!(
            "cache folder `{}` must belong to you and be closed to others (chmod 700)",
            folder.display()
        )));
    }
    Ok(folder)
}

/// Whether a folder of `owner` with `mode` is reserved to `user`.
#[expect(clippy::verbose_bit_mask, reason = "permission bits read better as a mask")]
fn is_private(owner: u32, mode: u32, user: u32) -> bool {
    owner == user && mode & 0o077 == 0
}

/// Fingerprint of every file of the crate in `folder` (its own build folder and `ignored` excluded)
/// and of `program`.
fn crate_fingerprint(folder: &Path, program: &str, ignored: Option<&str>) -> Result<String, Error> {
    let mut parts = vec![program.to_owned()];
    for path in project_files(folder)?.into_iter().filter(|path| !path.starts_with("target/")) {
        if ignored == Some(path.as_str()) {
            continue;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// An empty folder of its own for one test.
    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("pleamar-lint-rules-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn cache_folder_is_that_of_the_user_and_closed_to_others() {
        let root = scratch("cache");
        let home = root.join("home");
        let chosen = cache_folder(Some(root.join("xdg").into()), Some(home.clone().into())).unwrap();
        assert_eq!(chosen, root.join("xdg/pleamar-lint"));
        let fallback = cache_folder(Some("relative".into()), Some(home.clone().into())).unwrap();
        assert_eq!(fallback, home.join(".cache/pleamar-lint"));
        assert_eq!(fs::metadata(&fallback).unwrap().mode() & 0o777, 0o700);
        fs::set_permissions(&fallback, fs::Permissions::from_mode(0o750)).unwrap();
        let refused = cache_folder(None, Some(home.clone().into())).unwrap_err().to_string();
        assert!(refused.contains("must belong to you"), "{refused}");
        assert!(cache_folder(None, None).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn folder_of_another_user_is_not_private() {
        assert!(is_private(1000, 0o40700, 1000));
        assert!(!is_private(0, 0o40700, 1000));
        assert!(!is_private(1000, 0o40701, 1000));
    }

    #[test]
    fn crate_changed_during_its_build_is_built_again() {
        let root = scratch("race");
        let (folder, target) = (root.join("rules"), root.join("target"));
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(target.join("release")).unwrap();
        fs::write(folder.join("main.rs"), "old").unwrap();
        let mut builds = 0;
        let mut run_once = |written: &str, content: &str| {
            built(&folder, &target, "program", || {
                builds += 1;
                fs::write(target.join("release").join(BINARY), "").unwrap();
                fs::write(folder.join(written), content).unwrap();
                Ok(())
            })
            .unwrap()
            .changed_during_build
        };
        assert!(run_once("main.rs", "new"));
        // Not recorded: built again. Writing `Cargo.lock` is not a change of the sources.
        assert!(!run_once(LOCK_FILE, "locked"));
        assert!(!run_once("main.rs", "never built"));
        assert_eq!(builds, 2);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn other_exit_code_of_the_rules_is_one_error_line() {
        let shell = |script: &str| run(Path::new("/bin/sh"), ["-c", script].map(OsString::from));
        assert_eq!(shell("exit 1").unwrap().0, 1);
        let error = shell("echo boom >&2; echo more >&2; exit 101").unwrap_err().to_string();
        assert_eq!(error, "project rules: `/bin/sh` ended with exit code 101: boom");
        let error = shell("kill -9 $$").unwrap_err().to_string();
        assert!(error.contains("ended with a signal"), "{error}");
    }
}
