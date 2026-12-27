//! The folders of the user where the program keeps what must stay out of a project: closed to the others.

use crate::model::error::Error;
use std::env::var_os;
use std::ffi::OsString;
use std::fs::{self, DirBuilder};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::PathBuf;

/// The folder of the user for what is kept without git: `$XDG_CACHE_HOME/pleamar-lint`, else `~/.cache/pleamar-lint`.
///
/// # Errors
///
/// [`Error::ProjectRules`] when there is none, or when it cannot be trusted.
pub fn user_cache_folder() -> Result<PathBuf, Error> {
    private_folder("cache", "XDG_CACHE_HOME", ".cache", |name| var_os(name))
}

/// The folder of the user for what must last: `$XDG_STATE_HOME/pleamar-lint`, else `~/.local/state/pleamar-lint`.
///
/// # Errors
///
/// [`Error::ProjectRules`] when there is none, or when it cannot be trusted.
pub fn user_state_folder() -> Result<PathBuf, Error> {
    private_folder("state", "XDG_STATE_HOME", ".local/state", |name| var_os(name))
}

/// `pleamar-lint` in the folder that `variable` holds, else in `~/<default>` (a relative or empty value counts as
/// absent). Created with mode 0700; an existing one must belong to the user and be closed to the others, since
/// what is found there decides what runs. `usage` names it in the errors, `value` reads the variables.
fn private_folder(
    usage: &str,
    variable: &str,
    default: &str,
    value: impl Fn(&str) -> Option<OsString>,
) -> Result<PathBuf, Error> {
    let absolute = |name: &str| value(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let base = absolute(variable)
        .or_else(|| absolute("HOME").map(|path| path.join(default)))
        .ok_or_else(|| Error::ProjectRules(format!("no {usage} folder: set {variable} or HOME")))?;
    let folder = base.join("pleamar-lint");
    let failed = |error: std::io::Error| Error::ProjectRules(format!("{usage} folder `{}`: {error}", folder.display()));
    DirBuilder::new().recursive(true).mode(0o700).create(&folder).map_err(failed)?;
    let found = fs::metadata(&folder).map_err(failed)?;
    // `/proc/self` belongs to the user of this process.
    let user = fs::metadata("/proc/self").map_err(failed)?.uid();
    if !is_private(found.uid(), found.mode(), user) {
        return Err(Error::ProjectRules(format!(
            "{usage} folder `{}` must belong to you and be closed to others (chmod 700)",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn cache_folder_is_that_of_the_user_and_closed_to_others() {
        let root = std::env::temp_dir().join(format!("pleamar-lint-user-folders-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let cache_folder = |cache: Option<OsString>, home: Option<OsString>| {
            private_folder("cache", "CACHE", ".cache", |name| if name == "HOME" { home.clone() } else { cache.clone() })
        };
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
}
