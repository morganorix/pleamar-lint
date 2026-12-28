//! Outside access: files, git, the cache, external tools.

pub mod cache;
pub mod configuration;
pub(crate) mod cores;
pub mod files;
pub mod git;
pub mod installed_copy;
pub mod project_rules;
pub mod tools;
pub mod trust;
pub mod user_folders;
pub mod versions;
