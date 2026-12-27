//! Rules of a project: the crate `rules/` next to its configuration, built when it changes
//! (`docs/project-rules.md`).

use crate::core::fingerprint::fingerprint;
use crate::model::error::Error;
use crate::service::cache::{Cache, KEPT_FOLDER};
use crate::service::files::{every_file, write_text_atomically};
use crate::service::git::common_folder;
use crate::service::trust::{self, BUILD_FOLDER};
use crate::service::user_folders::user_cache_folder;
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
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

/// File of a build folder that holds the path of its crate.
const NOTE_FILE: &str = "crate";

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
/// `configuration`). The build goes to [`target_folder`], never tracked. Nothing is built nor run before the user
/// agreed to it (`trust`), unless `is_trusted` says so.
///
/// # Errors
///
/// [`Error::Untrusted`] without that agreement; [`Error::Read`] when the crate cannot be read; [`Error::ProjectRules`] when it does not build, or
/// when the cache folder cannot be trusted.
pub fn binary(configuration: &Path, root: &Path, is_trusted: bool) -> Result<Option<Built>, Error> {
    let Some(folder) = crate_folder(configuration) else { return Ok(None) };
    if !is_trusted && !trust::is_given(&folder)? {
        return Err(Error::Untrusted { folder: folder.display().to_string(), root: root.display().to_string() });
    }
    let target = target_folder(&folder, root)?;
    // This program is part of the crate: its library is a dependency of the rules.
    let kept = match common_folder(root) {
        Ok(git) => Cache::new(&git),
        Err(_) => Cache::new(&user_cache_folder()?),
    };
    let program = kept.running_program().unwrap_or_default();
    let done = built(&folder, &target, &program, || {
        build(&folder, &target)?;
        if let Some(builds) = target.parent() {
            forget_lost_builds(builds);
        }
        Ok(())
    });
    note_crate(&target, &folder);
    done.map(Some)
}

/// Removes everything that the lint keeps in the repository of `root`: a project received with its `.git` may bring a
/// binary there, or what `cargo` would take as already built. The folder used without git is one of the user.
///
/// # Errors
///
/// [`Error::Read`] when it cannot be removed.
pub fn forget_builds(root: &Path) -> Result<(), Error> {
    let Ok(git) = common_folder(root) else { return Ok(()) };
    let kept = git.join(KEPT_FOLDER);
    match fs::remove_dir_all(&kept) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(Error::Read { path: kept.display().to_string(), message: error.to_string() })
        }
        _ => Ok(()),
    }
}

/// The crate of rules next to `configuration`, if there is one.
#[must_use]
pub fn crate_folder(configuration: &Path) -> Option<PathBuf> {
    // `config.toml` alone has an empty parent, which no program can start in.
    let beside = configuration.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    Some(beside.join(CRATE_FOLDER)).filter(|folder| folder.join("Cargo.toml").is_file())
}

/// Writes in the build folder `target` the path of its crate `folder`, unless it says it already: a build folder
/// may be the copy of another one. Never before the build: `cargo` marks the folders that it creates as not
/// worth a backup. A path that is not UTF-8 is not written.
fn note_crate(target: &Path, folder: &Path) {
    let Ok(folder) = folder.canonicalize() else { return };
    let Some(path) = folder.to_str() else { return };
    let note = target.join(NOTE_FILE);
    if target.is_dir() && !fs::read_to_string(&note).is_ok_and(|written| written == path) {
        // Without its note, the folder is only never removed.
        let _ = write_text_atomically(&note, path);
    }
}

