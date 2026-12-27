# Output formats

`--format text|json|github` chooses who reads the result of a check. The default is `text`: one line when all is
green, one line per finding or group of alike findings otherwise. The exit codes are the same in the three
formats: 0 green, 1 findings, 2 error.

A usage or configuration error is always one line on the error output, with exit code 2, whatever the format.
`json` and `github` only go with a check (`json` also with `--structure`, see [structure.md](structure.md)): they are refused with `--init`, `--trust`, `--rename`, `--same-*`, `--scope`,
`--plan` and `--write-baseline`. See `pleamar-lint --help` for every option.

## text

The faults are under the title of their level, the most serious first, then by file and line. Doubts follow,
then the summary line.

A finding written twice is written once, and the summary line says how many were. Three findings or more of one
rule, whose messages only differ by a quoted name or a number (or which share a code such as `SC2154`), make one
group when this takes fewer lines:

```
bin/a.sh:1: whitespace: trailing space: remove it (4 findings, 2 files)
  bin/a.sh: 1-3
  bin/b.sh: 7
```

The first line is at the first finding of the group. Each other line gives the lines of one file; a part that
varies is written `…` in the message and after its line numbers. When further parts vary, a last line says so.

Under a finding, each `  option: …` line is a way out that the files allow; the exception to write is the last. For a
group they are written once when they are the same for all, else `--each` shows them.

`--each` writes one line per finding, repeats included. It only goes with a check in `text`.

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
(`critical`, `high`, `medium`, `low`) and `message`. Every finding has its own item: nothing is dropped or merged.
`group` is a number shared by the findings that `text` gathers in one group; a finding written alone has none.
`options` is the list of its ways out, absent when there is none.

```json
{"format_version":1,"version":"0.1.0","complete":true,"errors":[],"findings":[{"path":"bin/a.sh","line":2,"rule":"whitespace","level":"low","message":"trailing space: remove it"}],"doubts":[],"reported":[],"summary":{"files":1,"rules":1,"baselined":0}}
```

### Stability

`format_version` changes when a field is removed, renamed or changes meaning. A new field can appear without
changing it: ignore the fields you do not know. The text of the messages is not stable.

## github

[Workflow commands](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands) of GitHub
Actions: `::error` for faults, `::warning` for doubts and for each rule that could not run, then the summary of the
text output (never a green line when a rule could not run). Faults of rules in report mode are not annotated, only
counted in that summary.

A finding on its own has its annotation; a group of `text` has one, on its first finding, whose message gives the
number of findings and files, then the lines of each file. The GitHub runner keeps 4096 characters of a message:
a longer one is cut and says how many places are not shown. The faults come by level, the most serious first,
then the doubts.

The ways out of a finding follow its message, as far as they hold.

When the summary says `other varying parts not shown: --each`, run `--each` in `text`: it is refused with
`--format github`.

Paths start from the current folder, which in a workflow is the folder of the repository: when `ROOT` is a
subfolder, it is put before each path, those of the lines of a group included.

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
