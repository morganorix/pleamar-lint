//! Layers of the library: each folder of `src/` may only use itself and the folders below it.
//!
//! `core` (paths, fingerprints, file patterns) ← `model` (findings, rules, configuration) ←
//! `service` (outside access: files) ← `controller` (the runner). `view` (output) uses `core`,
//! `model` and `service`, never `controller`.
//! A file breaking the rule fails this test with its path and the offending path.
//!
//! The files are read as text: a path in a comment counts too, on purpose. A doc link to a higher
//! layer is a dependency of the documentation, and is refused like an import.
//! `model` must moreover stay without outside access (files, environment, network, processes).

#[path = "common/paths.rs"]
mod paths;

use paths::{rust_files, source, starts_of, use_tree};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Layers and what each one may use.
const LAYERS: [(&str, &[&str]); 5] = [
    ("core", &["core"]),
    ("model", &["core", "model"]),
    ("service", &["core", "model", "service"]),
    ("controller", &["core", "model", "service", "controller"]),
    ("view", &["core", "model", "service", "view"]),
];

/// What `src/` may hold besides the layer folders (hidden files, such as editor swap files, are ignored).
/// `program.rs` joins `controller` and `view`, like `main.rs`, so it stays outside the layers.
const ROOT_ENTRIES: [&str; 3] = ["lib.rs", "main.rs", "program.rs"];

/// Modules of `std` that reach outside the program, forbidden in `model` (no dependency of the
/// crate reaches outside: `full_moon`, `regex`, `serde`, `sha2` and `toml` only compute).
const OUTSIDE_STD: [&str; 6] = ["env", "fs", "io", "net", "os", "process"];

/// First segment of every `root::…` path in `text`, grouped imports included
/// (`crate::{core::pattern, service::files}` gives `core` and `service`).
fn first_segments(text: &str, root: &str) -> BTreeSet<String> {
    let prefix = format!("{root}::");
    starts_of(text, &prefix)
        .flat_map(|at| use_tree(text.get(at + prefix.len()..).unwrap_or_default()))
        .filter_map(|path| path.into_iter().next())
        .collect()
}

/// Every file of the layers, with its layer and text.
fn layer_files() -> Vec<(&'static str, PathBuf, String)> {
    let mut all = Vec::new();
    for (layer, _) in LAYERS {
        let mut files = Vec::new();
        rust_files(&source().join(layer), &mut files);
        assert!(!files.is_empty(), "no file in src/{layer}");
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            all.push((layer, file, text));
        }
    }
    all
}

fn shown(file: &Path) -> String {
    file.strip_prefix(source()).unwrap_or(file).display().to_string()
}

#[test]
fn source_holds_only_the_layers() {
    let layers: BTreeSet<&str> = LAYERS.iter().map(|&(name, _)| name).collect();
    let stray: Vec<String> = fs::read_dir(source())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            !name.starts_with('.') && !layers.contains(name.as_str()) && !ROOT_ENTRIES.contains(&name.as_str())
        })
        .collect();
    assert!(stray.is_empty(), "src/ holds entries outside the layers: {stray:?}");
}

#[test]
fn layers_only_use_lower_layers() {
    let layers: BTreeSet<&str> = LAYERS.iter().map(|&(name, _)| name).collect();
    let files = layer_files();
    let mut faults = Vec::new();
    for (layer, file, text) in &files {
        let allowed = LAYERS.iter().find(|(name, _)| name == layer).map_or(&[][..], |&(_, allowed)| allowed);
        for used in first_segments(text, "crate") {
            if layers.contains(used.as_str()) && !allowed.contains(&used.as_str()) {
                faults.push(format!("{} uses {used}", shown(file)));
            }
        }
    }
    assert!(faults.is_empty(), "layer rule broken:\n{}", faults.join("\n"));
}

/// Paths the detector cannot follow: `super::super::…` (climbs out of a folder) and an alias of the crate.
#[test]
fn no_path_hides_a_layer() {
    let faults: Vec<String> = layer_files()
        .iter()
        .filter(|(_, _, text)| text.contains("super::super") || starts_of(text, "crate as ").next().is_some())
        .map(|(_, file, _)| shown(file))
        .collect();
    assert!(faults.is_empty(), "write crate::<layer>::… instead of super::super or a crate alias in: {faults:?}");
}

#[test]
fn model_has_no_outside_access() {
    let outside_std: BTreeSet<String> = OUTSIDE_STD.iter().map(|&module| module.to_owned()).collect();
    let mut faults = Vec::new();
    for (layer, file, text) in layer_files() {
        if layer != "model" {
            continue;
        }
        for module in first_segments(&text, "std").intersection(&outside_std) {
            faults.push(format!("{} uses std::{module}", shown(&file)));
        }
    }
    assert!(faults.is_empty(), "outside access in model:\n{}", faults.join("\n"));
}

#[test]
fn detector_sees_plain_and_grouped_paths() {
    let text = "use crate::model::finding::Finding;\nuse crate::{service::{files, other::Thing}};\n\
                /// See [`crate::controller::engine`].\nmacro_rules! m { () => { $crate::view::x() } }\nother_crate::view::y();";
    assert_eq!(first_segments(text, "crate").into_iter().collect::<Vec<_>>(), ["controller", "model", "service"]);
    let std_paths = first_segments("use std::{fs, io::Write};\nstd::env::var(\"X\");", "std");
    assert_eq!(std_paths.into_iter().collect::<Vec<_>>(), ["env", "fs", "io"]);
}
