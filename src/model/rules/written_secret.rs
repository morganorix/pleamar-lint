//! `written-secret`: a key written in the project, where everyone who reads it can take it (CWE-798).
//! Any text, comments included, that has the whole form of a known key is a fault ([`keys`], and the
//! private keys in PEM). A name that ends with `password`, `token`, `apiKey`… and receives a text of
//! 12 characters or more, without space, made of letters and digits, is a doubt.
//!
//! The secret itself is never repeated: the finding, the cache and the baseline hold the kind of the
//! key with its fingerprint, or the name that receives the text.

use crate::core::fingerprint::fingerprint;
use crate::model::ReadFile;
use crate::model::facts::secrets::{Named, keys};
use crate::model::finding::LineFinding;
use crate::model::level::Level;
use crate::model::rule::{Configurable, ReadingRule, Rule};
use crate::model::source::line_of;
use serde::Deserialize;
use std::ops::Range;

/// Name of the kind of rule.
pub const NAME: &str = "written-secret";

/// The known `keys` of `text`, one finding for each.
fn known(text: &str, keys: &[(&'static str, Range<usize>)]) -> Vec<LineFinding> {
    let found = keys.iter().map(|(kind, place)| {
        let line = line_of(text, place.start);
        let print = fingerprint(text.get(place.clone()).unwrap_or_default().as_bytes());
        let message = format!(
            "a whole {kind} is written here: whoever reads the project has it, and its history keeps it. Revoke it, then read the new one from a file out of the project"
        );
        LineFinding::new(line, message).with_source(format!("{kind} {print}"))
    });
    found.collect()
}

/// The doubt on the text that a name receives.
fn asked(Named { line, name }: &Named) -> LineFinding {
    let message = format!(
        "`{name}` receives a text that looks like a secret: is it a real one? If so, change it, then read it from a file out of the project"
    );
    LineFinding::doubt(*line, message).with_source(format!("text of `{name}`"))
}

/// `written-secret` has no option.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenSecretOptions {}

/// See the module documentation.
#[derive(Debug, Clone)]
pub struct WrittenSecret;

impl Configurable for WrittenSecret {
    type Options = WrittenSecretOptions;

    fn configured(_: WrittenSecretOptions) -> Result<Self, String> {
        Ok(Self)
    }
}

impl Rule for WrittenSecret {
    fn level(&self) -> Level {
        Level::Critical
    }

    fn check(&self, text: &str) -> Vec<LineFinding> {
        known(text, &keys(text))
    }
}

impl ReadingRule for WrittenSecret {
    fn check_read(&self, file: &ReadFile<'_>) -> Vec<LineFinding> {
        let secrets = file.secrets();
        let mut findings = known(file.source().text, &secrets.keys);
        let is_new = |one: &&Named| findings.iter().all(|key| key.line != one.line);
        let asked: Vec<LineFinding> = secrets.named.iter().filter(is_new).map(asked).collect();
        findings.extend(asked);
        findings
    }
}
