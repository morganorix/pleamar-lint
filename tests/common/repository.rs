//! A temporary git project, and the program run on it.

use crate::common::text;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Project(pub PathBuf);

impl Project {
    /// A repository on `main` holding `files`, committed.
    pub fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!("pleamar-lint-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let project = Self(root);
        for (path, content) in files {
            project.write(path, content);
        }
        project.git(&["init", "--quiet", "--initial-branch=main"]);
        project.commit();
        project
    }

    pub fn write(&self, path: &str, content: &str) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    pub fn git(&self, arguments: &[&str]) {
        let status = Command::new("git").arg("-C").arg(&self.0).args(arguments).status().unwrap();
        assert!(status.success(), "git {arguments:?}");
    }

    pub fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&["-c", "user.name=test", "-c", "user.email=test@example.com", "commit", "--quiet", "-m", "x"]);
    }

    /// Exit code and whole output of the program on the project, with `variables` set.
    pub fn run_with(&self, variables: &[(&str, &Path)], arguments: &[&str]) -> (i32, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_pleamar-lint"))
            .args(arguments)
            .arg(&self.0)
            .envs(variables.iter().copied())
            .output()
            .unwrap();
        (output.status.code().unwrap(), text(&output.stdout) + &text(&output.stderr))
    }

    pub fn run(&self, arguments: &[&str]) -> (i32, String) {
        self.run_with(&[], arguments)
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
