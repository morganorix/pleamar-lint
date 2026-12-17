# Configuration

Each project keeps its configuration in `<project>/.pleamar-lint/config.toml`; `--config FILE` gives another one.
Nothing specific to a project is written in the program.

```toml
[rules.<rule>]
enabled = true                 # optional, default true
files = ["src/**/*.plm"]       # required, not empty: patterns of the files the rule reads
exclude = ["tests/old.plm"]    # optional: patterns left out among `files`

[rules.<rule>.options]         # optional: options of the rule (see rules.md)
```

- **A rule absent from `[rules]` does not run.** `enabled = false` turns a configured rule off.
- **Patterns** are relative to the project root, with `/`: `*` matches any characters inside one folder or file
  name, and a whole `**` segment matches any number of folders (none included). `src/View/Page/*.plm` reads the
  pages but not their sub-folders; `**/*.sh` reads every shell script. `.git` folders and symbolic links are never
  read.
- **Unknown keys are errors**, at every level (rule name, setting, option): a typo stops the run with exit code 2
  and one line, `pleamar-lint: error: <file>:<line>: unknown field ...`, instead of silencing a rule.

The rules and their options: [rules.md](rules.md).
