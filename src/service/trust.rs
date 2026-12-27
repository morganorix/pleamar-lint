//! The agreement of the user before the rules of a project are built and run (`docs/project-rules.md`). It is kept
//! outside the project, which so cannot give it to itself.

use crate::core::fingerprint::{fingerprint, joined};
use crate::model::error::Error;
use crate::service::files::write_text_atomically;
use crate::service::git::working_copy;
use crate::service::user_folders::user_state_folder;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// Folder of the agreements, in the state folder of the user.
const AGREEMENTS: &str = "trusted";

/// What an agreement is about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Subject {
    /// The crate at `inside`, in the main working copy of the repository `common` and in its worktrees.
    Repository { common: PathBuf, inside: PathBuf },
    /// The crate at this path, and no other.
    Folder(PathBuf),
}

impl Subject {
    /// That of the crate `folder`. A `.git` can be a link, or a file that names the repository of someone else: a
    /// working copy is one of a repository only when that repository says so.
    fn of(folder: &Path) -> Result<Self, Error> {
        let folder = folder
            .canonicalize()
            .map_err(|error| Error::Read { path: folder.display().to_string(), message: error.to_string() })?;
        let found = working_copy(&folder).and_then(|(top, common)| {
            let (top, common) = (top.canonicalize().ok()?, common.canonicalize().ok()?);
            let inside = folder.strip_prefix(&top).ok()?.to_path_buf();
            has_working_copy(&common, &top).then_some(Self::Repository { common, inside })
        });
        Ok(found.unwrap_or(Self::Folder(folder)))
    }

    /// The name of its file: the bytes of the paths count, not how they are shown.
    fn file_name(&self) -> String {
        let print = |path: &Path| fingerprint(path.as_os_str().as_bytes());
        let parts = match self {
            Self::Repository { common, inside } => vec!["repository".to_owned(), print(common), print(inside)],
            Self::Folder(folder) => vec!["folder".to_owned(), print(folder)],
        };
        fingerprint(joined(&parts).as_bytes())
    }

    /// What its file says, for whoever opens it.
    fn text(&self) -> String {
        match self {
            Self::Repository { common, inside } => {
                format!("rules `{}` of the repository `{}`\n", inside.display(), common.display())
            }
            Self::Folder(folder) => format!("rules `{}`\n", folder.display()),
        }
    }
}

/// Whether `top` is the main working copy of the repository `common`, or one of its worktrees.
fn has_working_copy(common: &Path, top: &Path) -> bool {
    let own = top.join(".git");
    if fs::symlink_metadata(&own).is_ok_and(|found| found.is_dir()) && own == common {
        return true;
    }
    let Ok(worktrees) = fs::read_dir(common.join("worktrees")) else { return false };
    worktrees.flatten().any(|worktree| {
        let folder = worktree.path();
        // The path of the `.git` file of the worktree, from this folder when it is relative.
        fs::read_to_string(folder.join("gitdir")).is_ok_and(|written| {
            let own = folder.join(written.trim_end_matches('\n'));
            own.parent().and_then(|found| found.canonicalize().ok()).is_some_and(|found| found == top)
        })
    })
}

/// Whether the user agreed to run the crate of rules `folder`.
///
/// # Errors
///
/// [`Error::Read`] when the crate cannot be found, [`Error::ProjectRules`] when the state folder cannot be trusted.
pub fn is_given(folder: &Path) -> Result<bool, Error> {
    is_given_in(&user_state_folder()?, folder)
}

/// Writes that the user agreed to run the crate of rules `folder`.
///
/// # Errors
///
/// Those of [`is_given`], and [`Error::Read`] when it cannot be written.
pub fn give(folder: &Path) -> Result<(), Error> {
    give_in(&user_state_folder()?, folder)
}

fn is_given_in(state: &Path, folder: &Path) -> Result<bool, Error> {
    Ok(state.join(AGREEMENTS).join(Subject::of(folder)?.file_name()).is_file())
}

fn give_in(state: &Path, folder: &Path) -> Result<(), Error> {
    let subject = Subject::of(folder)?;
    write_text_atomically(&state.join(AGREEMENTS).join(subject.file_name()), &subject.text())
}

/// Where `cargo` builds a crate when it is asked for nothing else.
pub const BUILD_FOLDER: &str = "target";

/// Whether `cargo` may leave its builds in the crate `folder`: a file or a link named like [`BUILD_FOLDER`] is a source
/// like another.
#[must_use]
pub fn has_build(folder: &Path) -> bool {
    folder.join(BUILD_FOLDER).symlink_metadata().is_ok_and(|state| state.is_dir())
}

/// What `cargo`, run in the crate `folder`, follows outside its sources: the files that choose the compiler, the
/// programs that it runs and the code that it takes instead of a dependency, then the paths that its `Cargo.toml` names.
#[must_use]
pub fn followed_files(folder: &Path) -> Vec<PathBuf> {
    const NAMES: [&str; 5] =
        [".cargo/config.toml", ".cargo/config", "rust-toolchain.toml", "rust-toolchain", "Cargo.toml"];
    // `cargo` goes up from the folder where it runs, not along the links that lead to it.
    let Ok(folder) = folder.canonicalize() else { return Vec::new() };
    let manifest = folder.join("Cargo.toml");
    let found = folder.ancestors().flat_map(|parent| NAMES.map(|name| parent.join(name)));
    let mut followed: Vec<PathBuf> = found.filter(|path| *path != manifest && path.is_file()).collect();
    // `cargo` itself refuses a `Cargo.toml` that cannot be read.
    let table: toml::Table = fs::read_to_string(&manifest).ok().and_then(|text| text.parse().ok()).unwrap_or_default();
    let mut named = BTreeSet::new();
    named_paths(&table, &mut named);
    let outside = named.into_iter().filter_map(|path| folder.join(path).canonicalize().ok());
    // A build is not listed with the sources.
    let build = folder.join(BUILD_FOLDER);
    followed.extend(outside.filter(|path| !path.starts_with(&folder) || path.starts_with(&build)));
    followed
}

