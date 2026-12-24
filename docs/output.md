# Output formats

`--format text|json|github` chooses who reads the result of a check. The default is `text`: one line when all is
green, one line per finding otherwise. The exit codes are the same in the three formats: 0 green, 1 findings,
2 error.

A usage or configuration error is always one line on the error output, with exit code 2, whatever the format.
`json` and `github` only go with a check (`json` also with `--structure`, see [structure.md](structure.md)): they are refused with `--init`, `--rename`, `--same-*`, `--scope`,
`--plan` and `--write-baseline`. See `pleamar-lint --help` for every option.

## json

One object on one line of the standard output.

| Field | Content |
|---|---|
| `format_version` | `1` |
| `version` | version of pleamar-lint |
| `complete` | `false` when a rule could not run (exit code 2): the result is partial |
| `errors` | one text per rule that could not run |
| `findings` | faults, which make exit code 1 |
| `doubts` | questions to check in the code; they never fail a run |
| `reported` | faults of the rules in report mode; they never fail a run |
| `summary` | `files` read, `rules` run, `baselined` faults kept quiet; on a partial check, `scope` with `changed`, `dependents` and `added` files; after `--fix`, `fixed` with `faults` and `files` |

Each item of `findings`, `doubts` and `reported` has `path` (from the project root), `line`, `rule`, `level`
(`critical`, `high`, `medium`, `low`) and `message`.

```json
{"format_version":1,"version":"0.1.0","complete":true,"errors":[],"findings":[{"path":"bin/a.sh","line":2,"rule":"whitespace","level":"low","message":"trailing space"}],"doubts":[],"reported":[],"summary":{"files":1,"rules":1,"baselined":0}}
```

### Stability

`format_version` changes when a field is removed, renamed or changes meaning. A new field can appear without
changing it: ignore the fields you do not know. The text of the messages is not stable.

## github

[Workflow commands](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands) of GitHub
Actions: `::error` for each fault, `::warning` for each doubt and for each rule that could not run, then the summary
of the text output (never a green line when a rule could not run). Faults of rules in report mode are not annotated,
only counted in that summary.

Paths start from the current folder, which in a workflow is the folder of the repository: when `ROOT` is a
subfolder, it is put before each path.

```yaml
- uses: actions/checkout@v4
- name: pleamar-lint
  run: |
    git clone https://github.com/morganorix/pleamar-lint "$RUNNER_TEMP/pleamar-lint"
    cargo build --release --manifest-path "$RUNNER_TEMP/pleamar-lint/Cargo.toml"
    "$RUNNER_TEMP/pleamar-lint/target/release/pleamar-lint" --all --format github
```

Rules that run an external tool need it installed in the job too ([../vendor/README.md](../vendor/README.md)).

GitHub shows only a limited number of annotations: 10 errors and 10 warnings per step, 50
in all per job. The others stay in the log of the step, and the summary line counts every fault.
