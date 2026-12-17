//! Rules of the example project.

use pleamar_lint::project::{Configurable, LineFinding, Rule, kind, main as run, numbered_lines};
use serde::Deserialize;
use std::process::ExitCode;

/// Options of `no-todo`.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoTodoOptions {
    word: String,
}

/// A line that still holds the word `word`.
struct NoTodo {
    word: String,
}

impl Configurable for NoTodo {
    type Options = NoTodoOptions;

    fn configured(options: NoTodoOptions) -> Result<Self, String> {
        if options.word.is_empty() { Err("option `word` is missing".to_owned()) } else { Ok(Self { word: options.word }) }
    }
}

impl Rule for NoTodo {
    fn check(&self, text: &str) -> Vec<LineFinding> {
        numbered_lines(text)
            .filter(|(_, line)| line.contains(&self.word))
            .map(|(number, _)| LineFinding::new(number, format!("`{}` left in the code", self.word)))
            .collect()
    }
}

fn main() -> ExitCode {
    run(&[kind::<NoTodo>("no-todo")])
}