/// Adds to `named` the paths written in `table`, a part of a `Cargo.toml`: dependencies, sources, workspace.
fn named_paths<'table>(table: &'table toml::Table, named: &mut BTreeSet<&'table str>) {
    for (key, value) in table {
        let inner = value.as_array().map_or(std::slice::from_ref(value), Vec::as_slice);
        for value in inner {
            match value {
                toml::Value::Table(inner) => named_paths(inner, named),
                toml::Value::String(path) if ["path", "build", "workspace"].contains(&key.as_str()) => {
                    named.insert(path);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::process::Command;

    const CRATE: &str = ".pleamar-lint/rules";

    fn git(folder: &Path, arguments: &[&str]) {
        let status = Command::new("git").arg("-C").arg(folder).args(arguments).status().unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    /// The crate of rules of a new project in `root`.
    fn crate_in(root: &Path) -> PathBuf {
        let folder = root.join(CRATE);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("Cargo.toml"), "").unwrap();
        folder
    }

    #[test]
    fn an_agreement_covers_the_worktrees_and_cannot_be_borrowed() {
        let root = std::env::temp_dir().join(format!("pleamar-lint-trust-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (state, main) = (root.join("state"), root.join("main"));
        let own = crate_in(&main);
        git(&main, &["init", "--quiet", "--initial-branch=main"]);
        git(&main, &["add", "."]);
        git(&main, &["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "--quiet", "-m", "x"]);
        git(&main, &["worktree", "add", "--quiet", "../copy"]);
        let is_given = |folder: &Path| is_given_in(&state, folder).unwrap();
        assert!(!is_given(&own));
        give_in(&state, &own).unwrap();
        assert!(is_given(&own));
        assert!(is_given(&root.join("copy").join(CRATE)), "a worktree of the same repository");

        // Another crate dropped in the repository.
        assert!(!is_given(&crate_in(&main.join("dropped"))));

        // A `.git` that is a link to the repository.
        let linked = root.join("linked");
        let folder = crate_in(&linked);
        symlink(main.join(".git"), linked.join(".git")).unwrap();
        assert!(!is_given(&folder));

        // A `.git` file that names the repository, then the place of its worktree.
        let named = root.join("named");
        let folder = crate_in(&named);
        for place in [main.join(".git"), main.join(".git/worktrees/copy")] {
            fs::write(named.join(".git"), format!("gitdir: {}\n", place.display())).unwrap();
            assert!(!is_given(&folder), "{}", place.display());
        }

        // A repository of its own that says to share the other one.
        let shared = root.join("shared");
        let folder = crate_in(&shared);
        git(&shared, &["init", "--quiet"]);
        fs::write(shared.join(".git/commondir"), main.join(".git").to_str().unwrap()).unwrap();
        assert!(!is_given(&folder));

        // Without git, the path of the crate.
        let alone = root.join("alone");
        let folder = crate_in(&alone);
        give_in(&state, &folder).unwrap();
        assert!(is_given(&folder));
        fs::rename(&alone, root.join("moved")).unwrap();
        assert!(!is_given(&root.join("moved").join(CRATE)));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_cargo_follows_is_found_from_the_crate_up() {
        let root = std::env::temp_dir().join(format!("pleamar-lint-followed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let folder = crate_in(&root);
        let expected =
            [root.join(CRATE).join("rust-toolchain.toml"), root.join(".cargo/config.toml"), root.join("Cargo.toml")];
        for path in &expected {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "").unwrap();
        }
        let found: Vec<PathBuf> = followed_files(&folder).into_iter().filter(|path| path.starts_with(&root)).collect();
        assert_eq!(found, expected);

        // Through a link, `cargo` goes up from the folder itself.
        let link = root.join("link");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        let found: Vec<PathBuf> = followed_files(&link).into_iter().filter(|path| path.starts_with(&root)).collect();
        assert_eq!(found, expected);

        // What its `Cargo.toml` names elsewhere, and in its build folder.
        for path in ["beside", "patched"] {
            fs::create_dir_all(root.join(path)).unwrap();
        }
        fs::create_dir_all(folder.join("target")).unwrap();
        fs::write(folder.join("target/build.rs"), "").unwrap();
        fs::write(folder.join("main.rs"), "").unwrap();
        let manifest = "[package]\nbuild = 'target/build.rs'\n[[bin]]\npath = 'main.rs'\n\
                        [dependencies]\nbeside = { path = '../../beside' }\n\
                        [patch.crates-io]\nserde = { path = '../../patched' }\n";
        fs::write(folder.join("Cargo.toml"), manifest).unwrap();
        let named: Vec<PathBuf> = followed_files(&folder).into_iter().filter(|path| !expected.contains(path)).collect();
        for path in [root.join("beside"), root.join("patched"), folder.join("target/build.rs")] {
            assert!(named.contains(&path), "{named:?}");
        }
        assert!(!named.contains(&folder.join("main.rs")), "{named:?}");
        fs::remove_dir_all(&root).unwrap();
    }
}
