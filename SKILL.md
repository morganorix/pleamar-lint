---
name: pleamar-lint
description: Lint a pleamar project (.plm, .luau, shell scripts) in under a second with one-line output. Use it after editing such a project, before declaring the work done.
---

# pleamar-lint

## Run

```sh
<skill folder>/target/release/pleamar-lint [--config FILE] [--all] [ROOT]
```

`ROOT` is the project folder (default: current folder). Build the binary once, in the skill folder:
`cargo build --release`.

## Read the output

- All green: one line, `pleamar-lint: ok (N files, M rules)`, exit code 0.
- Findings: one line each, `file:line: rule: message` (path from the root), sorted by file then line,
  then `pleamar-lint: N findings (M rules)`; exit code 1. Fix each line, run again.
- Usage or configuration error: one line `pleamar-lint: error: ...`, exit code 2.

## Allow one finding

Only when the code is right and the rule is wrong for this line: a comment on that line or the line above,
with a reason.

```
grid { columns: 8 }   // pleamar-lint: allow literal-outside-let -- the language wants a literal
```

Comments: `//` in `.plm`, `--` in `.luau`, `#` in `.sh`. A marker without a reason, or naming an unknown rule,
is itself a finding (`exception`).

## Configuration

`<project>/.pleamar-lint/config.toml`: which rules run and on which files. A rule absent from it does not run;
an unknown key is an error.

## More

- `docs/config.md`: configuration format.
- `docs/rules.md`: every rule, its options, faulty and correct examples.