/// Removes from `builds` the build folders whose crate is no longer there (a removed worktree). A folder goes
/// only when its note says a path that is gone and that gives this very folder its name.
fn forget_lost_builds(builds: &Path) {
    let Ok(entries) = fs::read_dir(builds) else { return };
    for entry in entries.flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())) {
        let Ok(noted) = fs::read_to_string(entry.path().join(NOTE_FILE)) else { continue };
        let is_lost = Path::new(&noted).join("Cargo.toml").try_exists().is_ok_and(|is_there| !is_there);
        if is_lost && entry.file_name().to_str() == Some(&folder_name(&noted)) {
            // What cannot be removed now is looked at again by the next build.
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The name of the build folder of the crate at `path`.
fn folder_name(path: &str) -> String {
    let mut name = fingerprint(path.as_bytes());
    name.truncate(FOLDER_NAME_LENGTH);
    name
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
    write_text_atomically(&stamp, &crate_fingerprint(folder, program, None)?)?;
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
    let base = match common_folder(root) {
        Ok(git) => git.join(KEPT_FOLDER),
        Err(_) => user_cache_folder()?,
    };
    Ok(base.join(folder_name(&path.display().to_string())))
}

/// Fingerprint of every file of the crate in `folder` (its own build folder and `ignored` excluded)
/// and of `program`.
fn crate_fingerprint(folder: &Path, program: &str, ignored: Option<&str>) -> Result<String, Error> {
    let mut parts = vec![program.to_owned()];
    let has_build = trust::has_build(folder);
    for path in every_file(folder, |path| has_build && path == BUILD_FOLDER)? {
        if ignored == Some(path.as_str()) {
            continue;
        }
        let content = fs::read(folder.join(&path))
            .map_err(|error| Error::Read { path: path.clone(), message: error.to_string() })?;
        parts.extend([path, fingerprint(&content)]);
    }
    Ok(fingerprint(parts.join("\n").as_bytes()))
}

/// `nice -n 19 cargo build --release -j 2` of the crate `folder`, into `target`. It runs in the crate: from another
/// folder, `cargo` would follow the `.cargo/config.toml` found there, which can name programs to run.
fn build(folder: &Path, target: &Path) -> Result<(), Error> {
    let output = Command::new("nice")
        .args([
            "-n",
            "19",
            "cargo",
            "build",
            "--release",
            "--quiet",
            "-j",
            "2",
            "--bin",
            BINARY,
            "--manifest-path",
            "Cargo.toml",
        ])
        .arg("--target-dir")
        .arg(target)
        .current_dir(folder)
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

    /// An empty folder of its own for one test.
    fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("pleamar-lint-rules-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn only_the_builds_of_a_crate_that_is_gone_are_removed() {
        let root = fs::canonicalize(scratch("lost")).unwrap();
        let builds = root.join("builds");
        let crate_folder = |name: &str| {
            let folder = root.join(name).join("rules");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("Cargo.toml"), "").unwrap();
            folder
        };
        // The build folder of `folder`, whose note is written by the use of `noted`.
        let build_of = |folder: &Path, noted: Option<&Path>| {
            let target = builds.join(folder_name(folder.to_str().unwrap()));
            fs::create_dir_all(&target).unwrap();
            if let Some(noted) = noted {
                note_crate(&target, noted);
            }
            target
        };
        let (here, gone, copied, silent) =
            (crate_folder("here"), crate_folder("gone"), crate_folder("copied"), crate_folder("silent"));
        // Copied from another one with its note, and not used since.
        let kept = [build_of(&here, Some(&here)), build_of(&copied, Some(&gone)), build_of(&silent, None)];
        let lost = build_of(&gone, Some(&gone));
        let outside = root.join("outside");
        fs::rename(&lost, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &lost).unwrap();
        for name in ["gone", "copied", "silent"] {
            fs::remove_dir_all(root.join(name)).unwrap();
        }
        forget_lost_builds(&builds);
        assert!(outside.join(NOTE_FILE).is_file(), "a link is not followed");
        fs::remove_file(&lost).unwrap();
        fs::rename(&outside, &lost).unwrap();
        forget_lost_builds(&builds);
        assert!(!lost.exists());
        assert!(kept.iter().all(|folder| folder.is_dir()));

        // Used by its own crate, the copy says so.
        let copied = crate_folder("copied");
        note_crate(&kept[1], &copied);
        assert_eq!(fs::read_to_string(kept[1].join(NOTE_FILE)).unwrap(), copied.to_str().unwrap());
        fs::remove_dir_all(&root).unwrap();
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
